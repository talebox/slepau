//! The wire, interim (`docs/lanli.md`, "The wire — how lanli hears"): a
//! client socket on kurji's `/stream` reacting to resource pings, and a
//! periodic full sweep besides. The self-healing shape is chunk's claims
//! reconciler's: a burst of pings debounces into one pass, a failed pass
//! retries, and the periodic sweep catches anything a lagged subscription
//! dropped — correctness by construction, not by care.
//!
//! What a sweep reads, all through kurji's librarian door (its service
//! token, `lanli:read`): the facts feed (`/facts`, hash-keyed record meta
//! incl. probe + EXIF date) and the hosts tree (`/tree/…`, names,
//! ancestors, mtimes). What it never reads: a byte of content — the
//! `blob_bytes` column in the stats is the promise made countable.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use common::{
	knobs,
	socket::ResourceSender,
	utils::{LockedAtomic, get_secs},
	vreji::log_node,
};
use lazy_static::lazy_static;
use log::{info, warn};
use serde::Deserialize;
use smuni::rules;
use tokio::sync::{Notify, watch};

use crate::{
	db::{B3, DB, DirEntry, DirInfo, Facts, SweepStats},
	kurji_url,
	pass::{self, Nudges, PassEnv},
	tier2::LISTING_CAP,
};

/// A burst of pings (or nudges) is one pass.
const DEBOUNCE: std::time::Duration = std::time::Duration::from_secs(2);
/// How long a failed pass waits — short enough that the boot race (lanli
/// can wake before media has bound) heals in one beat.
const RETRY: std::time::Duration = std::time::Duration::from_secs(5);
/// Rows per page on the doors lanli reads.
const PAGE: usize = 5_000;

lazy_static! {
	static ref NUDGE: Notify = Notify::new();
	/// What the nudge door named since the last pass — judged first.
	static ref NUDGED: std::sync::Mutex<Nudges> = std::sync::Mutex::new(Nudges::default());
}

/// Judge sooner: a ping arrived, a human touched something, or a consumer
/// opened an unjudged view. Cheap, coalescing, sync — the socket's
/// fire-and-forget `nudge` door and the media watcher both land here.
pub fn nudge() { NUDGE.notify_one(); }

/// A named nudge: this tree path's dirs jump tier 2's queue.
pub fn nudge_path(path: &str) {
	let path = path.trim_matches('/').to_string();
	let mut nudged = NUDGED.lock().unwrap();
	if !nudged.paths.contains(&path) {
		nudged.paths.push(path);
	}
	nudge();
}

/// A named nudge: this content embeds first.
pub fn nudge_b3(b3: &str) {
	let mut nudged = NUDGED.lock().unwrap();
	if !nudged.b3s.contains(&b3.to_string()) {
		nudged.b3s.push(b3.to_string());
	}
	nudge();
}

/// The pass takes the whole queue; what it can't afford this sweep stays
/// nudged for the next.
fn take_nudges() -> Nudges { std::mem::take(&mut *NUDGED.lock().unwrap()) }

/// The knob the cadence sits on.
const SWEEP_EVERY: &str = "librarian.sweep_every";

/// The periodic full sweep's cadence — the honest half of the loop (pings
/// make it prompt), asked **every tick**, so a keeper who slows the
/// librarian down is heard on the next one rather than at the next
/// restart.
fn period() -> std::time::Duration { every(knobs::secs(SWEEP_EVERY)) }

/// [`period`]'s rule over a number of seconds, so the zero case is pinned
/// without a test having to touch the process's environment.
///
/// Zero is the resting value of every count `common::knobs` hands out, and
/// each caller says what it means for them. For a cadence it can only mean
/// *however often the table says*: a sweep every no-seconds is a hot loop,
/// which is nobody's intent — so the table's own answer stands, and the
/// default still lives in `config/knobs.toml` and nowhere else.
fn every(secs: u64) -> std::time::Duration {
	let secs = if secs > 0 {
		secs
	} else {
		knobs::schema()
			.of(SWEEP_EVERY)
			.and_then(|k| k.default.as_u64())
			.unwrap_or(300)
	};
	std::time::Duration::from_secs(secs)
}

// ── what media answers, as lanli reads it ───────────────────────────────

#[derive(Deserialize, Default)]
#[serde(default)]
struct ProbeIn {
	kind: String,
	taken: Option<u64>,
	width: Option<u64>,
	height: Option<u64>,
	/// An audio file's own tags, when it has them.
	title: Option<String>,
	artist: Option<String>,
	album: Option<String>,
}

impl ProbeIn {
	/// The tags in one line — "Title — Artist · Album", whichever it has.
	fn tagged(&self) -> String {
		[&self.title, &self.artist, &self.album]
			.into_iter()
			.flatten()
			.map(|s| s.trim())
			.filter(|s| !s.is_empty())
			.enumerate()
			.fold(String::new(), |mut out, (i, s)| {
				if i == 1 {
					out.push_str(" — ");
				} else if i == 2 {
					out.push_str(" · ");
				}
				out.push_str(s);
				out
			})
	}
}

/// kurji's own verdict on when a picture was taken: the EXIF header, the
/// name, or what a person told it.
#[derive(Deserialize, Default)]
#[serde(default)]
struct TakenIn {
	ts: i64,
	confidence: String,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct FactsRowIn {
	b3: String,
	id: String,
	name: String,
	#[serde(rename = "type")]
	mime: String,
	size: u64,
	created: u64,
	probe: Option<ProbeIn>,
	owners: BTreeSet<String>,
	taken: Option<TakenIn>,
	/// `curated` (missing means curated) or `kept`.
	tier: String,
	/// How it arrived: `{how: "drop"|"ingest", batch}` — kurji's stamp.
	arrival: Option<ArrivalIn>,
	/// The probe's 64-bit dHash (kurji's `FactsRow::phash`, ask #5) —
	/// pulled to the row's own top the same way media hands it over, so
	/// the near-dup rung never unwraps `probe` for the one field it reads
	/// (`smuni::clusters`, seam 8).
	phash: Option<u64>,
}

#[derive(Deserialize, Default, Debug, Clone)]
#[serde(default)]
struct ArrivalIn {
	how: String,
	batch: String,
	/// The folder inside the drop, when a whole folder was dropped.
	path: String,
}

impl FactsRowIn {
	/// A taken date the rules may trust as the header's: the probe's, else
	/// kurji's row-level one when it came from EXIF or a person.
	fn taken(&self) -> Option<u64> {
		self.probe.as_ref().and_then(|p| p.taken).or_else(|| {
			self
				.taken
				.as_ref()
				.filter(|t| t.ts > 0 && matches!(t.confidence.as_str(), "exif" | "told"))
				.map(|t| t.ts as u64)
		})
	}

	/// …and whether that date is a **person's word** rather than a
	/// camera's. Both rungs ride the one `taken` field, so without this
	/// the wire flattened them into [`rules::DateSource::Exif`] and a
	/// date somebody typed came back out as one the box read off the
	/// bytes. Only the row's own rung can be told — the probe's is the
	/// file's, always.
	fn taken_is_told(&self) -> bool {
		self.probe.as_ref().and_then(|p| p.taken).is_none()
			&& self
				.taken
				.as_ref()
				.is_some_and(|t| t.ts > 0 && t.confidence == "told")
	}
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct FactsPageIn {
	rows: Vec<FactsRowIn>,
	more: bool,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct TreeRowIn {
	name: String,
	id: String,
	kind: String,
	size: u64,
	mtime: u64,
	blake3: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct TreePageIn {
	entries: Vec<TreeRowIn>,
	more: bool,
}

/// One place a hash sits in the tree — the display candidate.
struct Spot {
	/// The whole path, the deterministic tiebreak: smallest wins.
	path: String,
	dirs: Vec<String>,
	name: String,
	mtime: u64,
	entry: String,
}

async fn get_json<T: serde::de::DeserializeOwned>(
	client: &reqwest::Client,
	url: &str,
	query: &[(&str, String)],
) -> Result<T, String> {
	let res = client
		.get(url)
		.query(query)
		.header(
			reqwest::header::AUTHORIZATION,
			format!("Bearer {}", auth::service::mint("lanli")),
		)
		// Services take their client ip from this header when the chain is
		// local (`common::client_ip`); a service speaking for itself says so.
		.header("x-real-ip", "127.0.0.1")
		.send()
		.await
		.map_err(|err| err.to_string())?;
	if !res.status().is_success() {
		return Err(format!("{url}: {}", res.status()));
	}
	res.json().await.map_err(|err| err.to_string())
}

/// Every record's facts, paged by hash.
async fn fetch_facts(
	client: &reqwest::Client,
	base: &str,
) -> Result<Vec<FactsRowIn>, String> {
	let mut rows = Vec::new();
	let mut after = String::new();
	loop {
		let page: FactsPageIn = get_json(client, &format!("{base}/facts"), &[
			("after", after.clone()),
			("limit", PAGE.to_string()),
		])
		.await?;
		after = page.rows.last().map(|r| r.b3.clone()).unwrap_or_default();
		let more = page.more && !page.rows.is_empty();
		rows.extend(page.rows);
		if !more {
			break;
		}
	}
	Ok(rows)
}

/// Walks the whole tree, keeping one deterministic [`Spot`] per hash
/// (smallest path wins — "lanli picks one for display and heals it on the
/// next ping"), and one [`DirInfo`] per directory — tier 2's raw material:
/// names, sizes, dates, subdir counts. Never a byte of content. Returns
/// the spots, the dirs, how many files it saw, and the hashes it met only
/// under hidden paths.
///
/// `hosts/<host>/.receipts/` is machine matter — the ingest's audit
/// trail, converged (anchor §seam census) — auditable through the mount,
/// never the librarian's to file. The walk keeps that subtree out of
/// every listing and view, but still notes its hashes so [`derive`] can
/// tell "lives only in the receipts corner" apart from "has no tree spot
/// at all" (an app upload — that one is organized). Only that exact
/// corner: a user who ingests a dot-named folder of their own wants it
/// filed like anything else.
type Walked = (
	HashMap<B3, Spot>,
	BTreeMap<String, DirInfo>,
	u64,
	HashSet<B3>,
);
async fn walk_tree(client: &reqwest::Client, base: &str) -> Result<Walked, String> {
	let mut spots: HashMap<B3, Spot> = HashMap::new();
	let mut dirs: BTreeMap<String, DirInfo> = BTreeMap::new();
	let mut files = 0u64;
	let mut hidden: HashSet<B3> = HashSet::new();
	let mut stack: Vec<(String, Vec<String>, bool)> =
		vec![("root".into(), Vec::new(), false)];
	while let Some((id, chain, dark)) = stack.pop() {
		let dir_path = chain.join("/");
		let mut info = DirInfo::default();
		let mut after = String::new();
		loop {
			let page: TreePageIn = get_json(client, &format!("{base}/tree/{id}/list"), &[
				("after", after.clone()),
				("limit", PAGE.to_string()),
			])
			.await?;
			for row in &page.entries {
				let dark =
					dark || (row.name == ".receipts" && chain.len() == 2 && chain[0] == "hosts");
				match row.kind.as_str() {
					"dir" => {
						let mut chain = chain.clone();
						chain.push(row.name.clone());
						stack.push((row.id.clone(), chain, dark));
						if dark {
							continue;
						}
						info.subdirs += 1;
						info.entries.push(DirEntry {
							name: row.name.clone(),
							size: 0,
							mtime_secs: 0,
							dir: true,
						});
					},
					"file" => {
						if dark {
							if let Some(b3) = &row.blake3 {
								hidden.insert(b3.clone());
							}
							continue;
						}
						files += 1;
						info.total_files += 1;
						info.entries.push(DirEntry {
							name: row.name.clone(),
							size: row.size,
							mtime_secs: row.mtime / 1_000_000_000,
							dir: false,
						});
						let Some(b3) = &row.blake3 else { continue };
						info.files.insert(b3.clone());
						let path = format!("{}/{}", chain.join("/"), row.name);
						let better = spots.get(b3).is_none_or(|spot| path < spot.path);
						if better {
							spots.insert(b3.clone(), Spot {
								path,
								dirs: chain.clone(),
								name: row.name.clone(),
								mtime: row.mtime,
								entry: row.id.clone(),
							});
						}
					},
					_ => {},
				}
			}
			after = page
				.entries
				.last()
				.map(|r| r.name.clone())
				.unwrap_or_default();
			if !page.more || after.is_empty() {
				break;
			}
		}
		if dark {
			continue;
		}
		// The listing sample is the first N sorted — deterministic, so the
		// same dir on the second machine hashes to the same tier-2 question
		info.entries.sort_by(|a, b| a.name.cmp(&b.name));
		info.entries.truncate(LISTING_CAP);
		dirs.insert(dir_path, info);
	}
	Ok((spots, dirs, files, hidden))
}

/// The deterministic join: kurji's rows × the tree's spots → facts, one
/// per hash. Pure, so regeneration is idempotent by construction. Content
/// media holds no record for is skipped — no owner could see it anyway.
/// Content living *only* under hidden paths (receipts, machine matter) is
/// skipped too: auditable through the mount, never filed into a view.
fn derive(
	rows: &[FactsRowIn],
	spots: &HashMap<B3, Spot>,
	hidden: &HashSet<B3>,
) -> BTreeMap<B3, Facts> {
	let mut out = BTreeMap::new();
	for row in rows {
		let spot = spots.get(&row.b3);
		if spot.is_none() && hidden.contains(&row.b3) {
			continue;
		}
		let dirs: &[String] = spot.map(|s| s.dirs.as_slice()).unwrap_or(&[]);
		let name = spot
			.map(|s| s.name.clone())
			.filter(|n| !n.is_empty())
			.or_else(|| Some(row.name.clone()).filter(|n| !n.is_empty()))
			.unwrap_or_else(|| row.id.clone());
		// The tree's own report, or nothing: a web drop, a phone upload, a
		// tavla attachment has no spot and therefore no mtime — `created`
		// is when kurji's *record* was made, which is "now" for every one
		// of them. Lending it out as an mtime would tell `pass::settled`
		// the bytes are newborn and hold every drop for `SETTLE_SECS`
		// before a single look — verbatim the failure `docs/kurji.md`'s
		// churn discipline says the gate avoids. A fact with no mtime is
		// honestly `0`, and `0` is never gated.
		let mtime = spot.map(|s| s.mtime).unwrap_or(0);
		let verdict = rules::judge(&rules::Input {
			name: &name,
			dirs,
			mime: &row.mime,
			probe_kind: row.probe.as_ref().map(|p| p.kind.as_str()),
			taken: row.taken(),
			taken_told: row.taken_is_told(),
			// Dating is the one place `created` still stands in: EXIF and
			// the name go first, and a drop with neither is better dated
			// the day it arrived than at the epoch (`rules::judge`'s
			// precedence, and `DateSource::Mtime` says it was the fallback).
			mtime_secs: if mtime > 0 {
				mtime / 1_000_000_000
			} else {
				row.created
			},
		});
		out.insert(row.b3.clone(), Facts {
			kind: verdict.kind.into(),
			date: verdict.date_secs,
			source: verdict.date_source,
			labels: verdict.labels,
			name,
			entry: spot.map(|s| s.entry.clone()).unwrap_or_default(),
			media: row.id.clone(),
			size: row.size,
			mtime,
			owners: row.owners.clone(),
			rules: verdict.rules,
			created: row.created,
			kept: row.tier == "kept",
			arrived: row
				.arrival
				.as_ref()
				.map(|a| a.how.clone())
				.unwrap_or_default(),
			drop: row
				.arrival
				.as_ref()
				.filter(|a| a.how == "drop")
				.map(|a| a.batch.clone())
				.unwrap_or_default(),
			drop_path: row
				.arrival
				.as_ref()
				.filter(|a| a.how == "drop")
				.map(|a| a.path.clone())
				.unwrap_or_default(),
			ingest: row
				.arrival
				.as_ref()
				.filter(|a| a.how == "ingest")
				.map(|a| a.batch.clone())
				.unwrap_or_default(),
			phash: row.phash,
			pixels: row
				.probe
				.as_ref()
				.and_then(|p| Some(p.width? * p.height?))
				.unwrap_or(0),
			tagged: row.probe.as_ref().map(ProbeIn::tagged).unwrap_or_default(),
			..Default::default()
		});
	}
	out
}

/// One full pass: read facts + tree, judge, diff in, reindex.
async fn sweep_once(
	client: &reqwest::Client,
	base: &str,
	db: &LockedAtomic<DB>,
	env: &PassEnv,
) -> Result<(SweepStats, u64, bool), String> {
	let start = std::time::Instant::now();
	let rows = fetch_facts(client, base).await?;
	let (spots, dirs, files, hidden) = walk_tree(client, base).await?;
	let mut new = derive(&rows, &spots, &hidden);
	let changed = {
		let mut db = db.write().unwrap();
		// What the model saw rides the facts, refilled from the cache on
		// every derive — a dropped savefile and a re-sweep rebuild the
		// captions
		db.fill_looks(&mut new);
		let changed = db.replace_facts(new);
		db.set_dirs(dirs);
		changed
	};
	// The free rungs belong to the derivation, not to the budgeted pass
	// behind it: the shelves a person reads the moment this sweep is
	// accounted for are this sweep's own folds (`pass::derive_free`) — run
	// off the async runtime, because the embedder and the ladder are plain
	// CPU for as long as a big corpus takes, and a worker that runs them
	// inline holds the I/O driver: every door on the box goes deaf until
	// the folds land.
	let (vectored, folded) = {
		let (env, db, settled) = (env.clone(), db.clone(), changed == 0);
		let derived =
			tokio::task::spawn_blocking(move || pass::derive_free(&env, &db, settled)).await;
		match derived {
			Ok(derived) => derived,
			Err(err) => {
				warn!("The free rungs didn't finish ({err}); the next sweep re-derives them.");
				(0, false)
			},
		}
	};
	let stats = SweepStats {
		files,
		uniques: db.read().unwrap().facts_len() as u64,
		changed,
		// No code path here fetches content; stated, not measured. Tier 3's
		// size-capped byte lease lives in the semantic pass and is counted
		// there (`PassStats::blob_bytes`) — the deterministic sweep judges
		// from facts alone, forever.
		blob_bytes: 0,
		ms: start.elapsed().as_millis() as u64,
		when: get_secs(),
	};
	db.write().unwrap().last_sweep = Some(stats);
	Ok((stats, vectored, folded))
}

/// The reconciler: wake on [`nudge`], debounce, sweep; open with a boot
/// sweep; keep a periodic one going regardless.
pub async fn sweep_service(
	db: LockedAtomic<DB>,
	resource_tx: ResourceSender,
	mut shutdown_rx: watch::Receiver<()>,
) {
	let Some(base) = kurji_url() else {
		warn!(
			"No KURJI_URL/KURJI_SOCKET; there are no facts to read, so nothing gets judged."
		);
		return;
	};
	// Patient, not infinite: a household model answers one request at a
	// time, so a call queued behind a person's own question can take
	// minutes — and one that never answers must not hold the next sweep,
	// the told facts or a shutdown hostage. A timeout is a transport
	// error: nothing cached, asked again next sweep.
	let client = reqwest::Client::builder()
		.connect_timeout(std::time::Duration::from_secs(pass::CONNECT_SECS))
		.timeout(std::time::Duration::from_secs(pass::REQUEST_SECS))
		.build()
		.expect("a plain http client builds");
	// When the next pass is due; the boot sweep is immediate.
	let mut due = Some(tokio::time::Instant::now());
	// Failures repeat on the retry cadence; say so once, not once per try.
	let mut failing = false;

	loop {
		let deadline = due.unwrap_or_else(|| {
			tokio::time::Instant::now() + std::time::Duration::from_secs(3600)
		});
		tokio::select! {
			_ = shutdown_rx.changed() => break,
			_ = NUDGE.notified() => {
				let prompt = tokio::time::Instant::now() + DEBOUNCE;
				due = Some(due.map_or(prompt, |d| d.min(prompt)));
			},
			_ = tokio::time::sleep_until(deadline), if due.is_some() => {
				// A round runs *inside* this arm, so nothing below is watching
				// the shutdown any more — and a call to a busy household model
				// is allowed 300s (`pass::REQUEST_SECS`) to answer. The lane
				// gives a service 5s to go before SIGKILL, so a plain `.await`
				// here is exactly the hostage the client's comment above swears
				// off: TERM arrives, `Slepau::run` joins this task, and the
				// process is killed mid-seal with `finish()` never run. Race
				// both long awaits instead. Nothing earned is lost by losing
				// the race: every judgment is `remember`ed into the db as it
				// lands, and the in-flight call was already a transport
				// failure's worth of work — asked again next boot.

				// Tiers 2–3's settings, asked fresh every sweep: a keeper who
				// points the big model somewhere else from a phone is heard on
				// the next one, with nothing to restart. The sweep reads them
				// too, for the free rungs it derives with the facts.
				let pass_env = PassEnv::from_env();
				let swept = tokio::select! {
					_ = shutdown_rx.changed() => break,
					r = sweep_once(&client, &base, &db, &pass_env) => r,
				};
				match swept {
					Ok((stats, vectored, folded)) => {
						if stats.changed > 0 || folded {
							// Facets moved — open views re-request off this
							resource_tx.send("facets".into()).ok();
						}
						if stats.changed > 0 {
							info!(
								"Swept {} files: {} judged contents, {} changed, 0 bytes fetched.",
								stats.files, stats.uniques, stats.changed
							);
							// The sweep's account for the honesty widget:
							// files seen, uniques, changed, blob bytes, ms
							log_node("lanli_sweep", [
								stats.files,
								stats.uniques,
								stats.changed,
								stats.blob_bytes,
								stats.ms,
							]);
						}
						// The semantic pass — evidence and judgment, budgeted,
						// nudged dirs and hashes first. Idles without
						// upstreams; the free cluster rung and the
						// deterministic floor stand regardless.
						let nudges = take_nudges();
						let token = auth::service::mint("lanli");
						let (p, moved) = tokio::select! {
							_ = shutdown_rx.changed() => break,
							r = pass::pass_once(&pass_env, &token, &client, &db, &nudges) => r,
						};
						// Written down while it's fresh: a pass's judgments were
						// paid for in model calls, and a told fact can't be
						// recomputed at all — neither waits for a shutdown
						// The vectors ride the savefile too, and a pass that only
						// embedded still has something that cost CPU to lose
						let spent = p.look_calls
							+ p.hear_calls + p.judge_calls
							+ p.embedded + p.vectored
							+ vectored;
						if stats.changed > 0 || moved || folded || spent > 0 {
							common::init::save_db(crate::serve::conf(), &db, false);
						}
						if moved {
							resource_tx.send("facets".into()).ok();
						}
						if p.judge_calls + p.judge_hits + p.judge_refusals > 0 {
							// The judgment's meter — the landlord clause,
							// watched: calls, cache hits, refusals, budget
							log_node("lanli_judge", [
								p.judge_calls,
								p.judge_hits,
								p.judge_refusals,
								p.judge_budget,
								0,
							]);
						}
						if p.look_calls + p.look_hits + p.look_refusals > 0 {
							// The look's meter: photos shown, cache hits,
							// refusals, budget
							log_node("lanli_look", [
								p.look_calls,
								p.look_hits,
								p.look_refusals,
								p.look_budget,
								0,
							]);
						}
						if p.hear_calls + p.hear_hits + p.hear_refusals > 0 {
							// The listen's meter: excerpts sent, cache hits,
							// refusals, budget
							log_node("lanli_hear", [
								p.hear_calls,
								p.hear_hits,
								p.hear_refusals,
								p.hear_budget,
								0,
							]);
						}
						if p.embedded + p.embed_skipped > 0 {
							// embedded, skipped (too big), lease bytes, groups
							log_node("lanli_tier3", [
								p.embedded,
								p.embed_skipped,
								p.blob_bytes,
								p.clusters,
								p.ms,
							]);
						}
						failing = false;
						due = Some(tokio::time::Instant::now() + period());
					},
					Err(err) => {
						if !failing {
							warn!(
								"Couldn't read kurji's facts ({err}); retrying every {}s.",
								RETRY.as_secs()
							);
							failing = true;
						}
						due = Some(tokio::time::Instant::now() + RETRY);
					},
				}
			}
		}
	}
}

/// The prompt half: a client socket on kurji's `/stream` (the service
/// token opens it — kurji's `librarian::stream_auth`). Any resource ping
/// is a nudge; the sweep decides what actually moved. Reconnects forever;
/// the periodic sweep covers the gaps.
pub async fn watch_service(mut shutdown_rx: watch::Receiver<()>) {
	use futures_util::StreamExt;
	use tokio_tungstenite::tungstenite::client::IntoClientRequest;

	let Some(base) = kurji_url() else { return };
	let url = format!("{}/stream", base.replacen("http", "ws", 1));
	let mut failing = false;

	loop {
		let request = url.as_str().into_client_request().ok().and_then(|mut req| {
			let token = format!("Bearer {}", auth::service::mint("lanli"))
				.parse()
				.ok()?;
			req
				.headers_mut()
				.insert(reqwest::header::AUTHORIZATION, token);
			Some(req)
		});
		let Some(request) = request else {
			warn!("'{url}' isn't a socket address; the watcher is off (the sweep still runs).");
			return;
		};

		tokio::select! {
			_ = shutdown_rx.changed() => return,
			connected = tokio_tungstenite::connect_async(request) => {
				match connected {
					Ok((mut stream, _)) => {
						info!("Listening to kurji's stream.");
						failing = false;
						// Anything said is a reason to look; the sweep
						// re-derives, so over-nudging costs a debounce.
						loop {
							tokio::select! {
								_ = shutdown_rx.changed() => return,
								m = stream.next() => match m {
									Some(Ok(m)) if m.is_text() => nudge(),
									Some(Ok(_)) => {},
									_ => break,
								},
							}
						}
					},
					Err(err) => {
						if !failing {
							warn!(
								"Couldn't listen to kurji's stream ({err}); \
								 retrying every {}s.",
								RETRY.as_secs()
							);
							failing = true;
						}
					},
				}
			},
		}
		tokio::select! {
			_ = shutdown_rx.changed() => return,
			_ = tokio::time::sleep(RETRY) => {},
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	/// Zero seconds is not a hot loop. It is the resting value of every
	/// count the box hands out, and for a cadence it can only mean
	/// *however often the table says*.
	#[test]
	fn a_cadence_of_no_seconds_is_the_tables_own() {
		assert_eq!(every(0), std::time::Duration::from_secs(300));
		assert_eq!(every(0), every(300), "and 300 is what the table says");
		assert_eq!(every(60), std::time::Duration::from_secs(60));
		assert_eq!(every(3600), std::time::Duration::from_secs(3600));
	}

	/// …and the 300 above is the table's, not a second copy living here.
	#[test]
	fn the_cadences_default_lives_in_the_table() {
		let (value, origin) = knobs::resolve_from(SWEEP_EVERY, &BTreeMap::new(), |_| None);
		assert_eq!(value, serde_json::json!(300));
		assert_eq!(origin, knobs::Origin::Default);
		// The installer's spelling still reaches it.
		let (value, origin) = knobs::resolve_from(SWEEP_EVERY, &BTreeMap::new(), |asked| {
			(asked == "LANLI_SWEEP_SECS").then(|| "900".to_string())
		});
		assert_eq!(value, serde_json::json!(900));
		assert_eq!(origin, knobs::Origin::Env {
			name: "LANLI_SWEEP_SECS".into(),
		});
		assert_eq!(every(900), std::time::Duration::from_secs(900));
	}

	fn facts_row(b3: &str, name: &str, mime: &str, taken: Option<u64>) -> FactsRowIn {
		FactsRowIn {
			b3: b3.into(),
			id: format!("id_{b3}"),
			name: name.into(),
			mime: mime.into(),
			size: 9,
			created: 1_600_000_000,
			probe: taken.map(|t| ProbeIn {
				kind: "raw".into(),
				taken: Some(t),
				..Default::default()
			}),
			owners: ["anna".to_string()].into(),
			..Default::default()
		}
	}

	fn spot(path: &str, entry: &str, mtime: u64) -> Spot {
		let mut parts: Vec<String> = path.split('/').map(String::from).collect();
		let name = parts.pop().unwrap();
		Spot {
			path: path.into(),
			dirs: parts,
			name,
			mtime,
			entry: entry.into(),
		}
	}

	const JULY4: u64 = 1_562_198_400;

	/// A kurji that answers the two doors a sweep reads: the facts page,
	/// and a tree with nothing in it (a row with no spot is still a fact —
	/// `derive` falls back to the row's own name).
	async fn fake_kurji(rows: Vec<serde_json::Value>) -> String {
		use axum::{Json, Router, routing::get};
		let rows = std::sync::Arc::new(serde_json::json!({
			"rows": rows, "more": false
		}));
		let app = Router::new()
			.route(
				"/facts",
				get(move || {
					let rows = rows.clone();
					async move { Json((*rows).clone()) }
				}),
			)
			.route(
				"/tree/{id}/list",
				get(|| async { Json(serde_json::json!({ "entries": [], "more": false })) }),
			);
		let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
		let addr = listener.local_addr().unwrap();
		tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
		format!("http://{addr}")
	}

	/// **The folds land with the sweep's account, never behind it.**
	///
	/// `dups/` is the near-dup ladder's own shelf, and a cluster folds to
	/// one row everywhere else it shows (`docs/lanli.md`, "Shelves"). Those
	/// shelves are promised idempotent — "a pure function of the datasets"
	/// — and "regenerable and proven so: dropping the savefile and
	/// re-sweeping rebuilds identical shelves". Clusters never ride the
	/// savefile, so a box holds none until something derives them: with the
	/// ladder only at the tail of the budgeted pass, every restart answered
	/// its shelves unfolded until the last lease, look and judgment came
	/// back — and two boxes holding the very same facts disagreed for as
	/// long as that took. Rung 1 and the ladder cost no model, no network
	/// and no budget, so they run with the facts they render over.
	#[tokio::test]
	async fn the_sweeps_account_and_its_folds_land_together() {
		keys();
		// A burst: three shots, one owner, one dHash — the free rung, no
		// name, size or model in common to have caught them.
		let rows: Vec<serde_json::Value> = (1..=3)
			.map(|i| {
				serde_json::json!({
					"b3": format!("{i:02}").repeat(32),
					"id": format!("id{i}"),
					"name": format!("IMG_000{i}.jpg"),
					"type": "image/jpeg",
					"size": 4_000_000,
					"created": JULY4,
					"owners": ["anna"],
					"phash": 42,
					"probe": { "kind": "photo", "taken": JULY4 },
				})
			})
			.collect();
		let base = fake_kurji(rows).await;
		let dir =
			std::env::temp_dir().join(format!("lanli_sweep_folds_{}", std::process::id()));
		std::fs::remove_dir_all(&dir).ok();
		std::fs::create_dir_all(&dir).unwrap();
		let env = PassEnv {
			db_path: dir.join("db.json").to_string_lossy().into_owned(),
			..Default::default()
		};

		let db: LockedAtomic<DB> = std::sync::Arc::new(std::sync::RwLock::new(DB::default()));
		let client = reqwest::Client::new();
		let (stats, vectored, folded) = sweep_once(&client, &base, &db, &env).await.unwrap();
		assert_eq!(stats.uniques, 3);
		assert_eq!(vectored, 3, "rung 1 embedded inside the sweep");
		assert!(folded, "…and the ladder folded the burst");

		let db = db.read().unwrap();
		assert!(db.last_sweep.is_some(), "the account stands");
		let dups = db.facet("anna", "dups").unwrap();
		assert_eq!(dups["dirs"].as_array().unwrap().len(), 1, "{dups}");
		assert_eq!(dups["dirs"][0]["count"], 3);
		// …and the timeline already reads it: one row for the burst, and
		// every member marked wherever it does show
		let july = db.facet("anna", "date/2019/07").unwrap();
		let files = july["files"].as_array().unwrap();
		assert_eq!(files.len(), 1, "{july}");
		assert_eq!(files[0]["dup_count"], 3);
		let images = db.facet("anna", "kind/image").unwrap();
		let cluster = &files[0]["dup_cluster"];
		assert!(
			images["files"]
				.as_array()
				.unwrap()
				.iter()
				.all(|f| f["dup_cluster"] == *cluster),
			"{images}"
		);
		std::fs::remove_dir_all(&dir).ok();
	}

	/// **A shutdown is not a hostage.**
	///
	/// The sweep's client is patient on purpose — a household model answers
	/// one request at a time, so `pass::REQUEST_SECS` gives it 300s. The
	/// lane gives a service 5s to go before SIGKILL, and in the one binary
	/// `talebox`'s `serve::run` waits for *every* carried service to join
	/// before it writes anything or re-execs. So a round that runs to
	/// completion inside its select arm holds the whole box down: `finish()`
	/// never writes lanli's DB and cache, and a staged self-update never
	/// takes its re-exec.
	/// Key files for the service token the sweep mints on its way out the
	/// door — `auth::validate::KP` panics without them, and a worktree has
	/// none. tavla grows its own for the same reason (`tavla::lifecycle`):
	/// auth's `test_env` is `pub(crate)` over there.
	fn keys() {
		static ONCE: std::sync::Once = std::sync::Once::new();
		ONCE.call_once(|| {
			use pasetors::{
				keys::{AsymmetricKeyPair, Generate},
				version4::V4,
			};
			let dir = std::path::Path::new(concat!(
				env!("CARGO_MANIFEST_DIR"),
				"/../../.tmp/test_lanli_keys"
			));
			std::fs::remove_dir_all(dir).ok();
			std::fs::create_dir_all(dir).unwrap();
			let kp = AsymmetricKeyPair::<V4>::generate().unwrap();
			std::fs::write(dir.join("public.k"), kp.public.as_bytes()).unwrap();
			std::fs::write(dir.join("secret.k"), kp.secret.as_bytes()).unwrap();
			// FIXME: Audit that the environment access only happens in single-threaded code.
			unsafe { std::env::set_var("K_PUBLIC", dir.join("public.k")) };
			// FIXME: Audit that the environment access only happens in single-threaded code.
			unsafe { std::env::set_var("K_SECRET", dir.join("secret.k")) };
		});
	}

	#[tokio::test]
	async fn a_shutdown_doesnt_wait_for_a_door_that_never_answers() {
		keys();
		// A door that accepts and then says nothing, ever. The sweep's first
		// request stays pending until the client's own timeout, minutes off.
		let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
		let addr = listener.local_addr().unwrap();
		let door = tokio::spawn(async move {
			let mut open = Vec::new();
			while let Ok((conn, _)) = listener.accept().await {
				open.push(conn);
			}
		});
		unsafe { std::env::set_var("LANLI_KURJI_URL", format!("http://{addr}")) };

		let db = std::sync::Arc::new(std::sync::RwLock::new(DB::default()));
		let (resource_tx, _resource_rx) = tokio::sync::broadcast::channel(16);
		let (shutdown_tx, shutdown_rx) = watch::channel(());
		let sweeper = tokio::spawn(sweep_service(db, resource_tx, shutdown_rx));

		// Long enough for the boot sweep to be hanging on that door — and
		// checked, because a sweeper that fell over early would make the
		// assertion below pass without ever proving anything.
		tokio::time::sleep(std::time::Duration::from_millis(300)).await;
		assert!(
			!sweeper.is_finished(),
			"the sweep was supposed to be stuck on the silent door"
		);

		shutdown_tx.send(()).ok();
		tokio::time::timeout(std::time::Duration::from_secs(5), sweeper)
			.await
			.expect("the sweep held the shutdown hostage")
			.expect("the sweep panicked on the way down");

		door.abort();
		unsafe { std::env::remove_var("LANLI_KURJI_URL") };
	}

	#[test]
	fn derivation_joins_facts_with_the_tree_and_is_deterministic() {
		let rows = vec![
			facts_row("aa", "shot.tif", "image/tiff", Some(JULY4 + 45_000)),
			facts_row("bb", "", "", None),
		];
		let mut spots = HashMap::new();
		spots.insert(
			"aa".to_string(),
			spot("hosts/laptop/photos/shot.tif", "e_aa", 42_000_000_000),
		);
		spots.insert(
			"bb".to_string(),
			spot(
				"hosts/laptop/Screenshots/Screenshot_2021-06-13.png",
				"e_bb",
				42_000_000_000,
			),
		);
		let facts = derive(&rows, &spots, &HashSet::new());

		let a = &facts[&"aa".to_string()];
		assert_eq!(a.kind, "image");
		assert_eq!(
			(a.date, a.source),
			(JULY4 + 45_000, rules::DateSource::Exif),
			"EXIF from the probe-only pass dates it"
		);
		assert_eq!((a.entry.as_str(), a.media.as_str()), ("e_aa", "id_aa"));
		assert_eq!(a.owners, ["anna".to_string()].into());

		let b = &facts[&"bb".to_string()];
		assert_eq!(b.name, "Screenshot_2021-06-13.png", "the tree names it");
		assert!(b.labels.contains("screenshot"));
		assert_eq!(b.source, rules::DateSource::Name);

		// Pure: the same join again is byte-identical
		assert_eq!(facts, derive(&rows, &spots, &HashSet::new()));
	}

	/// **A drop is not newborn bytes.** Anything with no place in the
	/// tree — a web drop, a phone upload, a tavla attachment — has no
	/// mtime to report, and `created` is when kurji's *record* was made:
	/// "now", every time. Lending that out as an mtime tells
	/// `pass::settled` the bytes are still landing and holds the whole
	/// drop for `SETTLE_SECS` (6 h) before one look, one listen or one
	/// judgment — verbatim the failure `docs/kurji.md`'s churn discipline
	/// says the gate avoids. So: no spot, no mtime, no gate. Dating still
	/// falls back to the day it arrived — that is a *date*, not evidence
	/// of youth.
	#[test]
	fn a_drop_with_no_place_in_the_tree_carries_no_mtime_and_waits_for_nothing() {
		let now = 1_600_000_000; // `facts_row`'s own `created`
		let mut row = facts_row("dd", "sunset.jpg", "image/jpeg", None);
		row.arrival = Some(ArrivalIn {
			how: "drop".into(),
			batch: "drop_1".into(),
			path: String::new(),
		});
		let facts = derive(&[row], &HashMap::new(), &HashSet::new());
		let d = &facts[&"dd".to_string()];
		assert_eq!(d.mtime, 0, "nothing reported an mtime for it");
		assert!(
			crate::pass::settled(d, now),
			"a drop waits for nothing — it looks, listens and judges at once"
		);
		// …and it is still dated the day it arrived, not the epoch
		assert_eq!((d.date, d.source), (now, rules::DateSource::Mtime));

		// The tree's own report is untouched: a real mtime still gates
		let mut spots = HashMap::new();
		spots.insert(
			"dd".to_string(),
			spot("hosts/laptop/pics/sunset.jpg", "e_dd", now * 1_000_000_000),
		);
		let facts = derive(
			&[facts_row("dd", "sunset.jpg", "image/jpeg", None)],
			&spots,
			&HashSet::new(),
		);
		let d = &facts[&"dd".to_string()];
		assert_eq!(d.mtime, now * 1_000_000_000);
		assert!(!crate::pass::settled(d, now), "just written, still landing");
	}

	#[test]
	fn medias_own_taken_and_tier_ride_the_row() {
		// No probe, but media says EXIF dated it — the rules trust that
		let mut row = facts_row("ee", "shot.jpg", "image/jpeg", None);
		row.taken = Some(TakenIn {
			ts: JULY4 as i64,
			confidence: "exif".into(),
		});
		row.tier = "kept".into();
		let facts = derive(&[row], &HashMap::new(), &HashSet::new());
		let e = &facts[&"ee".to_string()];
		assert_eq!((e.date, e.source), (JULY4, rules::DateSource::Exif));
		assert!(e.kept);
		assert_eq!(e.created, 1_600_000_000);
		// A name-confidence taken isn't a header: the name rule owns that
		let mut row = facts_row("ff", "IMG_0001.jpg", "image/jpeg", None);
		row.taken = Some(TakenIn {
			ts: JULY4 as i64,
			confidence: "name".into(),
		});
		let facts = derive(&[row], &HashMap::new(), &HashSet::new());
		assert_eq!(facts[&"ff".to_string()].source, rules::DateSource::Mtime);
		assert!(!facts[&"ff".to_string()].kept, "missing tier is curated");
	}

	/// **A person's word arrives as a person's word.** kurji's `told`
	/// rung and its `exif` rung ride the one `taken` field, and this join
	/// used to hand both to the rules as the header's — so a date
	/// somebody typed came back out stamped `exif`, indistinguishable
	/// from one the box read off the bytes, and nothing downstream could
	/// tell a fact from a correction. It still files under `date/…`,
	/// because a told date is a real date: `DB::keys_of` and
	/// `db::confident` both ask only whether the source beats mtime.
	#[test]
	fn a_told_date_stays_a_persons_word_and_still_files_by_date() {
		let mut row = facts_row("tt", "IMG_0001.jpg", "image/jpeg", None);
		row.taken = Some(TakenIn {
			ts: JULY4 as i64,
			confidence: "told".into(),
		});
		let facts = derive(&[row], &HashMap::new(), &HashSet::new());
		let t = &facts[&"tt".to_string()];
		assert_eq!((t.date, t.source), (JULY4, rules::DateSource::Told));
		assert_ne!(
			t.source,
			rules::DateSource::Mtime,
			"which is what files it under date/<year>/<month>"
		);
		assert!(
			crate::db::confident(t),
			"a person's word is better than mtime, so tier 2 has nothing to add"
		);

		// The probe's own EXIF still outranks it and is still the
		// camera's: a person's word only becomes the header's when
		// nothing read one off the bytes.
		let mut row = facts_row("uu", "IMG_0002.jpg", "image/jpeg", Some(JULY4 + 45_000));
		row.taken = Some(TakenIn {
			ts: JULY4 as i64,
			confidence: "told".into(),
		});
		let facts = derive(&[row], &HashMap::new(), &HashSet::new());
		let u = &facts[&"uu".to_string()];
		assert_eq!(
			(u.date, u.source),
			(JULY4 + 45_000, rules::DateSource::Exif)
		);
	}

	/// kurji's `arrival.batch` is the ingest run's own stamp
	/// (`ingest_<ts>_<rand>`) exactly as it is the drop's — `crate::
	/// arrivals` (seam 7) needs it to tell one ingest run from another,
	/// which the join dropped silently before this seam (only a drop's
	/// batch rode `Facts::drop`). The phash rides too, untouched, for the
	/// near-dup rung (seam 8).
	#[test]
	fn an_ingest_batch_and_a_phash_ride_the_row() {
		let mut row = facts_row("gg", "shot.jpg", "image/jpeg", None);
		row.arrival = Some(ArrivalIn {
			how: "ingest".into(),
			batch: "ingest_1_abc".into(),
			path: String::new(),
		});
		row.phash = Some(0xDEAD_BEEF);
		let facts = derive(&[row], &HashMap::new(), &HashSet::new());
		let g = &facts[&"gg".to_string()];
		assert_eq!(g.arrived, "ingest");
		assert_eq!(g.ingest, "ingest_1_abc");
		assert!(g.drop.is_empty(), "an ingest never wears a drop batch");
		assert_eq!(g.phash, Some(0xDEAD_BEEF));

		// A drop never wears an ingest batch either
		let mut row = facts_row("hh", "shot2.jpg", "image/jpeg", None);
		row.arrival = Some(ArrivalIn {
			how: "drop".into(),
			batch: "drop_1".into(),
			path: String::new(),
		});
		let facts = derive(&[row], &HashMap::new(), &HashSet::new());
		assert!(facts[&"hh".to_string()].ingest.is_empty());
	}

	#[test]
	fn a_record_with_no_tree_spot_still_gets_judged() {
		// A gallery upload: no path, no mtime — record name and created
		let rows = vec![facts_row("cc", "song.mp3", "audio/mpeg", None)];
		let facts = derive(&rows, &HashMap::new(), &HashSet::new());
		let c = &facts[&"cc".to_string()];
		assert_eq!(c.kind, "audio");
		assert_eq!(c.source, rules::DateSource::Mtime);
		assert_eq!(c.date, 1_600_000_000, "created stands in for mtime");
		assert!(c.entry.is_empty());
	}

	#[test]
	fn hidden_only_content_is_never_filed() {
		// A receipt: media holds the blob, the tree holds it only under
		// `.receipts/` — auditable through the mount, never a view's row
		let rows = vec![facts_row("dd", "receipt.txt", "text/plain", None)];
		let hidden: HashSet<B3> = ["dd".to_string()].into();
		assert!(derive(&rows, &HashMap::new(), &hidden).is_empty());
		// …but the same hash with a visible spot is organized normally:
		// hidden means "only lives in a hidden corner", not "tainted"
		let mut spots = HashMap::new();
		spots.insert(
			"dd".to_string(),
			spot("hosts/laptop/notes/receipt.txt", "e_dd", 0),
		);
		assert_eq!(derive(&rows, &spots, &hidden).len(), 1);
	}
}
