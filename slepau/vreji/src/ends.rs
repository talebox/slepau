use std::{
	collections::HashMap,
	sync::{Arc, RwLock},
};

use axum::{
	extract::{Path, Query},
	response::IntoResponse,
	Extension, Json,
};
use axum_client_ip::XRealIp;
use common::{
	sonnerie::{db, record_json},
	utils::{get_secs, DbError, LockedAtomic},
	vreji::{log_actor, RecordValues},
};
use lazy_static::lazy_static;
use log::error;
use serde::Deserialize;
use serde_json::{json, Value};
use sonnerie::Wildcard;

type ClientIp = XRealIp;

/// vreji logs its own reads: the one place someone snooping the
/// household's activity would otherwise leave no trace.
///
/// Every endpoint that reads *records* calls this — including `/keys`,
/// which is a list of everything the box has ever recorded. `/safety` is
/// the deliberate exception: it answers "is the data safe", says nothing
/// about who did what, and the front door polls it.
fn log_query(ip: ClientIp, user: &str) { log_actor("vreji_query", ip.0, user); }

/// Heavy endpoints scan the whole DB, so their
/// responses are cached for this long.
const CACHE_TTL_SECS: u64 = 30;

lazy_static! {
	static ref CACHE: LockedAtomic<HashMap<String, (u64, Value)>> =
		Arc::new(RwLock::new(HashMap::new()));
}

/// Returns the cached value for `key` if fresh, computes and caches it otherwise.
fn cached(key: &str, compute: impl FnOnce() -> Value) -> Value {
	let now = get_secs();
	if let Some((time, value)) = CACHE.read().unwrap().get(key) {
		if now.saturating_sub(*time) < CACHE_TTL_SECS {
			return value.clone();
		}
	}
	let value = compute();
	CACHE
		.write()
		.unwrap()
		.insert(key.into(), (now, value.clone()));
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

#[derive(Deserialize)]
#[serde(default)]
pub struct LogQuery {
	/// Inclusive, seconds since UNIX_EPOCH.
	from: u64,
	/// Inclusive, seconds since UNIX_EPOCH.
	to: u64,
	/// Max amount of records returned.
	limit: usize,
}
impl Default for LogQuery {
	fn default() -> Self {
		Self {
			from: 0,
			to: u64::MAX,
			limit: 1000,
		}
	}
}

/// Gets a key's records, newest first, filtered by `from`/`to` (seconds).
pub async fn log_get(
	Path(key): Path<String>,
	Query(query): Query<LogQuery>,
	Extension(user_claims): Extension<auth::UserClaims>,
	ip: ClientIp,
) -> Result<impl IntoResponse, DbError> {
	log_query(ip, &user_claims.user);
	let db = db();
	let mut records = db
		.get(key.as_str())
		.into_iter()
		.filter(|r| {
			let secs = r.timestamp_nanos() / 1_000_000_000;
			(query.from..=query.to).contains(&secs)
		})
		.collect::<Vec<_>>();
	// The DB yields oldest first, consumers want the newest records.
	records.reverse();
	records.truncate(query.limit);

	Ok(Json(
		records.into_iter().map(record_json).collect::<Vec<_>>(),
	))
}

/// Lists all the keys (series) present in the DB.
pub async fn keys(
	Extension(user_claims): Extension<auth::UserClaims>,
	ip: ClientIp,
) -> impl IntoResponse {
	log_query(ip, &user_claims.user);
	Json(
		db()
			.get_filter_keys(&Wildcard::new("%"))
			.into_iter()
			.map(|k| k.key().to_owned())
			.collect::<Vec<_>>(),
	)
}

/// (last activity time, count, counts by key, counts by secondary)
type Aggregate = (u64, u64, HashMap<String, u64>, HashMap<String, u64>);

/// Aggregates all ip-log records by a primary dimension (ip or user),
/// counting records by key and by a secondary dimension.
fn aggregate(
	primary: impl Fn(&RecordValues) -> Option<String>,
	secondary: impl Fn(&RecordValues) -> Option<String>,
) -> HashMap<String, Aggregate> {
	db()
		.get_filter(&Wildcard::new("%"))
		.into_iter()
		.fold(HashMap::new(), |mut acc, r| {
			let Some(r) = RecordValues::parse(&r) else {
				return acc;
			};
			let Some(primary) = primary(&r) else {
				return acc;
			};

			let entry =
				acc
					.entry(primary)
					.or_insert((r.time, 0_u64, HashMap::new(), HashMap::new()));
			if entry.0 < r.time {
				entry.0 = r.time
			};
			entry.1 += 1;
			*entry.2.entry(r.key.clone()).or_insert(0) += 1;
			if let Some(secondary) = secondary(&r) {
				*entry.3.entry(secondary).or_insert(0) += 1;
			}

			acc
		})
}

pub async fn by_ip(
	Extension(user_claims): Extension<auth::UserClaims>,
	ip: ClientIp,
) -> Json<Value> {
	log_query(ip, &user_claims.user);
	Json(
		cached_async("ips".into(), || {
			json!(aggregate(|r| Some(r.ip.clone()), |r| r.user.clone()))
		})
		.await,
	)
}
pub async fn by_user(
	Extension(user_claims): Extension<auth::UserClaims>,
	ip: ClientIp,
) -> Json<Value> {
	log_query(ip, &user_claims.user);
	Json(
		cached_async("users".into(), || {
			json!(aggregate(|r| r.user.clone(), |r| Some(r.ip.clone())))
		})
		.await,
	)
}

#[derive(Deserialize)]
#[serde(default)]
pub struct RecordFilter {
	ip: Option<String>,
	user: Option<String>,
	id: Option<String>,
	/// Only used by `by_anything`, max amount of records returned.
	limit: usize,
}
impl Default for RecordFilter {
	fn default() -> Self {
		Self {
			ip: None,
			user: None,
			id: None,
			limit: 1000,
		}
	}
}
impl RecordFilter {
	fn matches(&self, r: &RecordValues) -> bool {
		self.ip.as_deref().map(|ip| ip == r.ip).unwrap_or(true)
			&& self
				.user
				.as_deref()
				.map(|user| Some(user) == r.user.as_deref())
				.unwrap_or(true)
			&& self
				.id
				.as_deref()
				.map(|id| Some(id) == r.id.as_deref())
				.unwrap_or(true)
	}
	fn cache_key(&self, prefix: &str) -> String {
		format!(
			"{prefix}/{}/{}/{}",
			self.ip.as_deref().unwrap_or_default(),
			self.user.as_deref().unwrap_or_default(),
			self.id.as_deref().unwrap_or_default(),
		)
	}
}
impl From<&StatQuery> for RecordFilter {
	fn from(q: &StatQuery) -> Self {
		Self {
			ip: q.ip.to_owned(),
			user: q.user.to_owned(),
			id: q.id.to_owned(),
			limit: 0,
		}
	}
}

/// Gets the most recent records matching all the given filters.
pub async fn by_anything(
	Query(query): Query<RecordFilter>,
	Extension(user_claims): Extension<auth::UserClaims>,
	ip: ClientIp,
) -> impl IntoResponse {
	log_query(ip, &user_claims.user);
	Json(
		cached_async(
			format!("{}/{}", query.cache_key("anything"), query.limit),
			move || {
				let mut records = db()
					.get_filter(&Wildcard::new("%"))
					.into_iter()
					.filter_map(|r| RecordValues::parse(&r))
					.filter(|r| query.matches(r))
					.collect::<Vec<_>>();
				records.sort_unstable_by(|a, b| b.time.cmp(&a.time));
				records.truncate(query.limit);
				json!(records)
			},
		)
		.await,
	)
}

/// Max amount of periods `stats` will bucket into (a year of hours).
const STATS_MAX_LIMIT: usize = 24 * 365;

#[derive(Deserialize, Clone)]
#[serde(default)]
pub struct StatQuery {
	ip: Option<String>,
	user: Option<String>,
	id: Option<String>,

	key: String,
	period: usize, // in sec
	limit: usize,  // in # of periods
	total: bool,   // total instead of grouped by actions
}
impl Default for StatQuery {
	fn default() -> Self {
		Self {
			ip: None,
			user: None,
			id: None,

			key: "%".into(),
			period: 3600, // an hour
			limit: 24,    // 24 periods (hours, 1 day)
			total: false,
		}
	}
}

/// Get chunk's stats page
pub async fn stats(
	Query(query): Query<StatQuery>,
	Extension(user_claims): Extension<auth::UserClaims>,
	ip: ClientIp,
) -> impl IntoResponse {
	log_query(ip, &user_claims.user);
	let period = query.period.max(1);
	let limit = query.limit.clamp(1, STATS_MAX_LIMIT);
	let window = (limit as u64).saturating_mul(period as u64);

	Json(
		cached_async(
			format!(
				"{}/{}/{}/{}/{}",
				RecordFilter::from(&query).cache_key("stats"),
				query.key,
				period,
				limit,
				query.total
			),
			move || {
				let db = db();
				let now = get_secs();
				let wildcard = Wildcard::new(&query.key);
				let filter = RecordFilter::from(&query);
				let filtered =
					filter.ip.is_some() || filter.user.is_some() || filter.id.is_some();

				json!(db.get_filter(&wildcard).into_iter().fold(
					HashMap::new(),
					|mut acc: HashMap<String, Vec<u64>>, r| {
						let time = r.timestamp_nanos() / 1_000_000_000; // Seconds
						let time_diff = now.saturating_sub(time);
						if time_diff >= window {
							return acc;
						}

						let key = if query.total {
							"Total".into()
						} else {
							r.key().into()
						};

						if filtered {
							match RecordValues::parse(&r) {
								Some(v) if filter.matches(&v) => {},
								_ => return acc,
							}
						}

						let values = acc.entry(key).or_insert(vec![0; limit]);
						values[time_diff as usize / period] += 1;
						acc
					},
				))
			},
		)
		.await,
	)
}

#[cfg(test)]
mod tests {
	use super::*;

	/// Auditing the auditor: reading the log is itself an activity, and the
	/// one activity that used to leave no trace. `/keys` is the cheapest of
	/// the read endpoints to drive — no cache, no filters — and it goes
	/// through the same [`log_query`] the other four do.
	#[tokio::test]
	async fn a_read_logs_itself() {
		let since = common::test_env::log_db_since();
		let claims = auth::UserClaims {
			user: "nosy".into(),
			..Default::default()
		};
		let ip = XRealIp(std::net::IpAddr::from([203, 0, 113, 9]));

		keys(Extension(claims), ip).await;

		let records = common::test_env::logged_since("vreji_query", since);
		assert!(
			records
				.iter()
				.any(|r| r.user.as_deref() == Some("nosy") && r.ip == "203.0.113.9"),
			"reading /keys should log a vreji_query record, got {records:?}"
		);
	}
}
