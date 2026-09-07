//! The four endpoints (`docs/ui/vreji.md`, "The endpoints — four, each
//! pulling real weight").
//!
//! `/query` and `/series` share the one window/group/period grammar; the
//! difference is only what's counted (ip-log records) vs aggregated (node
//! records). `/records` is the raw feed with a cursor. `/safety` lives in
//! [`crate::safety`] and is the one reader that doesn't log itself.
//!
//! The pre-canvas endpoints (`/{key}`, `/keys`, `/ips`, `/by_user`,
//! `/anything`, `/stats`) retired with the six routes that consumed them.

use std::{
	collections::HashMap,
	sync::{Arc, RwLock},
};

use axum::{
	Extension, Json,
	extract::{Query, RawQuery},
};
use common::{
	client_ip::ClientIp,
	sonnerie::db,
	utils::{LockedAtomic, get_secs},
	vreji::{RecordValues, alias_key, alias_names, log_actor},
};
use lazy_static::lazy_static;
use log::error;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sonnerie::{Record, Wildcard};

use crate::fed;

/// vreji logs its own reads: the one place someone snooping the
/// household's activity would otherwise leave no trace.
///
/// Every endpoint that reads *records* calls this. `/safety` is the
/// deliberate exception: it answers "is the data safe", says nothing about
/// who did what, and the front door polls it.
fn log_query(ip: ClientIp, user: &str) {
	if coalesce(&QUERY_SEEN, user, get_secs()) {
		log_actor("vreji_query", ip.0, user);
	}
}

/// How often one caretaker's reading leaves a record.
///
/// One paint of the room is ten questions, repolled every 30s, so a record
/// per request would fill the feed with the watching of it. The audit's
/// intent is "someone read the log", not "someone's browser fetched ten
/// panels" — so this takes the [`common::fenced`] `fed_fence` precedent:
/// coalesce at the writer, one record per actor per minute. A minute is
/// short enough that the trace survives and the storm doesn't.
const QUERY_COALESCE_SECS: u64 = 60;

lazy_static! {
	/// Actor → when their reading was last written down.
	static ref QUERY_SEEN: LockedAtomic<HashMap<String, u64>> =
		Arc::new(RwLock::new(HashMap::new()));
}

/// Whether this actor's read is the one that gets written down.
///
/// The *first* read after a quiet minute writes immediately — the fact is
/// "someone is in the log", and it's wanted while they're still there.
/// Everything inside the window is the same visit.
///
/// Takes its map and its clock so the rule can be tested without a
/// wall-clock wait; the endpoints pass [`QUERY_SEEN`] and [`get_secs`].
fn coalesce(seen: &LockedAtomic<HashMap<String, u64>>, user: &str, now: u64) -> bool {
	let mut seen = seen.write().unwrap();
	if let Some(at) = seen.get(user) {
		if now.saturating_sub(*at) < QUERY_COALESCE_SECS {
			return false;
		}
	}
	// Bounded by whoever is reading right now, rather than by everyone who
	// ever has: a stale entry can only ever answer "write it".
	seen.retain(|_, at| now.saturating_sub(*at) < QUERY_COALESCE_SECS);
	seen.insert(user.into(), now);
	true
}

/// Heavy endpoints scan the whole DB, so their
/// responses are cached for this long.
const CACHE_TTL_SECS: u64 = 30;

/// The most answers the cache holds at once. A paint is nine questions and
/// the open drawer five more, so this is a few caretakers' worth; what it
/// refuses is the day of sliding windows that used to accumulate (VREJI-2).
const CACHE_MAX: usize = 64;

/// Raw query string → (when it was answered, the answer).
type Cache = LockedAtomic<HashMap<String, (u64, Value)>>;

lazy_static! {
	static ref CACHE: Cache = Arc::new(RwLock::new(HashMap::new()));
}

/// Returns the cached value for `key` if fresh, computes and caches it otherwise.
fn cached(key: &str, compute: impl FnOnce() -> Value) -> Value {
	cached_in(&CACHE, key, get_secs(), compute)
}

/// [`cached`] with its map and its clock, so the rule can be tested without
/// a 30 s wait — the endpoints pass [`CACHE`] and [`get_secs`].
///
/// Bounded by what's being asked *now*, not by everything that ever was:
/// an insert drops every stale answer, and when the fresh ones alone would
/// overflow [`CACHE_MAX`] — a window sliding every second is a new key
/// every second — the oldest goes.
fn cached_in(
	cache: &Cache,
	key: &str,
	now: u64,
	compute: impl FnOnce() -> Value,
) -> Value {
	let fresh = |time: u64| now.saturating_sub(time) < CACHE_TTL_SECS;
	if let Some((time, value)) = cache.read().unwrap().get(key) {
		if fresh(*time) {
			return value.clone();
		}
	}
	let value = compute();
	let mut cache = cache.write().unwrap();
	cache.retain(|_, (time, _)| fresh(*time));
	if cache.len() >= CACHE_MAX {
		let oldest = cache
			.iter()
			.min_by_key(|(_, (time, _))| *time)
			.map(|(key, _)| key.clone());
		if let Some(oldest) = oldest {
			cache.remove(&oldest);
		}
	}
	cache.insert(key.into(), (now, value.clone()));
	value
}

/// `cached`, computed on the blocking thread pool so
/// full-DB scans don't stall the async runtime.
async fn cached_async(
	key: String,
	compute: impl FnOnce() -> Value + Send + 'static,
) -> Value {
	tokio::task::spawn_blocking(move || cached(&key, compute))
		.await
		.unwrap_or_else(|err| {
			error!("Request task failed: {err:?}");
			json!({"error": "internal error"})
		})
}

/// The window grammar `/query`, `/series` and `/records` share.
///
/// Not deserialized: it used to ride along as a `#[serde(flatten)]` field,
/// but flatten buffers every query value as a *string*, and `u64` fields
/// then fail with "invalid type: string, expected u64" — every request a
/// 400. Each params struct inlines `from`/`to`/`key` and builds one of
/// these from them.
#[derive(Clone)]
struct Window {
	/// Inclusive, seconds since UNIX_EPOCH. `0` = all time.
	from: u64,
	/// Inclusive, seconds. `0` = now — resolved inside the compute rather
	/// than at parse time, so the default doesn't bust the cache key every
	/// second.
	to: u64,
	/// SQL-LIKE wildcard over keys (`%` matches anything).
	key: String,
}
impl Default for Window {
	fn default() -> Self {
		Self {
			from: 0,
			to: 0,
			key: "%".into(),
		}
	}
}
impl Window {
	/// The window end, with `0` read as "now".
	fn to(&self) -> u64 { if self.to == 0 { get_secs() } else { self.to } }
}

/// The records a `key` filter scans.
///
/// A wildcard goes to the DB's own matcher — and needs no alias help, since
/// every rename so far kept its prefix (`auth_%` matches both halves of
/// one). An exact key unions every name it has ever had
/// ([`alias_names`]), so a rename doesn't orphan history.
fn scan(key: &str) -> Vec<Record> {
	let db = db();
	if key.contains('%') {
		db.get_filter(&Wildcard::new(key)).into_iter().collect()
	} else {
		alias_names(key)
			.into_iter()
			.flat_map(|name| db.get(name))
			.collect()
	}
}

/// The most buckets any response carries (a year of hours). A window that
/// would exceed it gets a wider period instead — the response names the
/// period actually used, so the client labels what it got.
const MAX_BUCKETS: u64 = 24 * 365;

/// Bucket layout for a window: `(anchor, period, len)`.
///
/// Anchored at `from`, or at the first matching record when the window is
/// "all time" — otherwise the vector would start in 1970. `None` when no
/// bucketing was asked for, or when "all time" has no record to anchor at.
fn bucket_layout(
	from: u64,
	to: u64,
	period: u64,
	first_seen: Option<u64>,
) -> Option<(u64, u64, usize)> {
	if period == 0 {
		return None;
	}
	let anchor = if from > 0 { from } else { first_seen? };
	let span = to.saturating_sub(anchor);
	let period = if span / period.max(1) >= MAX_BUCKETS {
		(span / MAX_BUCKETS).max(1)
	} else {
		period
	};
	Some((anchor, period, (span / period + 1) as usize))
}

// ── /query — the human half ────────────────────────────────────────────

#[derive(Deserialize, Default, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "lowercase")]
enum Group {
	#[default]
	None,
	Key,
	/// The pragmatic leak: split the key on `_`, take the head. One line
	/// here saves every client re-aggregating.
	Service,
	User,
	Ip,
	Id,
}
impl Group {
	/// A record's group, or `None` when it lacks the dimension — a record
	/// with no user is not a user group called "", and `group=user` counts
	/// people only ([`is_person`]).
	fn of(self, r: &RecordValues) -> Option<String> {
		match self {
			Group::None => Some("all".into()),
			Group::Key => Some(r.key.clone()),
			Group::Service => {
				Some(r.key.split('_').next().unwrap_or(r.key.as_str()).to_owned())
			},
			Group::User => r.user.clone().filter(|u| is_person(u)),
			Group::Ip => Some(r.ip.clone()),
			Group::Id => r.id.clone(),
		}
	}
}

/// Some actors hold sessions without being people: a service token's name
/// (the librarian filing under `lanli`, chunk and tavla telling media what
/// they reference) and the logged-out `public` pseudo-user. `group=user`
/// answers "which people", so they group as absent — the same call that
/// keeps machine keys off the Alive canvas — and, filtered here, they
/// can't eat one of the `top=8` slots either. Their traffic stays fully
/// visible under `group=service`, in the ledger, and behind an explicit
/// `user=` filter.
fn is_person(actor: &str) -> bool {
	actor != "public" && !common::conf::SERVICES.contains(&actor)
}

/// One group's aggregate. `buckets` is only in the JSON when a `period`
/// was asked for.
#[derive(Serialize, Default, Clone)]
struct GroupAgg {
	count: u64,
	first_time: u64,
	last_time: u64,
	#[serde(skip_serializing_if = "Vec::is_empty")]
	buckets: Vec<u64>,
}
impl GroupAgg {
	fn add(&mut self, time: u64, bucket: Option<usize>) {
		self.count += 1;
		self.first_time = if self.first_time == 0 {
			time
		} else {
			self.first_time.min(time)
		};
		self.last_time = self.last_time.max(time);
		if let Some(Some(slot)) = bucket.map(|i| self.buckets.get_mut(i)) {
			*slot += 1;
		}
	}
	/// Fold another group into this one (the `top=N` tail).
	fn merge(&mut self, other: GroupAgg) {
		if self.buckets.is_empty() && !other.buckets.is_empty() {
			self.buckets = vec![0; other.buckets.len()];
		}
		self.count += other.count;
		self.first_time = if self.first_time == 0 {
			other.first_time
		} else {
			self.first_time.min(other.first_time)
		};
		self.last_time = self.last_time.max(other.last_time);
		for (i, v) in other.buckets.into_iter().enumerate() {
			self.buckets[i] += v;
		}
	}
}

#[derive(Deserialize)]
#[serde(default)]
pub struct QueryParams {
	/// Inclusive, seconds since UNIX_EPOCH. `0` = all time.
	from: u64,
	/// Inclusive, seconds. `0` = now — resolved inside the compute rather
	/// than at parse time, so the default doesn't bust the cache key every
	/// second.
	to: u64,
	/// SQL-LIKE wildcard over keys (`%` matches anything).
	key: String,
	ip: Option<String>,
	user: Option<String>,
	id: Option<String>,
	group: Group,
	/// Bucket width, seconds. `0` = counts only, no vector.
	period: u64,
	/// Keep the N biggest groups; the tail folds into "other".
	top: Option<usize>,
}
impl Default for QueryParams {
	fn default() -> Self {
		Self {
			from: 0,
			to: 0,
			key: "%".into(),
			ip: None,
			user: None,
			id: None,
			group: Default::default(),
			period: 0,
			top: None,
		}
	}
}
impl QueryParams {
	fn window(&self) -> Window {
		Window {
			from: self.from,
			to: self.to,
			key: self.key.clone(),
		}
	}
}

fn query_compute(q: &QueryParams) -> Value {
	let window = q.window();
	let to = window.to();
	let records = scan(&window.key)
		.into_iter()
		.filter_map(|r| RecordValues::parse(&r))
		.filter(|r| {
			(window.from..=to).contains(&r.time)
				&& q.ip.as_deref().map(|v| v == r.ip).unwrap_or(true)
				&& q
					.user
					.as_deref()
					.map(|v| Some(v) == r.user.as_deref())
					.unwrap_or(true)
				&& q
					.id
					.as_deref()
					.map(|v| Some(v) == r.id.as_deref())
					.unwrap_or(true)
		})
		.collect::<Vec<_>>();

	let layout = bucket_layout(
		window.from,
		to,
		q.period,
		records.iter().map(|r| r.time).min(),
	);

	let mut groups: HashMap<String, GroupAgg> = HashMap::new();
	for r in &records {
		let Some(name) = q.group.of(r) else {
			continue;
		};
		let bucket = layout
			.as_ref()
			.map(|(anchor, period, _)| ((r.time - anchor) / period) as usize);
		groups
			.entry(name)
			.or_insert_with(|| GroupAgg {
				buckets: layout
					.as_ref()
					.map(|(.., len)| vec![0; *len])
					.unwrap_or_default(),
				..Default::default()
			})
			.add(r.time, bucket);
	}

	// The long tail folds server-side: N biggest groups + "other".
	if let Some(top) = q.top.map(|top| top.max(1)) {
		if groups.len() > top {
			let mut by_count = groups
				.iter()
				.map(|(name, g)| (name.clone(), g.count))
				.collect::<Vec<_>>();
			by_count.sort_unstable_by(|a, b| b.1.cmp(&a.1));
			let keep = by_count
				.into_iter()
				.take(top)
				.map(|(name, _)| name)
				.collect::<Vec<_>>();
			let mut other = GroupAgg::default();
			for name in groups.keys().cloned().collect::<Vec<_>>() {
				if !keep.contains(&name) {
					other.merge(groups.remove(&name).unwrap());
				}
			}
			groups.insert("other".into(), other);
		}
	}

	json!({
		"from": layout.map(|(anchor, ..)| anchor).unwrap_or(window.from),
		"to": to,
		"period": layout.map(|(_, period, _)| period),
		"groups": groups,
	})
}

/// GET `/query` — counts over ip-log records, grouped and bucketed.
pub async fn query(
	RawQuery(raw): RawQuery,
	Query(params): Query<QueryParams>,
	Extension(user_claims): Extension<auth::UserClaims>,
	ip: ClientIp,
) -> Json<Value> {
	log_query(ip, &user_claims.user);
	Json(
		cached_async(format!("query?{}", raw.unwrap_or_default()), move || {
			query_compute(&params)
		})
		.await,
	)
}

// ── /series — the machine half ─────────────────────────────────────────

#[derive(Deserialize, Default, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
enum Agg {
	#[default]
	Count,
	Last,
	Max,
	Min,
	Sum,
}

#[derive(Deserialize, Default, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
enum SeriesGroup {
	#[default]
	None,
	/// Per record key, canonicalized through [`alias_key`]. What makes the
	/// Safe band's count-marks (seal, scrub, gc, release, boot) one
	/// question instead of six.
	Key,
	/// Per whatever column 0 holds — a peer, for the `fed_*` family. Named
	/// as the u16 proquint it is when it fits, the number itself when not.
	Col0,
}

#[derive(Deserialize)]
#[serde(default)]
pub struct SeriesParams {
	/// Inclusive, seconds since UNIX_EPOCH. `0` = all time.
	from: u64,
	/// Inclusive, seconds. `0` = now.
	to: u64,
	/// SQL-LIKE wildcard over keys (`%` matches anything).
	key: String,
	group: SeriesGroup,
	period: u64,
	agg: Agg,
	/// Which column `agg` applies to.
	col: usize,
}
impl Default for SeriesParams {
	fn default() -> Self {
		Self {
			from: 0,
			to: 0,
			key: "%".into(),
			group: Default::default(),
			period: 3600,
			agg: Default::default(),
			col: 0,
		}
	}
}
impl SeriesParams {
	fn window(&self) -> Window {
		Window {
			from: self.from,
			to: self.to,
			key: self.key.clone(),
		}
	}
}

/// Every aggregate a bucket could be asked for, computed in one pass and
/// projected at the end — cheaper than a pass per `agg`.
#[derive(Default)]
struct BucketAgg {
	n: u64,
	last_time: u64,
	last: u64,
	max: u64,
	min: u64,
	sum: u64,
}
impl BucketAgg {
	fn add(&mut self, time: u64, value: u64) {
		self.n += 1;
		if time >= self.last_time {
			self.last_time = time;
			self.last = value;
		}
		if self.n == 1 {
			self.min = value;
		}
		self.max = self.max.max(value);
		self.min = self.min.min(value);
		self.sum += value;
	}
	/// The bucket, as JSON. An empty bucket is `0` when zero is a fact
	/// (nothing happened) and `null` when it would read as one — no sample
	/// is not "disk empty".
	fn project(&self, agg: Agg) -> Value {
		match agg {
			Agg::Count => json!(self.n),
			Agg::Sum => json!(self.sum),
			_ if self.n == 0 => Value::Null,
			Agg::Last => json!(self.last),
			Agg::Max => json!(self.max),
			Agg::Min => json!(self.min),
		}
	}
}

fn series_compute(q: &SeriesParams) -> Value {
	let window = q.window();
	let to = window.to();
	let col = q.col.min(4);
	// The group name is taken here, inside the scan, because `group=key`
	// needs the record and the rest need only its columns.
	let records = scan(&window.key)
		.into_iter()
		.filter_map(|r| {
			let (time, values) = fed::node_values(&r)?;
			if !(window.from..=to).contains(&time) {
				return None;
			}
			let name = match q.group {
				SeriesGroup::None => "all".into(),
				SeriesGroup::Key => alias_key(r.key()).to_owned(),
				SeriesGroup::Col0 => match values[0] {
					v if v <= u16::MAX.into() => fed::node_name(v),
					v => v.to_string(),
				},
			};
			Some((time, name, values))
		})
		.collect::<Vec<_>>();

	// /series always buckets — a vector of samples is the whole shape.
	let layout = bucket_layout(
		window.from,
		to,
		q.period.max(1),
		records.iter().map(|(time, ..)| *time).min(),
	);

	let mut groups: HashMap<String, Vec<BucketAgg>> = HashMap::new();
	if let Some((anchor, period, len)) = layout {
		for (time, name, values) in records {
			let i = ((time - anchor) / period) as usize;
			let buckets = groups
				.entry(name)
				.or_insert_with(|| (0..len).map(|_| BucketAgg::default()).collect());
			if let Some(bucket) = buckets.get_mut(i) {
				bucket.add(time, values[col]);
			}
		}
	}

	json!({
		"from": layout.map(|(anchor, ..)| anchor).unwrap_or(window.from),
		"to": to,
		"period": layout.map(|(_, period, _)| period).unwrap_or(q.period.max(1)),
		"groups": groups.into_iter().map(|(name, buckets)| (
			name,
			json!({ "buckets": buckets.iter().map(|b| b.project(q.agg)).collect::<Vec<_>>() }),
		)).collect::<serde_json::Map<_, _>>(),
	})
}

/// GET `/series` — node records, bucketed and aggregated.
pub async fn series(
	RawQuery(raw): RawQuery,
	Query(params): Query<SeriesParams>,
	Extension(user_claims): Extension<auth::UserClaims>,
	ip: ClientIp,
) -> Json<Value> {
	log_query(ip, &user_claims.user);
	Json(
		cached_async(format!("series?{}", raw.unwrap_or_default()), move || {
			series_compute(&params)
		})
		.await,
	)
}

// ── /records — the raw feed ────────────────────────────────────────────

#[derive(Deserialize)]
#[serde(default)]
pub struct RecordsParams {
	/// Inclusive, seconds since UNIX_EPOCH. `0` = all time.
	from: u64,
	/// Inclusive, seconds. `0` = now.
	to: u64,
	/// SQL-LIKE wildcard over keys (`%` matches anything).
	key: String,
	ip: Option<String>,
	user: Option<String>,
	id: Option<String>,
	limit: usize,
	/// The "load older" cursor: records at or before this second.
	///
	/// Inclusive, deliberately — a family log lands several records in one
	/// second (a login and the fetch right after it), and an exclusive
	/// cursor would skip the ones sharing the boundary second. The overlap
	/// is the client's to dedupe, and it already has the records in hand.
	before: u64,
}
impl Default for RecordsParams {
	fn default() -> Self {
		Self {
			from: 0,
			to: 0,
			key: "%".into(),
			ip: None,
			user: None,
			id: None,
			limit: 200,
			before: 0,
		}
	}
}
impl RecordsParams {
	fn window(&self) -> Window {
		Window {
			from: self.from,
			to: self.to,
			key: self.key.clone(),
		}
	}
}

fn records_compute(q: &RecordsParams) -> Value {
	let window = q.window();
	let mut upper = window.to();
	if q.before > 0 {
		upper = upper.min(q.before);
	}
	let mut records = scan(&window.key)
		.into_iter()
		.filter_map(|r| RecordValues::parse(&r))
		.filter(|r| {
			(window.from..=upper).contains(&r.time)
				&& q.ip.as_deref().map(|v| v == r.ip).unwrap_or(true)
				&& q
					.user
					.as_deref()
					.map(|v| Some(v) == r.user.as_deref())
					.unwrap_or(true)
				&& q
					.id
					.as_deref()
					.map(|v| Some(v) == r.id.as_deref())
					.unwrap_or(true)
		})
		.collect::<Vec<_>>();
	// The DB yields oldest first, consumers want the newest records.
	records.sort_unstable_by(|a, b| b.time.cmp(&a.time));
	records.truncate(q.limit.clamp(1, 1000));
	json!(records)
}

/// GET `/records` — the newest ip-log records matching the filters.
pub async fn records(
	RawQuery(raw): RawQuery,
	Query(params): Query<RecordsParams>,
	Extension(user_claims): Extension<auth::UserClaims>,
	ip: ClientIp,
) -> Json<Value> {
	log_query(ip, &user_claims.user);
	Json(
		cached_async(format!("records?{}", raw.unwrap_or_default()), move || {
			records_compute(&params)
		})
		.await,
	)
}

#[cfg(test)]
mod tests {
	use common::{
		test_env::{log_db, log_db_since},
		vreji::log_node,
	};
	use sonnerie::{CreateTx, record};

	use super::*;

	fn claims(user: &str) -> Extension<auth::UserClaims> {
		Extension(auth::UserClaims {
			user: user.into(),
			..Default::default()
		})
	}
	fn caller() -> ClientIp { ClientIp(std::net::IpAddr::from([203, 0, 113, 9])) }
	fn now() -> u64 { get_secs() }

	/// The wire, not the struct: every params type must survive axum's
	/// query-string extraction, numbers included. This is the test the
	/// `#[serde(flatten)]` window failed in the browser while every
	/// struct-built test below passed — a 400 on every request.
	#[test]
	fn params_parse_from_a_real_query_string() {
		let uri: hyper::Uri =
			"/query?from=1786894875&key=auth_%25&group=key&period=3600&top=5"
				.parse()
				.unwrap();
		let Query(q) = Query::<QueryParams>::try_from_uri(&uri).unwrap();
		assert_eq!(q.from, 1_786_894_875);
		assert_eq!(q.key, "auth_%");
		assert_eq!(q.group, Group::Key);
		assert_eq!(q.period, 3600);
		assert_eq!(q.top, Some(5));

		let uri: hyper::Uri = "/series?key=node_disk&agg=last&col=2".parse().unwrap();
		let Query(s) = Query::<SeriesParams>::try_from_uri(&uri).unwrap();
		assert_eq!(s.key, "node_disk");
		assert_eq!(s.col, 2);
		assert_eq!(s.period, 3600, "the default survives");

		let uri: hyper::Uri = "/records?before=1786894800&limit=50".parse().unwrap();
		let Query(r) = Query::<RecordsParams>::try_from_uri(&uri).unwrap();
		assert_eq!(r.before, 1_786_894_800);
		assert_eq!(r.limit, 50);
		assert_eq!(r.key, "%");
	}

	/// Auditing the auditor: reading the log is itself an activity, and the
	/// one activity that used to leave no trace. `/records` is the cheapest
	/// of the read endpoints to drive, and it goes through the same
	/// [`log_query`] the other two do.
	///
	/// "nosy" is this test's alone — the writer coalesces per actor per
	/// minute, so a second test reading as the same person would be reading
	/// this one's record instead of writing its own.
	#[tokio::test]
	async fn a_read_logs_itself() {
		let since = log_db_since();
		// The reply is beside the point; the record it leaves is the test
		let _ = records(
			RawQuery(Some("a_read_logs_itself".into())),
			Query(Default::default()),
			claims("nosy"),
			caller(),
		)
		.await;

		let hits = common::test_env::logged_since("vreji_query", since);
		assert!(
			hits
				.iter()
				.any(|r| r.user.as_deref() == Some("nosy") && r.ip == "203.0.113.9"),
			"reading /records should log a vreji_query record, got {hits:?}"
		);
	}

	/// …and it logs the *visit*, not the ten questions the room asks per
	/// paint. One record per actor per minute, the `fed_fence` precedent —
	/// otherwise a minute in the room fills the feed with the watching of
	/// it.
	#[test]
	fn a_burst_of_reads_is_one_record() {
		let seen: LockedAtomic<HashMap<String, u64>> = Arc::new(RwLock::new(HashMap::new()));
		let t = 1_786_894_800;

		// One paint of the room, then the 30s repoll on top of it.
		let burst = (0..10).filter(|i| coalesce(&seen, "bob", t + i)).count();
		assert_eq!(burst, 1, "one visit, one record");
		assert!(
			!coalesce(&seen, "bob", t + 30),
			"the repoll is the same visit"
		);

		// Someone else reading is a different fact, always.
		assert!(coalesce(&seen, "amy", t + 1), "per actor, not per box");

		// And a minute later bob is a visit again.
		assert!(coalesce(&seen, "bob", t + QUERY_COALESCE_SECS));
	}

	/// The cache is bounded by what's being asked *now*: an insert drops
	/// every answer past its TTL. A day of sliding windows — every
	/// `from=`/`to=` pair its own key — used to sit in memory for the life
	/// of the process, each holding up to a thousand records.
	#[test]
	fn a_stale_answer_leaves_the_cache_on_the_next_insert() {
		let cache: Cache = Arc::new(RwLock::new(HashMap::new()));
		let t = 1_786_894_800;
		for i in 0..10 {
			cached_in(&cache, &format!("query?from={i}"), t, || json!(i));
		}
		assert_eq!(cache.read().unwrap().len(), 10, "fresh answers are kept");

		cached_in(&cache, "query?from=99", t + CACHE_TTL_SECS, || json!(99));
		assert_eq!(
			cache.read().unwrap().len(),
			1,
			"every stale answer went with the insert"
		);
	}

	/// …and when the fresh answers alone would overflow it — a window
	/// sliding every second is a new key every second — the oldest go, and
	/// the newest stay.
	#[test]
	fn the_cache_holds_at_most_a_room_of_answers() {
		let cache: Cache = Arc::new(RwLock::new(HashMap::new()));
		let t = 1_786_894_800;
		let n = CACHE_MAX as u64 + 10;
		// Ten a second, so the ten oldest share a stamp and no tie-break
		// can save one of them.
		for i in 0..n {
			cached_in(&cache, &format!("records?to={i}"), t + i / 10, || json!(i));
		}

		let cache = cache.read().unwrap();
		assert_eq!(cache.len(), CACHE_MAX);
		for i in 0..10 {
			assert!(
				!cache.contains_key(&format!("records?to={i}")),
				"the oldest go first: {i} is still in"
			);
		}
		for i in 10..n {
			assert!(
				cache.contains_key(&format!("records?to={i}")),
				"a fresh answer was lost: {i}"
			);
		}
	}

	/// Counts per group, the window honoured, buckets oldest-first.
	///
	/// The window is anchored at `since`, stamped *before* the writes —
	/// `now() - 3600` taken after them is a race: buckets are anchored at
	/// `from`, so a second ticking between the log and the question moves
	/// every record one bucket down. That flaked under a loaded workspace
	/// run; the three series tests below anchor the same way.
	#[tokio::test]
	async fn query_groups_counts_and_buckets() {
		let since = log_db_since();
		let ip = std::net::IpAddr::from([192, 0, 2, 1]);
		log_actor("eq_view", ip, "bob");
		log_actor("eq_view", ip, "bob");
		log_actor("eq_edit", ip, "amy");

		let Json(v) = query(
			RawQuery(Some("query_groups_counts_and_buckets".into())),
			Query(QueryParams {
				from: since - 3600,
				key: "eq_%".into(),
				group: Group::Key,
				period: 3600,
				..Default::default()
			}),
			claims("caretaker"),
			caller(),
		)
		.await;

		assert_eq!(v["period"], json!(3600));
		let groups = &v["groups"];
		assert_eq!(groups["eq_view"]["count"], json!(2));
		assert_eq!(groups["eq_edit"]["count"], json!(1));
		let first = groups["eq_view"]["first_time"].as_u64().unwrap();
		let last = groups["eq_view"]["last_time"].as_u64().unwrap();
		assert!(
			first >= since && last >= first && last <= now(),
			"first/last inside the window: {first}..{last}"
		);
		// Two hourly buckets over a one-hour window; the records are now, so
		// they sit in the last one.
		let buckets = groups["eq_view"]["buckets"].as_array().unwrap();
		assert_eq!(buckets.len(), 2);
		assert_eq!(buckets[1], json!(2));
		assert_eq!(buckets[0], json!(0));
	}

	/// `group=service` splits the key on `_` and takes the head — the one
	/// pragmatic leak, so no client re-aggregates.
	#[tokio::test]
	async fn query_groups_by_service() {
		let since = log_db_since();
		let ip = std::net::IpAddr::from([192, 0, 2, 2]);
		log_actor("es_get", ip, "bob");
		log_actor("es_put", ip, "bob");

		let Json(v) = query(
			RawQuery(Some("query_groups_by_service".into())),
			Query(QueryParams {
				from: since,
				key: "es_%".into(),
				group: Group::Service,
				..Default::default()
			}),
			claims("caretaker"),
			caller(),
		)
		.await;
		assert_eq!(v["groups"]["es"]["count"], json!(2));
	}

	/// `group=user` counts people only: a service token holds a session the
	/// way a person does, so the librarian's filing and the logged-out
	/// `public` pseudo-user land in the actor column — and must group as
	/// absent, not as people who eat `top=N` slots. Filtered, not folded:
	/// they never reach "other" either.
	#[tokio::test]
	async fn query_group_user_counts_people_only() {
		let since = log_db_since();
		let ip = std::net::IpAddr::from([192, 0, 2, 7]);
		log_actor("eu_view", ip, "bob");
		for service in ["lanli", "chunk", "tavla"] {
			log_actor("eu_view", ip, service);
			log_actor("eu_view", ip, service);
		}
		log_actor("eu_view", ip, "public");

		let Json(v) = query(
			RawQuery(Some("query_group_user_counts_people_only".into())),
			Query(QueryParams {
				from: since,
				key: "eu_%".into(),
				group: Group::User,
				top: Some(2),
				..Default::default()
			}),
			claims("caretaker"),
			caller(),
		)
		.await;
		let groups = v["groups"].as_object().unwrap();
		assert_eq!(
			groups.keys().collect::<Vec<_>>(),
			vec!["bob"],
			"services and public are sessions, not people: {groups:?}"
		);
		assert_eq!(groups["bob"]["count"], json!(1));
	}

	/// `top=N` keeps the N biggest and folds the tail into "other".
	#[tokio::test]
	async fn query_top_rolls_the_tail_into_other() {
		let since = log_db_since();
		let ip = std::net::IpAddr::from([192, 0, 2, 3]);
		for _ in 0..3 {
			log_actor("et_big", ip, "bob");
		}
		log_actor("et_mid", ip, "bob");
		log_actor("et_mid", ip, "bob");
		log_actor("et_small", ip, "bob");

		let Json(v) = query(
			RawQuery(Some("query_top_rolls_the_tail_into_other".into())),
			Query(QueryParams {
				from: since,
				key: "et_%".into(),
				group: Group::Key,
				top: Some(2),
				..Default::default()
			}),
			claims("caretaker"),
			caller(),
		)
		.await;
		let groups = v["groups"].as_object().unwrap();
		assert_eq!(groups.len(), 3, "{groups:?}");
		assert_eq!(groups["et_big"]["count"], json!(3));
		assert_eq!(groups["et_mid"]["count"], json!(2));
		assert_eq!(groups["other"]["count"], json!(1));
	}

	/// A rename lands append-time only: the old rows keep their old key on
	/// disk, and an exact-key query must still find them — grouped under the
	/// new name, never split across the boundary.
	#[tokio::test]
	async fn query_unions_a_rename() {
		let since = log_db_since();
		log_db();
		// The legacy row, the way only history can write it: the pre-rename
		// key *and* the v1 schema (u32 ip). The reader unions both.
		let mut tx = CreateTx::new(log_db()).unwrap();
		tx.add_record(
			"auth_get_user",
			chrono::DateTime::from_timestamp(now() as i64, 0)
				.unwrap()
				.naive_utc(),
			record(u32::from(std::net::Ipv4Addr::new(198, 51, 100, 7)))
				.add("oldbob".to_owned()),
		)
		.unwrap();
		tx.commit().unwrap();
		log_actor(
			"auth_user_get",
			std::net::IpAddr::from([198, 51, 100, 8]),
			"bob",
		);

		let Json(v) = query(
			RawQuery(Some("query_unions_a_rename".into())),
			Query(QueryParams {
				from: since,
				key: "auth_user_get".into(),
				group: Group::Key,
				..Default::default()
			}),
			claims("caretaker"),
			caller(),
		)
		.await;
		let groups = v["groups"].as_object().unwrap();
		assert_eq!(groups.len(), 1, "one group, under the new name: {groups:?}");
		assert_eq!(groups["auth_user_get"]["count"], json!(2));
	}

	/// Buckets count presence (`count`), aggregate a column (`max`), and an
	/// unsampled bucket is `null` — never a zero that reads as a fact.
	#[tokio::test]
	async fn series_buckets_aggregate_and_leave_gaps_null() {
		let since = log_db_since();
		log_node("ebb_beacon", [7, 0, 0, 0, 5]);
		log_node("ebb_beacon", [7, 0, 0, 0, 9]);
		log_node("ebb_beacon", [8, 0, 0, 0, 1]);

		let ask = move |agg: Agg, col: usize, raw: &str| {
			let params = SeriesParams {
				from: since - 3 * 3600,
				key: "ebb_beacon".into(),
				period: 3600,
				agg,
				col,
				..Default::default()
			};
			let raw = RawQuery(Some(raw.to_owned()));
			let claims = claims("caretaker");
			async move { series(raw, Query(params), claims, caller()).await }
		};

		let Json(v) = ask(Agg::Count, 0, "series_count").await;
		let buckets = v["groups"]["all"]["buckets"].as_array().unwrap();
		assert_eq!(buckets.len(), 4);
		assert_eq!(buckets[3], json!(3), "three records in the current hour");
		assert_eq!(&buckets[..3], &[json!(0), json!(0), json!(0)]);

		let Json(v) = ask(Agg::Max, 4, "series_max").await;
		let buckets = v["groups"]["all"]["buckets"].as_array().unwrap();
		assert_eq!(buckets[3], json!(9));
		assert_eq!(
			buckets[2],
			Value::Null,
			"no sample in that hour is a gap, not a zero"
		);
	}

	/// `group=key` is what turns the Safe band's count-marks — seal, scrub,
	/// gc, release, boot — from six questions into one.
	#[tokio::test]
	async fn series_groups_by_key() {
		let since = log_db_since();
		log_node("eky_seal", [1, 0, 0, 0, 0]);
		log_node("eky_seal", [2, 0, 0, 0, 0]);
		log_node("eky_gc", [3, 0, 0, 0, 0]);

		let Json(v) = series(
			RawQuery(Some("series_groups_by_key".into())),
			Query(SeriesParams {
				from: since - 3600,
				key: "eky_%".into(),
				group: SeriesGroup::Key,
				..Default::default()
			}),
			claims("caretaker"),
			caller(),
		)
		.await;
		let groups = v["groups"].as_object().unwrap();
		assert_eq!(groups.len(), 2, "{groups:?}");
		assert_eq!(groups["eky_seal"]["buckets"][1], json!(2));
		assert_eq!(groups["eky_gc"]["buckets"][1], json!(1));
	}

	/// `group=col0` names a peer by its quint — the uptime-lane grouping.
	#[tokio::test]
	async fn series_groups_col0_by_peer_name() {
		let since = log_db_since();
		log_node("ecg_beacon", [7, 0, 0, 0, 0]);
		log_node("ecg_beacon", [8, 0, 0, 0, 0]);
		log_node("ecg_beacon", [8, 0, 0, 0, 0]);

		let Json(v) = series(
			RawQuery(Some("series_groups_col0_by_peer_name".into())),
			Query(SeriesParams {
				from: since - 3600,
				key: "ecg_beacon".into(),
				group: SeriesGroup::Col0,
				..Default::default()
			}),
			claims("caretaker"),
			caller(),
		)
		.await;
		let groups = v["groups"].as_object().unwrap();
		let seven = fed::node_name(7);
		let eight = fed::node_name(8);
		assert_eq!(groups[seven.as_str()]["buckets"][1], json!(1));
		assert_eq!(groups[eight.as_str()]["buckets"][1], json!(2));
	}

	/// The feed is newest-first, filtered, and pages by the inclusive
	/// `before` cursor — same-second records must survive a page boundary.
	#[tokio::test]
	async fn records_pages_with_an_inclusive_cursor() {
		let since = log_db_since();
		let ip = std::net::IpAddr::from([192, 0, 2, 4]);
		log_actor("er_view", ip, "bob");
		log_actor("er_view", ip, "amy");
		log_actor("er_edit", ip, "amy");

		let ask = |limit: usize, before: u64, raw: &str| {
			let params = RecordsParams {
				from: since,
				key: "er_%".into(),
				limit,
				before,
				..Default::default()
			};
			let raw = RawQuery(Some(raw.to_owned()));
			let claims = claims("caretaker");
			async move { records(raw, Query(params), claims, caller()).await }
		};

		let Json(page1) = ask(2, 0, "records_page1").await;
		let page1 = page1.as_array().unwrap();
		assert_eq!(page1.len(), 2, "{page1:?}");
		assert!(
			page1[0]["time"].as_u64().unwrap_or(0) >= page1[1]["time"].as_u64().unwrap_or(0),
			"newest first"
		);
		let cursor = page1[1]["time"].as_u64().unwrap();

		// Inclusive: the page boundary's own record comes back, and the third
		// record with it — the client dedupes the overlap. The property that
		// matters: the two pages union to every record, even if the writes
		// straddled a second boundary.
		let Json(page2) = ask(200, cursor, "records_page2").await;
		let page2 = page2.as_array().unwrap();
		assert!(!page2.is_empty());
		let seen = page1
			.iter()
			.chain(page2)
			.map(|r| {
				format!(
					"{}|{}|{}",
					r["key"].as_str().unwrap_or_default(),
					r["time"].as_u64().unwrap_or_default(),
					r["user"].as_str().unwrap_or_default()
				)
			})
			.collect::<std::collections::HashSet<_>>();
		assert_eq!(seen.len(), 3, "no record lost to the cursor: {seen:?}");
	}

	/// The equality filters — a chip is one of these.
	#[tokio::test]
	async fn records_filter_by_user_and_ip() {
		let since = log_db_since();
		let bobs_ip = std::net::IpAddr::from([192, 0, 2, 5]);
		log_actor("ef_view", bobs_ip, "bob");
		log_actor("ef_view", std::net::IpAddr::from([192, 0, 2, 6]), "amy");

		let Json(v) = records(
			RawQuery(Some("records_filter_by_user_and_ip".into())),
			Query(RecordsParams {
				from: since,
				key: "ef_%".into(),
				user: Some("bob".into()),
				..Default::default()
			}),
			claims("caretaker"),
			caller(),
		)
		.await;
		let records = v.as_array().unwrap();
		assert_eq!(records.len(), 1, "{records:?}");
		assert_eq!(records[0]["ip"], json!("192.0.2.5"));
	}
}
