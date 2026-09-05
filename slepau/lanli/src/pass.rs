//! The semantic pass — the look, tiers 2–4 and the proposal derivation,
//! run after every sweep, still zero cloud unless the household pointed
//! the URLs somewhere else (the landlord clause, a config choice, watched
//! through the meter).
//!
//! The honesty rules, enforced here:
//!
//! - **every judgment cached by input hash** — a second pass (or a second
//!   machine with the same listings/contents) re-derives nothing;
//! - **budgeted** — [`PassEnv::budget`] tier-2 calls,
//!   [`PassEnv::look_budget`] looks and [`PassEnv::tier4_budget`] tier-4
//!   calls per sweep, metered to vreji (`lanli_tier2`, `lanli_look`,
//!   `lanli_tier4`) and visible in `status`;
//! - **the nudge jumps the queue** — a nudged path's dirs are judged
//!   first, a nudged hash is looked at, embedded and tier-4-judged first;
//! - **content stays size-capped** — tiers 3–4's only byte path is
//!   media's lease (`/librarian/blob/{hash}?max=…`), and an over-cap
//!   answer (413) is a *named, cached* skip, never a retry loop; the
//!   look's only byte path is media's JPEG thumb
//!   (`/librarian/thumb/{hash}?max=…`), the same gate, size-capped too;
//! - **no model, no problem** — with no upstream configured, tiers 2 and
//!   4 and the embeddings idle; the stem rung of the clusters still runs,
//!   free — and the deterministic date proposals still derive;
//! - **proposals, never actions** — the derivation writes lanli's own
//!   table and nothing else; media moves only when a human's token runs
//!   the accepted ops (`crate::proposals`).

use std::collections::{BTreeMap, BTreeSet};

use common::utils::{LockedAtomic, get_secs};
use log::warn;
use serde_json::{Value, json};

use crate::{
	clusters::{self, COSINE_THRESHOLD, Member},
	db::{B3, DB, DirInfo, Judgment, PassStats},
	look, tier2, tier4,
	vectors::{self, VectorFile},
};

/// Tier 2's default per-sweep call cap. The doc budgets 3–5k ambiguous
/// dirs at "an evening on a household 7B": at the sweep's 5-minute
/// cadence this covers them in one, cached forever after.
pub const DEFAULT_TIER2_BUDGET: u64 = 64;

/// Tier 4's default per-sweep call cap — deliberately the smallest
/// number here: this is the expensive tier, per-file, with content, at
/// the big model. The doc's residue is "hundreds of files, ever"; two
/// per five-minute sweep clears a few hundred in a day without ever
/// surprising anyone's bill — or crowding a box a person is using. (`LANLI_TIER4_BUDGET` tunes it; no
/// `LANLI_UPSTREAM_URL` means zero calls regardless.)
pub const DEFAULT_TIER4_BUDGET: u64 = 2;

/// The look's default per-sweep cap — one thumb a second on a household
/// box, so a sweep's looks fit inside the sweep's own cadence.
/// (`LANLI_LOOK_BUDGET` tunes it; no `LANLI_UPSTREAM_SMALL_URL` means zero
/// looks regardless.)
pub const DEFAULT_LOOK_BUDGET: u64 = 64;

/// The byte lease's default cap — text worth embedding fits in 256 KiB;
/// what doesn't is skipped with a named reason, never streamed whole.
pub const DEFAULT_BLOB_MAX: u64 = 256 * 1024;

/// How many contents one pass will embed — bounds a pass's wall time; the
/// rest queue for the next sweep.
pub const EMBED_BATCH: usize = 256;

/// How long one model call may take. Generous on purpose: a household box
/// answers one request at a time, and the librarian's call may sit behind
/// a person's own question for minutes. Past this it's a transport error —
/// nothing cached, asked again next sweep.
pub const REQUEST_SECS: u64 = 300;

/// How long a connection may take to open.
pub const CONNECT_SECS: u64 = 10;

/// The big model's wake-up probe: any answer within this means it's
/// listening; silence means it's busy or away, and tiers 3–4 skip this
/// pass rather than queue the whole loop behind it.
pub const PROBE_SECS: u64 = 5;

/// The room a silent or timed-out big model gets before the next try:
/// this at first, doubling every time, never more than [`ROOM_MAX_SECS`].
/// One answer resets it. The household's box is a person's first, the
/// librarian's second.
pub const ROOM_MIN_SECS: u64 = 600;
pub const ROOM_MAX_SECS: u64 = 4 * 3600;

/// The big model went quiet: double the wait and say how long. Answers
/// the seconds granted.
pub fn give_room(db: &LockedAtomic<DB>, now: u64) -> u64 {
	let mut db = db.write().unwrap();
	let p = &mut db.patience;
	p.big_backoff_secs = (p.big_backoff_secs * 2).clamp(ROOM_MIN_SECS, ROOM_MAX_SECS);
	p.big_until = now + p.big_backoff_secs;
	p.big_backoff_secs
}

/// The big model answered: no room owed.
pub fn room_taken(db: &LockedAtomic<DB>) {
	let mut db = db.write().unwrap();
	db.patience.big_backoff_secs = 0;
	db.patience.big_until = 0;
}

/// Is the big model listening right now? Any HTTP answer counts — even a
/// 404 from a box that doesn't serve `/v1/models` — only silence (a
/// timeout, a refused connection) says no.
pub async fn awake(client: &reqwest::Client, upstream: &str) -> bool {
	client
		.get(format!("{}/v1/models", upstream.trim_end_matches('/')))
		.timeout(std::time::Duration::from_secs(PROBE_SECS))
		.send()
		.await
		.is_ok()
}

/// Everything the pass needs from outside, so tests can point it at fake
/// upstreams without an environment.
#[derive(Clone, Default)]
pub struct PassEnv {
	/// Where media listens — the byte lease's base.
	pub media: Option<String>,
	/// Tier 2's chat upstream (`LANLI_UPSTREAM_SMALL_URL`), OpenAI-shaped.
	pub chat: Option<String>,
	/// The household's big model box (`LANLI_UPSTREAM_URL`): tier 3's
	/// `/v1/embeddings` and tier 4's `/v1/chat/completions`. The landlord
	/// clause lives here — a cloud URL is the household's config choice;
	/// lanli treats it as a URL and meters it visibly.
	pub upstream: Option<String>,
	pub tier2_model: String,
	pub embed_model: String,
	pub tier4_model: String,
	/// `LANLI_TIER2_BUDGET` — tier-2 model calls per sweep.
	pub budget: u64,
	/// `LANLI_TIER4_BUDGET` — tier-4 model calls per sweep.
	pub tier4_budget: u64,
	/// `LANLI_LOOK_BUDGET` — photos shown to the small model per sweep.
	pub look_budget: u64,
	/// `LANLI_BLOB_MAX` — the lease's size cap, bytes.
	pub blob_max: u64,
	/// The savefile's path — the vector sidecars live beside it.
	pub db_path: String,
}

impl PassEnv {
	pub fn from_env() -> Self {
		let set = |name: &str| crate::var(name).filter(|v| !v.is_empty());
		Self {
			media: crate::media_url(),
			chat: set("UPSTREAM_SMALL_URL"),
			upstream: set("UPSTREAM_URL"),
			tier2_model: set("TIER2_MODEL").unwrap_or_else(|| "household-small".into()),
			embed_model: set("EMBED_MODEL").unwrap_or_else(|| "household-embed".into()),
			tier4_model: set("TIER4_MODEL").unwrap_or_else(|| "household-big".into()),
			budget: set("TIER2_BUDGET")
				.and_then(|v| v.parse().ok())
				.unwrap_or(DEFAULT_TIER2_BUDGET),
			tier4_budget: set("TIER4_BUDGET")
				.and_then(|v| v.parse().ok())
				.unwrap_or(DEFAULT_TIER4_BUDGET),
			look_budget: set("LOOK_BUDGET")
				.and_then(|v| v.parse().ok())
				.unwrap_or(DEFAULT_LOOK_BUDGET),
			blob_max: set("BLOB_MAX")
				.and_then(|v| v.parse().ok())
				.unwrap_or(DEFAULT_BLOB_MAX),
			db_path: crate::serve::conf().db_path.clone(),
		}
	}
}

/// What the nudge door collected since the last pass: judge these first.
#[derive(Default, Debug)]
pub struct Nudges {
	/// Tree paths — their dirs (and subtrees) go to tier 2's front.
	pub paths: Vec<String>,
	/// Content hashes — embedded first.
	pub b3s: Vec<String>,
}

impl Nudges {
	fn covers(&self, dir_path: &str) -> bool {
		self.paths.iter().any(|p| {
			dir_path == p
				|| dir_path.starts_with(&format!("{p}/"))
				|| p.starts_with(&format!("{dir_path}/"))
		})
	}
}

/// One whole pass: the look over unseen photos, tier 2 over the ambiguous
/// dirs, tier 3 over unvectored text, tier 4 over the residue, then the
/// cluster ladder and the proposal derivation. Answers (stats, facets
/// moved, proposals moved) — the caller pings each surface off its own
/// flag.
pub async fn pass_once(
	env: &PassEnv,
	token: &str,
	client: &reqwest::Client,
	db: &LockedAtomic<DB>,
	nudges: &Nudges,
) -> (PassStats, bool, bool) {
	let start = std::time::Instant::now();
	let mut stats = PassStats {
		tier2_budget: env.budget,
		tier4_budget: env.tier4_budget,
		look_budget: env.look_budget,
		..Default::default()
	};
	let mut moved = false;

	if let Some(chat) = &env.chat {
		if let Some(media) = &env.media {
			moved |= look_pass(env, media, chat, token, client, db, nudges, &mut stats).await;
		}
		moved |= tier2_pass(env, chat, client, db, nudges, &mut stats).await;
	}
	if let (Some(media), Some(upstream)) = (&env.media, &env.upstream) {
		// The big model answers one request at a time, and a person's own
		// question outranks the librarian's. Busy or away this pass means
		// tiers 3–4 wait for the next sweep — never the looks behind them.
		let now = get_secs();
		let patience = db.read().unwrap().patience;
		if now < patience.big_until {
			log::info!(
				"The big model asked for room; tiers 3–4 wait another {}s.",
				patience.big_until - now
			);
		} else if awake(client, upstream).await {
			if !patience.no_embeddings {
				tier3_pass(env, media, upstream, token, client, db, nudges, &mut stats).await;
			}
			tier4_pass(env, media, upstream, token, client, db, nudges, &mut stats).await;
		} else {
			let room = give_room(db, now);
			log::info!("The big model is busy; tiers 3–4 wait {room}s.");
		}
	}
	moved |= recluster(env, db, &mut stats);

	// The derivation — always, model or no model: tier-1 dates alone fill
	// the "dates" group, and content organized since drops its open rows
	let proposals_moved = {
		let derived = { crate::proposals::derive(&db.read().unwrap(), get_secs()) };
		let (emitted, changed) = db.write().unwrap().upsert_proposals(derived);
		stats.proposals = emitted;
		changed
	};
	// What still stands on an older prompt's answer, after this pass
	stats.standing = db.read().unwrap().standing_count();

	stats.ms = start.elapsed().as_millis() as u64;
	stats.when = get_secs();
	db.write().unwrap().last_pass = Some(stats);
	(stats, moved, proposals_moved)
}

// ── tier 2 ──────────────────────────────────────────────────────────────

/// Judge the ambiguous dirs: cache first, budget for the rest, labels out
/// as facets. An answer standing on an older prompt version is used as if
/// fresh and re-asked first — the person sees continuity, the budget goes
/// where it's cheapest to lose. A leave covers its subtree: nothing beneath
/// is asked, and nothing beneath is labeled. Never sits on the DB lock
/// across a call.
async fn tier2_pass(
	env: &PassEnv,
	chat: &str,
	client: &reqwest::Client,
	db: &LockedAtomic<DB>,
	nudges: &Nudges,
	stats: &mut PassStats,
) -> bool {
	// Nudged dirs first, then what stands on an old answer, then the
	// sweep's largest-first order
	let (mut dirs, mut left) = {
		let db = db.read().unwrap();
		let dirs: Vec<_> = db
			.ambiguous_dirs()
			.into_iter()
			.map(|(path, dir)| {
				let listing = tier2::canonical_listing(&path, &dir);
				let key = tier2::input_hash(&listing);
				let standing = match db.judgment(&key) {
					Some(_) => None,
					None => db
						.judgment_standing(&key, &tier2::standing_hashes(&listing))
						.map(|(j, _)| j.clone()),
				};
				(path, dir, listing, key, standing)
			})
			.collect();
		(dirs, db.left_places())
	};
	dirs
		.sort_by_key(|(path, _, _, _, standing)| (!nudges.covers(path), standing.is_none()));

	let mut judged: Vec<(String, DirInfo, Judgment)> = Vec::new();
	let mut upstream_down = false;
	for (path, dir, listing, key, standing) in dirs {
		if left.beneath(&path) {
			continue; // a leave landed above it this very pass
		}
		let now = get_secs();
		let cached = { db.read().unwrap().judgment(&key).cloned() };
		let judgment = match cached {
			// A fresh refusal: don't re-ask every sweep (the old answer, if
			// any, keeps standing); stale ones fall through and become
			// askable again
			Some(j)
				if j.refused().is_some()
					&& now.saturating_sub(j.when) < tier2::REFUSAL_TTL_SECS =>
			{
				standing
			},
			Some(j) if j.refused().is_none() => {
				stats.tier2_hits += 1;
				Some(j)
			},
			_ => {
				if upstream_down || stats.tier2_calls >= env.budget {
					// Budget spent (or the model unreachable): the rest
					// waits for the next sweep — cache hits above still
					// applied for free, old answers still standing
					standing
				} else {
					stats.tier2_calls += 1;
					let reply = ask_chat(
						client,
						chat,
						&tier2::request_body(&env.tier2_model, &listing),
					)
					.await;
					match reply {
						Err(err) => {
							warn!("Couldn't reach the household model ({err}); the rest waits.");
							upstream_down = true;
							standing
						},
						Ok(reply) => {
							let content = answer_text(&reply);
							let tokens = reply["usage"]["total_tokens"].as_u64().unwrap_or(0);
							let judged = content
								.ok_or("the reply had no content".to_string())
								.and_then(|c| tier2::parse_reply(&c));
							match judged {
								Ok(out) => {
									let j = tier2::judgment_of(&env.tier2_model, &out, tokens, now);
									db.write().unwrap().remember(key, j.clone());
									Some(j)
								},
								Err(reason) => {
									stats.tier2_refusals += 1;
									db.write()
										.unwrap()
										.remember(key, tier2::refusal(&env.tier2_model, &reason, now));
									standing
								},
							}
						},
					}
				}
			},
		};
		let Some(judgment) = judgment else { continue };
		if judgment.verdict() == Some(tier2::Verdict::Leave) {
			left.insert(&path);
		}
		judged.push((path, dir, judgment));
	}

	// Labels out — none for a dir inside a place left whole
	let mut labels: BTreeMap<String, BTreeSet<B3>> = BTreeMap::new();
	for (path, dir, judgment) in judged {
		if left.beneath(&path) {
			continue;
		}
		if let Some((label, confidence)) = judgment.label()
			&& confidence >= tier2::LABEL_CONFIDENCE
		{
			labels
				.entry(label.to_string())
				.or_default()
				.extend(dir.files.iter().cloned());
		}
	}
	db.write().unwrap().set_labels(labels)
}

/// One non-streaming chat call. `Err` is transport-shaped (unreachable,
/// non-2xx, non-JSON body) and is never cached; what the *model* said
/// wrong is the caller's refusal to cache.
/// What the model answered, whichever way it spoke: the first tool call's
/// arguments — the typed way both household boxes take, `tools` in and a
/// `tool_calls` entry out — else the message content, for a box that
/// ignored the tool and wrote JSON in prose. Either is the text the tier's
/// strict parse reads.
pub fn answer_text(reply: &Value) -> Option<String> {
	let message = &reply["choices"][0]["message"];
	let arguments = &message["tool_calls"][0]["function"]["arguments"];
	if let Some(text) = arguments.as_str() {
		return Some(text.to_string());
	}
	if arguments.is_object() {
		return Some(arguments.to_string());
	}
	message["content"].as_str().map(str::to_string)
}

pub(crate) async fn ask_chat(
	client: &reqwest::Client,
	base: &str,
	body: &Value,
) -> Result<Value, String> {
	let url = format!("{}/v1/chat/completions", base.trim_end_matches('/'));
	let res = client
		.post(&url)
		.json(body)
		.send()
		.await
		.map_err(|err| err.to_string())?;
	if !res.status().is_success() {
		return Err(format!("{url}: {}", res.status()));
	}
	res.json().await.map_err(|err| err.to_string())
}

// ── the look ────────────────────────────────────────────────────────────

/// Show unseen photos to the small model: media's JPEG thumb in, a caption
/// and tags out, cached by content hash forever. Curated before kept,
/// newest first, the nudge ahead of everything; a thumb the door won't
/// give (415) or won't fit ([`look::THUMB_BYTES_MAX`]) is a named, final
/// refusal; a thumb not there yet (404), the wrong type, or a reply that
/// isn't the shape cools off and is asked again. Never sits on the DB lock
/// across a call.
#[allow(clippy::too_many_arguments)]
async fn look_pass(
	env: &PassEnv,
	media: &str,
	chat: &str,
	token: &str,
	client: &reqwest::Client,
	db: &LockedAtomic<DB>,
	nudges: &Nudges,
	stats: &mut PassStats,
) -> bool {
	let mut queue = { db.read().unwrap().look_candidates() };
	queue.sort_by_key(|b3| !nudges.b3s.contains(b3));
	let mut landed = false;

	for b3 in queue {
		let key = look::input_hash(&b3);
		let now = get_secs();
		match { db.read().unwrap().judgment(&key).cloned() } {
			Some(j) if j.refused().is_some_and(look::final_refusal) => continue,
			Some(j)
				if j.refused().is_some()
					&& now.saturating_sub(j.when) < tier2::REFUSAL_TTL_SECS =>
			{
				continue;
			},
			Some(j) if j.refused().is_none() => {
				// (Candidates are the unseen; a hit here means a look landed
				// between the snapshot and now.)
				stats.look_hits += 1;
				continue;
			},
			_ => {},
		}
		if stats.look_calls >= env.look_budget {
			continue; // budget spent: the rest waits for the next sweep
		}
		let refuse = |reason: &str, stats: &mut PassStats| {
			stats.look_refusals += 1;
			db.write()
				.unwrap()
				.remember(key.clone(), tier2::refusal(&env.tier2_model, reason, now));
		};

		let res = client
			.get(format!("{media}/librarian/thumb/{b3}"))
			.query(&[("max", look::THUMB_MAX.to_string())])
			.header(reqwest::header::AUTHORIZATION, format!("Bearer {token}"))
			.header("x-real-ip", "127.0.0.1")
			.send()
			.await;
		let res = match res {
			Err(err) => {
				warn!("Couldn't reach media's thumbs ({err}); the rest waits.");
				return landed;
			},
			Ok(res) => res,
		};
		match res.status() {
			reqwest::StatusCode::UNSUPPORTED_MEDIA_TYPE => {
				refuse(look::NO_PICTURE, stats);
				continue;
			},
			reqwest::StatusCode::NOT_FOUND => {
				refuse(look::NO_THUMB, stats);
				continue;
			},
			s if !s.is_success() => continue, // transient: next sweep
			_ => {},
		}
		let mime = res
			.headers()
			.get(reqwest::header::CONTENT_TYPE)
			.and_then(|v| v.to_str().ok())
			.unwrap_or("image/jpeg")
			.to_string();
		if !look::readable(&mime) {
			// JPEG or PNG, the formats the model reads honestly — anything
			// else is refused rather than hallucinated over
			refuse(look::NOT_A_PICTURE, stats);
			continue;
		}
		let Ok(bytes) = res.bytes().await else {
			continue;
		};
		if bytes.len() > look::THUMB_BYTES_MAX {
			refuse(look::TOO_BIG, stats);
			continue;
		}
		stats.blob_bytes += bytes.len() as u64;

		stats.look_calls += 1;
		let reply = ask_chat(
			client,
			chat,
			&look::request_body(&env.tier2_model, &mime, &bytes),
		)
		.await;
		let reply = match reply {
			Err(err) => {
				warn!("Couldn't reach the household model ({err}); the rest waits.");
				return landed;
			},
			Ok(reply) => reply,
		};
		let content = answer_text(&reply);
		let tokens = reply["usage"]["total_tokens"].as_u64().unwrap_or(0);
		let judged = content
			.ok_or("the reply had no content".to_string())
			.and_then(|c| look::parse_reply(&c));
		match judged {
			Ok(out) => {
				db.write()
					.unwrap()
					.remember(key, look::judgment_of(&env.tier2_model, &out, tokens, now));
				landed = true;
			},
			Err(reason) => refuse(&reason, stats),
		}
	}
	// Captions show now, not next sweep
	landed && db.write().unwrap().adopt_looks()
}

// ── tier 3 ──────────────────────────────────────────────────────────────

/// Embed unvectored text through the byte lease. Over-cap contents are
/// skipped with a named, cached reason; transport failures just wait for
/// the next sweep.
#[allow(clippy::too_many_arguments)]
async fn tier3_pass(
	env: &PassEnv,
	media: &str,
	embed: &str,
	token: &str,
	client: &reqwest::Client,
	db: &LockedAtomic<DB>,
	nudges: &Nudges,
	stats: &mut PassStats,
) {
	let vf = VectorFile::beside(&env.db_path, &env.embed_model);
	let mut queue = { db.read().unwrap().text_candidates(&env.embed_model) };
	queue.sort_by_key(|b3| !nudges.b3s.contains(b3));
	queue.truncate(EMBED_BATCH);

	for b3 in queue {
		let key = vectors::skip_hash(&b3, env.blob_max);
		if db.read().unwrap().judgment(&key).is_some() {
			continue; // content can't change under its hash: skips are final
		}
		let res = client
			.get(format!("{media}/librarian/blob/{b3}"))
			.query(&[("max", env.blob_max.to_string())])
			.header(reqwest::header::AUTHORIZATION, format!("Bearer {token}"))
			.header("x-real-ip", "127.0.0.1")
			.send()
			.await;
		let res = match res {
			Err(err) => {
				warn!("Couldn't reach media's byte lease ({err}); the rest waits.");
				return;
			},
			Ok(res) => res,
		};
		if res.status() == reqwest::StatusCode::PAYLOAD_TOO_LARGE {
			// The lease said too big: a named skip, cached — the judgment
			// the anchor's rule asks for, not a silent hole
			stats.embed_skipped += 1;
			db.write().unwrap().remember(key, Judgment {
				model: env.embed_model.clone(),
				output: json!({ "refused": "content too big for the byte lease" }),
				tokens: 0,
				when: get_secs(),
			});
			continue;
		}
		if !res.status().is_success() {
			continue; // transient (a record mid-GC, a race): next sweep
		}
		let Ok(bytes) = res.bytes().await else {
			continue;
		};
		stats.blob_bytes += bytes.len() as u64;
		let text = String::from_utf8_lossy(&bytes).into_owned();
		let vector = match embed_one(client, embed, &env.embed_model, &text).await {
			Err(EmbedErr::NoDoor(url)) => {
				// Not a fault to retry every sweep: this box doesn't embed
				warn!("{url} answered 404 — no embeddings there; tier 3 is off until a restart.");
				db.write().unwrap().patience.no_embeddings = true;
				return;
			},
			Err(EmbedErr::Other(err)) => {
				let room = give_room(db, get_secs());
				warn!("The embeddings upstream said no ({err}); tiers 3–4 wait {room}s.");
				return;
			},
			Ok(v) if v.is_empty() => continue,
			Ok(v) => v,
		};
		let offset = match vf.append(&vector) {
			Err(err) => {
				warn!("Couldn't grow the vector sidecar ({err}).");
				return;
			},
			Ok(offset) => offset,
		};
		let added =
			db.write()
				.unwrap()
				.add_vector(&env.embed_model, vector.len() as u32, b3, offset);
		if let Err(err) = added {
			warn!("{err} — embedding stops until the mismatch is looked at.");
			return;
		}
		stats.embedded += 1;
	}
}

/// One `/v1/embeddings` call, one input.
/// Why one embedding didn't come: the door isn't there at all (a 404 —
/// this box doesn't embed), or anything else (a timeout, a 5xx, a reply
/// with no vector in it).
enum EmbedErr {
	NoDoor(String),
	Other(String),
}

async fn embed_one(
	client: &reqwest::Client,
	base: &str,
	model: &str,
	text: &str,
) -> Result<Vec<f32>, EmbedErr> {
	let url = format!("{}/v1/embeddings", base.trim_end_matches('/'));
	let res = client
		.post(&url)
		.json(&json!({ "model": model, "input": text }))
		.send()
		.await
		.map_err(|err| EmbedErr::Other(err.to_string()))?;
	if res.status() == reqwest::StatusCode::NOT_FOUND {
		return Err(EmbedErr::NoDoor(url));
	}
	if !res.status().is_success() {
		return Err(EmbedErr::Other(format!("{url}: {}", res.status())));
	}
	let v: Value = res
		.json()
		.await
		.map_err(|err| EmbedErr::Other(err.to_string()))?;
	v["data"][0]["embedding"]
		.as_array()
		.map(|a| {
			a.iter()
				.filter_map(|x| x.as_f64().map(|x| x as f32))
				.collect()
		})
		.ok_or_else(|| EmbedErr::Other("the reply held no embedding".into()))
}

// ── tier 4 ────────────────────────────────────────────────────────────────────

/// The budgeted residue: per-file judgment WITH content, for what tiers
/// 0–3 left unplaced — never a file inside a place tier 2 left whole. Only
/// what a person keeps is asked about ([`tier4::memory_shaped`]), and of
/// that only text can ride the prompt — the rest is honestly
/// [`tier4::NOT_KEPT`] or [`tier4::UNJUDGEABLE`], named on a cached
/// judgment, never a silent hole. An answer standing on an older prompt is
/// re-asked first. Same lease, same budget shape, same cache honesty as the
/// tiers before it.
#[allow(clippy::too_many_arguments)]
async fn tier4_pass(
	env: &PassEnv,
	media: &str,
	upstream: &str,
	token: &str,
	client: &reqwest::Client,
	db: &LockedAtomic<DB>,
	nudges: &Nudges,
	stats: &mut PassStats,
) {
	// The residue: unconfident facts whose dir tier 2 didn't place surely
	// or leave whole. Deterministic hash order; the nudge jumps the queue,
	// then what stands on an old answer.
	let mut queue: Vec<(String, String, String, Option<String>, bool)> = {
		let db = db.read().unwrap();
		let left = db.left_files(&db.left_places());
		let mut covered: std::collections::HashSet<B3> = std::collections::HashSet::new();
		// Where each hash sits outside tree/ — smallest path wins
		let mut spot: BTreeMap<&B3, &str> = BTreeMap::new();
		for (path, dir) in db.dirs() {
			if crate::db::is_tree(path) {
				continue;
			}
			for b3 in &dir.files {
				spot.entry(b3).or_insert(path.as_str());
			}
			if db
				.tier2_judgment(path, dir)
				.and_then(|(j, _)| j.label())
				.is_some_and(|(_, c)| c >= tier2::LABEL_CONFIDENCE)
			{
				covered.extend(dir.files.iter().cloned());
			}
		}
		db.facts_iter()
			.filter(|(b3, f)| {
				!crate::db::confident(f) && !covered.contains(*b3) && !left.contains(*b3)
			})
			.map(|(b3, f)| {
				let standing = db.tier4_judgment(b3).is_some_and(|(_, s)| s);
				let from = spot.get(b3).map(|dir| format!("{dir}/{}", f.name));
				(b3.clone(), f.kind.clone(), f.name.clone(), from, standing)
			})
			.collect()
	};
	queue.sort_by_key(|(b3, _, _, _, standing)| (!nudges.b3s.contains(b3), !standing));

	for (b3, kind, name, from, _) in queue {
		let key = tier4::input_hash(&b3);
		let now = get_secs();
		match { db.read().unwrap().judgment(&key).cloned() } {
			// A final refusal never re-asks — the content can't change under
			// its hash; a malformed-reply refusal cools off like tier 2's
			Some(j) if j.refused().is_some_and(tier4::final_refusal) => continue,
			Some(j)
				if j.refused().is_some()
					&& now.saturating_sub(j.when) < tier2::REFUSAL_TTL_SECS =>
			{
				continue;
			},
			Some(j) if j.refused().is_none() => {
				stats.tier4_hits += 1;
				continue; // the proposal derivation reads it from the cache
			},
			_ => {},
		}
		if !tier4::memory_shaped(&kind) {
			// Nobody files code or archives: the model is never asked to
			// find them a shelf — honest, cached, final
			stats.tier4_refusals += 1;
			db.write()
				.unwrap()
				.remember(key, tier2::refusal(&env.tier4_model, tier4::NOT_KEPT, now));
			continue;
		}
		let Some(from) = from else {
			// No host, no folder, no neighbours: bytes alone are nowhere to
			// reason from, and asked anyway a model invents a home
			stats.tier4_refusals += 1;
			db.write()
				.unwrap()
				.remember(key, tier2::refusal(&env.tier4_model, tier4::NOWHERE, now));
			continue;
		};
		if !tier4::text_representable(&kind) {
			// Honest, cached, final: no pretending a JPEG reads as prose
			stats.tier4_refusals += 1;
			db.write().unwrap().remember(
				key,
				tier2::refusal(&env.tier4_model, tier4::UNJUDGEABLE, now),
			);
			continue;
		}
		if stats.tier4_calls >= env.tier4_budget {
			continue; // budget spent: the rest waits for the next sweep
		}
		let res = client
			.get(format!("{media}/librarian/blob/{b3}"))
			.query(&[("max", env.blob_max.to_string())])
			.header(reqwest::header::AUTHORIZATION, format!("Bearer {token}"))
			.header("x-real-ip", "127.0.0.1")
			.send()
			.await;
		let res = match res {
			Err(err) => {
				warn!("Couldn't reach media's byte lease ({err}); the rest waits.");
				return;
			},
			Ok(res) => res,
		};
		if res.status() == reqwest::StatusCode::PAYLOAD_TOO_LARGE {
			stats.tier4_refusals += 1;
			db.write()
				.unwrap()
				.remember(key, tier2::refusal(&env.tier4_model, tier4::TOO_BIG, now));
			continue;
		}
		if !res.status().is_success() {
			continue; // transient (a record mid-GC, a race): next sweep
		}
		let Ok(bytes) = res.bytes().await else {
			continue;
		};
		stats.blob_bytes += bytes.len() as u64;
		let text = String::from_utf8_lossy(&bytes).into_owned();
		let prompt = tier4::prompt(&name, &from, &text);

		stats.tier4_calls += 1;
		let url = format!("{}/v1/chat/completions", upstream.trim_end_matches('/'));
		let reply = client
			.post(&url)
			.json(&tier4::request_body(&env.tier4_model, &prompt))
			.send()
			.await;
		let reply = match reply {
			Err(err) => {
				// A timeout is the usual shape: the call sat behind a person's
				// own question. Room, doubling — never the same queue again
				// next sweep
				let room = give_room(db, get_secs());
				warn!(
					"Couldn't reach the household's big model ({err}); tiers 3–4 wait {room}s."
				);
				return;
			},
			Ok(res) if !res.status().is_success() => {
				let room = give_room(db, get_secs());
				warn!("{url}: {} — tiers 3–4 wait {room}s.", res.status());
				return;
			},
			Ok(res) => match res.json::<Value>().await {
				Ok(v) => v,
				Err(err) => {
					warn!("The big model's reply wasn't JSON at all ({err}); the rest waits.");
					return;
				},
			},
		};
		room_taken(db);
		let content = answer_text(&reply);
		let tokens = reply["usage"]["total_tokens"].as_u64().unwrap_or(0);
		let judged = content
			.ok_or("the reply had no content".to_string())
			.and_then(|c| tier2::parse_reply(&c));
		match judged {
			Ok(out) => {
				db.write()
					.unwrap()
					.remember(key, tier2::judgment_of(&env.tier4_model, &out, tokens, now));
			},
			Err(reason) => {
				stats.tier4_refusals += 1;
				db.write()
					.unwrap()
					.remember(key, tier2::refusal(&env.tier4_model, &reason, now));
			},
		}
	}
}

// ── clusters ──────────────────────────────────────────────────────────────────

/// The near-dup ladder over the current facts: stems always, cosine
/// wherever the sidecar answers. Runs on every pass — a box with no model
/// still gets the free rung.
fn recluster(env: &PassEnv, db: &LockedAtomic<DB>, stats: &mut PassStats) -> bool {
	let vf = VectorFile::beside(&env.db_path, &env.embed_model);
	let map = vf.map();

	// Snapshot the projection, then cluster without the lock
	let (rows, index) = {
		let db = db.read().unwrap();
		let rows: Vec<(B3, String, String, u64)> = db
			.facts_iter()
			.map(|(b3, f)| (b3.clone(), f.kind.clone(), f.name.clone(), f.size))
			.collect();
		(rows, db.vec_index(&env.embed_model).cloned())
	};
	let members: Vec<Member> = rows
		.iter()
		.map(|(b3, kind, name, size)| Member {
			b3,
			kind,
			name,
			size: *size,
		})
		.collect();
	let lookup = |b3: &str| -> Option<Vec<f32>> {
		let (map, index) = (map.as_ref()?, index.as_ref()?);
		VectorFile::read(map, *index.offsets.get(b3)?, index.dim)
	};
	let groups = clusters::cluster(&members, lookup, COSINE_THRESHOLD);
	stats.clusters = groups.len() as u64;
	db.write().unwrap().set_clusters(groups)
}

#[cfg(test)]
mod tests {
	/// The typed answer wins; prose is the fallback; nothing is nothing.
	#[test]
	fn answer_text_reads_a_tool_call_before_prose() {
		let typed = json!({ "choices": [ { "message": {
			"content": null,
			"tool_calls": [ { "function": { "name": "record_look",
				"arguments": "{\"caption\": \"a goose\"}" } } ],
		} } ] });
		assert_eq!(
			answer_text(&typed).as_deref(),
			Some("{\"caption\": \"a goose\"}")
		);
		let object = json!({ "choices": [ { "message": {
			"tool_calls": [ { "function": { "arguments": { "caption": "a goose" } } } ],
		} } ] });
		assert_eq!(
			answer_text(&object).as_deref(),
			Some("{\"caption\":\"a goose\"}")
		);
		let prose = json!({ "choices": [ { "message": { "content": "{}" } } ] });
		assert_eq!(answer_text(&prose).as_deref(), Some("{}"));
		assert_eq!(answer_text(&json!({})), None);
	}

	/// A silent big model gets room, doubling to a cap; one answer clears
	/// it — and while it's owed, tiers 3–4 don't even knock.
	#[test]
	fn room_doubles_and_one_answer_clears_it() {
		let db = std::sync::Arc::new(std::sync::RwLock::new(crate::db::DB::default()));
		assert_eq!(give_room(&db, 1000), ROOM_MIN_SECS);
		assert_eq!(db.read().unwrap().patience.big_until, 1000 + ROOM_MIN_SECS);
		assert_eq!(give_room(&db, 2000), ROOM_MIN_SECS * 2);
		for _ in 0..20 {
			give_room(&db, 3000);
		}
		assert_eq!(db.read().unwrap().patience.big_backoff_secs, ROOM_MAX_SECS);
		room_taken(&db);
		assert_eq!(db.read().unwrap().patience, crate::db::Patience::default());
	}

	use std::sync::{
		Arc, RwLock,
		atomic::{AtomicUsize, Ordering},
	};

	use axum::{
		Router,
		extract::{Path, State},
		http::StatusCode,
		response::IntoResponse,
		routing::{get, post},
	};
	use serde_json::json;

	use super::*;
	use crate::db::{DirEntry, DirInfo, Facts};

	/// What the fake upstreams count and say — the wire, observable.
	#[derive(Default)]
	struct Upstream {
		chat_calls: AtomicUsize,
		lease_calls: AtomicUsize,
		/// The chat's canned reply body (the model's `content`).
		chat_reply: RwLock<String>,
		/// b3 → bytes; a missing hash answers 413 (the lease's "too big").
		blobs: RwLock<std::collections::HashMap<String, Vec<u8>>>,
		/// b3 → JPEG bytes; a missing hash answers 415 (not a picture).
		thumbs: RwLock<std::collections::HashMap<String, Vec<u8>>>,
		/// Chat calls that carried a picture — the look's, split from tier
		/// 2's — and the model's canned look reply.
		look_calls: AtomicUsize,
		look_reply: RwLock<String>,
	}

	async fn chat(
		State(up): State<Arc<Upstream>>,
		body: axum::Json<Value>,
	) -> impl IntoResponse {
		let content = if body["messages"][1]["content"].is_array() {
			up.look_calls.fetch_add(1, Ordering::SeqCst);
			up.look_reply.read().unwrap().clone()
		} else {
			up.chat_calls.fetch_add(1, Ordering::SeqCst);
			up.chat_reply.read().unwrap().clone()
		};
		axum::Json(json!({
			"choices": [ { "message": { "content": content } } ],
			"usage": { "total_tokens": 42 },
		}))
	}

	/// Fixture embeddings: a vector keyed off the text, so tests choose
	/// geometry by choosing content.
	async fn embeddings(body: axum::Json<Value>) -> impl IntoResponse {
		let text = body["input"].as_str().unwrap_or_default();
		let vector = if text.contains("resume") {
			vec![1.0, 0.02, 0.0]
		} else if text.contains("cv") {
			vec![0.99, 0.05, 0.01]
		} else {
			vec![0.0, 1.0, 0.0]
		};
		axum::Json(json!({ "data": [ { "embedding": vector, "index": 0 } ] }))
	}

	async fn lease(
		State(up): State<Arc<Upstream>>,
		Path(b3): Path<String>,
	) -> impl IntoResponse {
		up.lease_calls.fetch_add(1, Ordering::SeqCst);
		match up.blobs.read().unwrap().get(&b3) {
			Some(bytes) => (StatusCode::OK, bytes.clone()),
			None => (StatusCode::PAYLOAD_TOO_LARGE, Vec::new()),
		}
	}

	async fn thumb(
		State(up): State<Arc<Upstream>>,
		Path(b3): Path<String>,
	) -> impl IntoResponse {
		match up.thumbs.read().unwrap().get(&b3) {
			Some(bytes) => (
				StatusCode::OK,
				[(axum::http::header::CONTENT_TYPE, "image/jpeg")],
				bytes.clone(),
			),
			None => (
				StatusCode::UNSUPPORTED_MEDIA_TYPE,
				[(axum::http::header::CONTENT_TYPE, "text/plain")],
				Vec::new(),
			),
		}
	}

	/// One fake box serving all four doors on an ephemeral port.
	///
	/// Same OpenAI-shaped stub as `talebox/tests/it/lanli.rs`'s
	/// `stub_upstream` (docs/dedup_2026-08-30.md 3.8): sharing one copy needs
	/// a `test-util` feature on lanli; until the stub grows, keep the two
	/// aligned by hand.
	async fn fake_box(up: Arc<Upstream>) -> String {
		let app = Router::new()
			.route("/v1/chat/completions", post(chat))
			.route("/v1/embeddings", post(embeddings))
			.route("/librarian/blob/{b3}", get(lease))
			.route("/librarian/thumb/{b3}", get(thumb))
			.with_state(up);
		let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
		let addr = listener.local_addr().unwrap();
		tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
		format!("http://{addr}")
	}

	fn env_at(base: &str, dir: &std::path::Path) -> PassEnv {
		PassEnv {
			media: Some(base.to_string()),
			chat: Some(base.to_string()),
			upstream: Some(base.to_string()),
			tier2_model: "fake-small".into(),
			embed_model: "fake-embed".into(),
			tier4_model: "fake-big".into(),
			budget: DEFAULT_TIER2_BUDGET,
			// Off unless a test is about it — the conservative default writ
			// smaller: the expensive tier only spends when pointed at
			tier4_budget: 0,
			look_budget: DEFAULT_LOOK_BUDGET,
			blob_max: DEFAULT_BLOB_MAX,
			db_path: dir.join("db.json").to_string_lossy().into_owned(),
		}
	}

	const LOOKED: &str = r#"{"caption": "A paddle boat floats on a lake in front of a bridge in a park.", "tags": ["lake","bridge","paddle boat","park","trees","people","water","nature"], "people": 30, "text": null, "when": "1990s", "kind": "photo"}"#;

	fn scratch(name: &str) -> std::path::PathBuf {
		let dir =
			std::env::temp_dir().join(format!("lanli_pass_{name}_{}", std::process::id()));
		std::fs::remove_dir_all(&dir).ok();
		std::fs::create_dir_all(&dir).unwrap();
		dir
	}

	fn fact(kind: &str, name: &str, size: u64) -> Facts {
		Facts {
			kind: kind.into(),
			name: name.into(),
			size,
			owners: ["anna".to_string()].into(),
			..Default::default()
		}
	}

	/// An ambiguous dir: n unconfident (mtime-dated, unlabeled) text files.
	fn seeded_dir(prefix: &str, n: usize) -> (BTreeMap<B3, Facts>, DirInfo) {
		let mut facts = BTreeMap::new();
		let mut info = DirInfo {
			subdirs: 0,
			total_files: n as u64,
			..Default::default()
		};
		for i in 0..n {
			let b3 = format!("{prefix}{i:x}").repeat(64)[..64].to_string();
			let name = format!("{prefix}_{i}.txt");
			facts.insert(b3.clone(), fact("text", &name, 100 + i as u64));
			info.files.insert(b3);
			info.entries.push(DirEntry {
				name,
				size: 100 + i as u64,
				mtime_secs: 0,
				dir: false,
			});
		}
		(facts, info)
	}

	fn db_with(dirs: Vec<(&str, usize)>) -> LockedAtomic<DB> {
		let mut db = DB::default();
		let mut all_facts = BTreeMap::new();
		let mut all_dirs = BTreeMap::new();
		for (path, n) in dirs {
			let prefix = path.rsplit('/').next().unwrap();
			let (facts, info) = seeded_dir(prefix, n);
			all_facts.extend(facts);
			all_dirs.insert(path.to_string(), info);
		}
		db.replace_facts(all_facts);
		db.set_dirs(all_dirs);
		Arc::new(RwLock::new(db))
	}

	/// One walked dir holding these contents — a spot for each, so tier 4
	/// has somewhere to reason from. Keep it under `MIN_DIR_FILES` and
	/// tier 2 never asks about it.
	fn placed(path: &str, files: &[(&str, &str)]) -> (String, DirInfo) {
		let mut info = DirInfo {
			subdirs: 0,
			total_files: files.len() as u64,
			..Default::default()
		};
		for (b3, name) in files {
			info.files.insert(b3.to_string());
			info.entries.push(DirEntry {
				name: name.to_string(),
				size: 100,
				mtime_secs: 0,
				dir: false,
			});
		}
		(path.to_string(), info)
	}

	/// The tier-2 key of one walked dir, current version.
	fn key_of(db: &DB, path: &str) -> String {
		let dir = db.dirs().get(path).unwrap();
		tier2::input_hash(&tier2::canonical_listing(path, dir))
	}

	const GOOD: &str =
		r#"{"label": "home/taxes", "confidence": 0.9, "reason": "Scans of tax letters."}"#;

	const LEAVE: &str =
		r#"{"verdict": "leave", "confidence": 0.85, "reason": "A Go project checkout."}"#;

	#[tokio::test]
	async fn the_budget_stops_the_calls_and_the_next_sweep_resumes() {
		let up = Arc::new(Upstream {
			chat_reply: RwLock::new(GOOD.into()),
			..Default::default()
		});
		let base = fake_box(up.clone()).await;
		let dir = scratch("budget");
		let mut env = env_at(&base, &dir);
		env.upstream = None; // tier 2 alone
		env.budget = 2;
		let db = db_with(vec![
			("hosts/a/one", 3),
			("hosts/a/two", 4),
			("hosts/a/three", 5),
		]);
		let client = reqwest::Client::new();

		let (p, moved, _) = pass_once(&env, "t", &client, &db, &Nudges::default()).await;
		assert_eq!(p.tier2_calls, 2, "the budget is the wall");
		assert_eq!(p.tier2_budget, 2, "…and status shows it");
		assert_eq!(up.chat_calls.load(Ordering::SeqCst), 2);
		assert!(moved, "two judged dirs render as label facets");
		assert_eq!(db.read().unwrap().judgments_len(), 2);

		// The next sweep's pass: the third dir gets its call, the first
		// two answer from cache — zero tokens
		let (p, ..) = pass_once(&env, "t", &client, &db, &Nudges::default()).await;
		assert_eq!((p.tier2_calls, p.tier2_hits), (1, 2), "resumed, cached");
		assert_eq!(up.chat_calls.load(Ordering::SeqCst), 3);
		assert_eq!(db.read().unwrap().judgments_len(), 3);

		// A third pass re-derives nothing at all
		let (p, moved, proposals_moved) =
			pass_once(&env, "t", &client, &db, &Nudges::default()).await;
		assert_eq!((p.tier2_calls, p.tier2_hits), (0, 3));
		assert!(!moved, "same judgments, same facets");
		assert!(!proposals_moved, "…and the same proposals");

		// …and the labels render, scoped to the owner
		let facets = db
			.read()
			.unwrap()
			.facet("anna", "label/home/taxes")
			.unwrap();
		assert_eq!(facets["files"].as_array().unwrap().len(), 12);
		let nobody = db.read().unwrap().facet("bob", "label/home/taxes").unwrap();
		assert_eq!(nobody["files"].as_array().unwrap().len(), 0);
		std::fs::remove_dir_all(&dir).ok();
	}

	#[tokio::test]
	async fn a_malformed_reply_is_a_named_refusal_cached_briefly() {
		let up = Arc::new(Upstream {
			chat_reply: RwLock::new("This looks like tax documents to me!".into()),
			..Default::default()
		});
		let base = fake_box(up.clone()).await;
		let dir = scratch("refusal");
		let mut env = env_at(&base, &dir);
		env.upstream = None;
		let db = db_with(vec![("hosts/a/mess", 3)]);
		let client = reqwest::Client::new();

		let (p, ..) = pass_once(&env, "t", &client, &db, &Nudges::default()).await;
		assert_eq!((p.tier2_calls, p.tier2_refusals), (1, 1));
		{
			let db = db.read().unwrap();
			assert_eq!(db.judgments_len(), 1, "the refusal is a cache row");
			let listing = {
				let (path, info) = &db.ambiguous_dirs()[0];
				tier2::canonical_listing(path, info)
			};
			let j = db.judgment(&tier2::input_hash(&listing)).unwrap();
			assert_eq!(j.refused(), Some("the reply wasn't JSON"), "named");
			assert_eq!(j.label(), None, "never a made-up label");
		}

		// The next sweep doesn't re-ask — the refusal is fresh
		let (p, ..) = pass_once(&env, "t", &client, &db, &Nudges::default()).await;
		assert_eq!((p.tier2_calls, p.tier2_refusals), (0, 0));
		assert_eq!(
			up.chat_calls.load(Ordering::SeqCst),
			1,
			"asked exactly once"
		);

		// …but a *stale* refusal is askable again (and the model has
		// meanwhile learned manners)
		{
			let mut db = db.write().unwrap();
			let listing = {
				let (path, info) = &db.ambiguous_dirs()[0];
				tier2::canonical_listing(path, info)
			};
			let key = tier2::input_hash(&listing);
			let mut stale = db.judgment(&key).unwrap().clone();
			stale.when = 1; // 1970 called
			db.remember(key, stale);
			*up.chat_reply.write().unwrap() = GOOD.into();
		}
		let (p, ..) = pass_once(&env, "t", &client, &db, &Nudges::default()).await;
		assert_eq!(p.tier2_calls, 1, "stale refusals become questions again");
		assert!(db.read().unwrap().facet("anna", "label/home/taxes").is_ok());
		std::fs::remove_dir_all(&dir).ok();
	}

	/// A prompt bump re-asks everything — but the answer cached under the
	/// previous version keeps standing meanwhile: same facet, same
	/// proposal, and its dir goes to the front of the budget so the fresh
	/// answer replaces it first. A version nobody remembers stands for
	/// nothing.
	#[tokio::test]
	async fn an_old_answer_stands_until_the_new_prompt_replaces_it() {
		let up = Arc::new(Upstream {
			chat_reply: RwLock::new(GOOD.into()),
			..Default::default()
		});
		let base = fake_box(up.clone()).await;
		let dir = scratch("standing");
		let mut env = env_at(&base, &dir);
		env.upstream = None;
		// "old" was judged under v2; "new" is bigger and never judged
		let db = db_with(vec![("hosts/a/old", 4), ("hosts/a/new", 6)]);
		let client = reqwest::Client::new();
		{
			let mut db_w = db.write().unwrap();
			let listing = {
				let info = db_w.dirs().get("hosts/a/old").unwrap();
				tier2::canonical_listing("hosts/a/old", info)
			};
			// The row's shape before verdicts existed: a label, nothing else
			db_w.remember(
				tier2::input_hash_versioned("lanli-tier2-v2", &listing),
				Judgment {
					model: "old".into(),
					output: json!({ "label": "home/taxes", "confidence": 0.9,
						"reason": "Scans of tax letters." }),
					tokens: 1,
					when: 1,
				},
			);
			// …and one under a version nobody keeps: stands for nothing
			db_w.remember(
				tier2::input_hash_versioned("lanli-tier2-v0", &listing),
				tier2::refusal("older", "whatever", u64::MAX),
			);
		}

		// No budget at all: the old answer still renders and proposes
		env.budget = 0;
		let (p, ..) = pass_once(&env, "t", &client, &db, &Nudges::default()).await;
		assert_eq!((p.tier2_calls, p.tier2_hits), (0, 0));
		assert_eq!(p.standing, 1, "one answer borrowed from v2: {p:?}");
		{
			let db = db.read().unwrap();
			let facet = db.facet("anna", "label/home/taxes").unwrap();
			assert_eq!(facet["files"].as_array().unwrap().len(), 4, "{facet}");
			let groups = db.proposal_groups("anna");
			let g = &groups.as_array().unwrap()[0];
			assert_eq!(g["batch"], "label/home/taxes", "{groups}");
			assert_eq!(g["count"], 4);
			assert_eq!(g["rows"].as_array().unwrap().len(), 4);
			assert_eq!(g["more"], false);
			// The rows carry what a person decides on
			let row = &g["rows"][0];
			assert_eq!(row["kind"], "text");
			assert!(row["name"].as_str().unwrap().starts_with("old_"), "{row}");
			assert!(row["size"].as_u64().unwrap() >= 100);
			// …and the why door says the evidence stands on an older prompt
			let why = db
				.proposal_why("anna", row["id"].as_str().unwrap())
				.unwrap();
			assert_eq!(why["verdict"], "file");
			assert_eq!(why["reason"], "Scans of tax letters.");
			assert_eq!(why["standing"], true, "{why}");
			assert_eq!(why["listing"].as_array().unwrap().len(), 4);
			assert_eq!(why["confidence"], 0.9);
		}

		// One call's worth of budget: it goes to "old" — cheapest to lose,
		// and the person sees continuity — not to the bigger "new"
		env.budget = 1;
		let (p, _, proposals_moved) =
			pass_once(&env, "t", &client, &db, &Nudges::default()).await;
		assert_eq!(p.tier2_calls, 1);
		assert_eq!(p.standing, 0, "the fresh answer replaced the borrowed one");
		{
			let db = db.read().unwrap();
			assert!(db.judgment(&key_of(&db, "hosts/a/old")).is_some());
			assert!(db.judgment(&key_of(&db, "hosts/a/new")).is_none());
		}
		assert!(
			!proposals_moved,
			"the same proposal, the same id — nothing flickered"
		);
		std::fs::remove_dir_all(&dir).ok();
	}

	/// The librarian may say "leave it" — and a leave is the place whole:
	/// nothing beneath is asked about by any tier, nothing beneath is
	/// proposed, and `/left` shows the unit with its count. Tier 4 asks
	/// about what a person keeps and only where it sits somewhere: code is
	/// never sent, nor is a gallery upload with no place at all.
	#[tokio::test]
	async fn a_leave_covers_the_place_whole_and_junk_is_never_asked_about() {
		let up = Arc::new(Upstream {
			chat_reply: RwLock::new(LEAVE.into()),
			..Default::default()
		});
		let base = fake_box(up.clone()).await;
		let dir = scratch("leave");
		let mut env = env_at(&base, &dir);
		env.tier4_budget = 8;
		// A checkout and its fixtures beneath; beside them a lone note, a
		// lone source file, and a text that was dragged into the gallery
		let db = db_with(vec![("hosts/a/proj", 3), ("hosts/a/proj/testdata", 3)]);
		let (b_note, b_code, b_gallery) = ("aa".repeat(32), "bb".repeat(32), "cc".repeat(32));
		{
			let mut db = db.write().unwrap();
			let mut facts: BTreeMap<B3, Facts> = db
				.facts_iter()
				.map(|(b, f)| (b.clone(), f.clone()))
				.collect();
			facts.insert(b_note.clone(), fact("text", "note.txt", 100));
			facts.insert(b_code.clone(), fact("code", "main.go", 100));
			facts.insert(b_gallery.clone(), fact("text", "pasted.txt", 100));
			db.replace_facts(facts);
			let mut dirs = db.dirs().clone();
			dirs.extend([
				placed("hosts/a/notes", &[(&b_note, "note.txt")]),
				placed("hosts/a/src", &[(&b_code, "main.go")]),
			]);
			db.set_dirs(dirs);
			for b3 in [&b_note, &b_code, &b_gallery] {
				up.blobs
					.write()
					.unwrap()
					.insert(b3.clone(), b"some words".to_vec());
			}
			// Tiers 2 and 4 are the question here; tier 3 would lease every
			// text to embed it and muddy the count
			db.patience.no_embeddings = true;
		}
		let client = reqwest::Client::new();

		let (p, ..) = pass_once(&env, "t", &client, &db, &Nudges::default()).await;
		// Tier 2 asked about the checkout and stopped there; tier 4 asked
		// about the note and nothing else
		assert_eq!(p.tier2_calls, 1, "{p:?}");
		assert_eq!(p.tier4_calls, 1, "{p:?}");
		assert_eq!(up.chat_calls.load(Ordering::SeqCst), 2);
		assert_eq!(
			up.lease_calls.load(Ordering::SeqCst),
			1,
			"only the note was leased"
		);
		{
			let db = db.read().unwrap();
			let proj = db.judgment(&key_of(&db, "hosts/a/proj")).unwrap();
			assert_eq!(proj.verdict(), Some(tier2::Verdict::Leave));
			assert_eq!(proj.label(), None);
			assert!(
				db.judgment(&key_of(&db, "hosts/a/proj/testdata")).is_none(),
				"a dir inside a left place is never a question"
			);
			let refused = |b3: &str| {
				db.judgment(&tier4::input_hash(b3))
					.and_then(|j| j.refused().map(String::from))
			};
			for b3 in db.dirs()["hosts/a/proj/testdata"].files.iter() {
				assert!(
					db.judgment(&tier4::input_hash(b3)).is_none(),
					"nor is a file"
				);
			}
			assert_eq!(refused(&b_code).as_deref(), Some(tier4::NOT_KEPT));
			assert_eq!(refused(&b_gallery).as_deref(), Some(tier4::NOWHERE));
			assert_eq!(
				db.judgment(&tier4::input_hash(&b_note)).unwrap().verdict(),
				Some(tier2::Verdict::Leave)
			);
			// Nothing proposed, no label facet pretends
			assert_eq!(db.proposal_groups("anna"), json!([]));
			assert!(db.facet("anna", "label/home/taxes").is_err());

			// What the librarian would leave, as units: the checkout with
			// everything beneath folded in, and the one file on its own
			let left = crate::proposals::left_view(&db, "anna");
			let rows = left.as_array().unwrap();
			assert_eq!(rows.len(), 2, "{left}");
			let place = rows.iter().find(|r| r["what"] == "dir").unwrap();
			assert_eq!(place["path"], "hosts/a/proj");
			assert_eq!(place["name"], "proj");
			assert_eq!(place["count"], 6, "the fixtures fold into the checkout");
			assert_eq!(place["reason"], "A Go project checkout.");
			assert_eq!(place["confidence"], 0.85);
			let file = rows.iter().find(|r| r["what"] == "file").unwrap();
			assert_eq!(file["path"], "hosts/a/notes/note.txt");
			assert_eq!(file["name"], "note.txt");
			assert!(file["media"].is_string());
			assert_eq!(crate::proposals::left_view(&db, "bob"), json!([]), "scoped");
		}

		// The next pass re-asks nothing: a leave is a cached, named judgment
		let (p, ..) = pass_once(&env, "t", &client, &db, &Nudges::default()).await;
		assert_eq!((p.tier2_calls, p.tier4_calls, p.tier2_hits), (0, 0, 1));
		assert_eq!(up.chat_calls.load(Ordering::SeqCst), 2);
		std::fs::remove_dir_all(&dir).ok();
	}

	#[tokio::test]
	async fn the_lease_413_is_a_named_skip_never_a_retry_loop() {
		let up = Arc::new(Upstream::default()); // no blobs: every lease answers 413
		let base = fake_box(up.clone()).await;
		let dir = scratch("lease413");
		let mut env = env_at(&base, &dir);
		env.chat = None; // tier 3 alone
		let db = db_with(vec![("hosts/a/big", 1)]);
		let client = reqwest::Client::new();

		let (p, ..) = pass_once(&env, "t", &client, &db, &Nudges::default()).await;
		assert_eq!((p.embedded, p.embed_skipped), (0, 1));
		assert_eq!(p.blob_bytes, 0, "a 413 carries no content");
		{
			let db = db.read().unwrap();
			let b3 = db.text_candidates("other-model")[0].clone();
			let j = db.judgment(&vectors::skip_hash(&b3, env.blob_max)).unwrap();
			assert_eq!(j.refused(), Some("content too big for the byte lease"));
		}
		// The next pass doesn't fetch again — content can't change under
		// its hash, so the skip is final at this cap
		let (p, ..) = pass_once(&env, "t", &client, &db, &Nudges::default()).await;
		assert_eq!((p.embedded, p.embed_skipped), (0, 0));
		assert_eq!(
			up.lease_calls.load(Ordering::SeqCst),
			1,
			"asked exactly once"
		);

		// …but a raised cap is a new question
		env.blob_max *= 2;
		pass_once(&env, "t", &client, &db, &Nudges::default()).await;
		assert_eq!(up.lease_calls.load(Ordering::SeqCst), 2);
		std::fs::remove_dir_all(&dir).ok();
	}

	#[tokio::test]
	async fn embeddings_flow_into_clusters_and_the_dups_view() {
		let up = Arc::new(Upstream::default());
		let base = fake_box(up.clone()).await;
		let dir = scratch("clusters");
		let mut env = env_at(&base, &dir);
		env.chat = None;
		let client = reqwest::Client::new();

		// Three texts: a document, its renamed re-export, and notes —
		// dissimilar stems, similar sizes, geometry decided by the fake
		// embeddings (resume ≈ cv, notes ⊥ both)
		let mut db = DB::default();
		let rows = [
			(
				"aa".repeat(32),
				"my resume 2021.txt",
				1000u64,
				"resume text",
			),
			("bb".repeat(32), "exported.txt", 1100, "cv text"),
			("cc".repeat(32), "notes.txt", 1050, "notes text"),
		];
		let mut facts = BTreeMap::new();
		for (b3, name, size, content) in &rows {
			facts.insert(b3.clone(), fact("text", name, *size));
			up.blobs
				.write()
				.unwrap()
				.insert(b3.clone(), content.as_bytes().to_vec());
		}
		db.replace_facts(facts);
		let db = Arc::new(RwLock::new(db));

		let (p, moved, _) = pass_once(&env, "t", &client, &db, &Nudges::default()).await;
		assert_eq!(
			p.embedded, 3,
			"all three fetched through the lease and embedded"
		);
		assert!(
			p.blob_bytes > 0,
			"…and the lease bytes are counted honestly"
		);
		assert_eq!(p.clusters, 1);
		assert!(moved);

		let db_r = db.read().unwrap();
		assert_eq!(db_r.vectors_len(), 3, "offsets ride the DB");
		// The facet: the root lists `dups` now that it holds something…
		let facets = db_r.facets("anna");
		assert!(
			facets
				.as_array()
				.unwrap()
				.iter()
				.any(|f| f["facet"] == "dups"),
			"{facets}"
		);
		// …one group, both members, scoped to the asker
		let groups = db_r.facet("anna", "dups").unwrap();
		let dirs_l = groups["dirs"].as_array().unwrap();
		assert_eq!(dirs_l.len(), 1, "{groups}");
		assert_eq!(dirs_l[0]["count"], 2);
		let name = dirs_l[0]["name"].as_str().unwrap();
		let leaves = db_r.facet("anna", &format!("dups/{name}")).unwrap();
		let names: Vec<&str> = leaves["files"]
			.as_array()
			.unwrap()
			.iter()
			.map(|f| f["name"].as_str().unwrap())
			.collect();
		assert_eq!(names, ["exported.txt", "my resume 2021.txt"]);
		assert_eq!(
			db_r.facet("bob", "dups").unwrap()["dirs"],
			json!([]),
			"one household index, per-user visibility"
		);
		std::fs::remove_dir_all(&dir).ok();
	}

	#[tokio::test]
	async fn a_nudged_path_jumps_the_tier2_queue() {
		let up = Arc::new(Upstream {
			chat_reply: RwLock::new(GOOD.into()),
			..Default::default()
		});
		let base = fake_box(up.clone()).await;
		let dir = scratch("nudge");
		let mut env = env_at(&base, &dir);
		env.upstream = None;
		env.budget = 1;
		// "big" would win on size; the nudge says the human is looking at
		// "small" right now
		let db = db_with(vec![("hosts/a/big", 8), ("hosts/a/small", 3)]);
		let client = reqwest::Client::new();
		let nudges = Nudges {
			paths: vec!["hosts/a/small".into()],
			b3s: vec![],
		};

		let (p, ..) = pass_once(&env, "t", &client, &db, &nudges).await;
		assert_eq!(p.tier2_calls, 1);
		let db_r = db.read().unwrap();
		let (small_path, small) = db_r
			.ambiguous_dirs()
			.into_iter()
			.find(|(p, _)| p == "hosts/a/small")
			.unwrap();
		let key = tier2::input_hash(&tier2::canonical_listing(&small_path, &small));
		assert!(
			db_r.judgment(&key).is_some(),
			"the one budgeted call went to the nudged dir"
		);
		std::fs::remove_dir_all(&dir).ok();
	}

	#[tokio::test]
	async fn no_upstream_means_zero_calls_and_the_free_rung_still_runs() {
		let dir = scratch("idle");
		let env = PassEnv {
			media: Some("http://127.0.0.1:1".into()), // never dialed
			db_path: dir.join("db.json").to_string_lossy().into_owned(),
			..Default::default()
		};
		// A stem family: fourteen renames of one resume, different bytes
		let mut db = DB::default();
		let mut facts = BTreeMap::new();
		for i in 0..14 {
			facts.insert(
				format!("{i:02}").repeat(32),
				fact("document", &format!("resume_final_v{i}.docx"), 20_000 + i),
			);
		}
		db.replace_facts(facts);
		let db = Arc::new(RwLock::new(db));
		let client = reqwest::Client::new();

		let (p, moved, _) = pass_once(&env, "t", &client, &db, &Nudges::default()).await;
		assert_eq!(
			(p.tier2_calls, p.tier4_calls, p.embedded, p.blob_bytes),
			(0, 0, 0, 0),
			"no model configured, no wire touched"
		);
		assert_eq!(p.clusters, 1, "the stem rung is free and deterministic");
		assert!(moved);
		let db_r = db.read().unwrap();
		assert_eq!(db_r.judgments_len(), 0, "zero tokens, zero cache rows");
		let groups = db_r.facet("anna", "dups").unwrap();
		assert_eq!(groups["dirs"][0]["count"], 14, "{groups}");
		std::fs::remove_dir_all(&dir).ok();
	}

	// ── the look ────────────────────────────────────────────────────────────────

	#[tokio::test]
	async fn the_look_captions_within_the_budget_and_never_twice() {
		let up = Arc::new(Upstream {
			look_reply: RwLock::new(LOOKED.into()),
			..Default::default()
		});
		let base = fake_box(up.clone()).await;
		let dir = scratch("look");
		let mut env = env_at(&base, &dir);
		env.upstream = None;
		env.look_budget = 1;

		// Three images: a kept old one, a curated new one, a curated older
		// one — and only two have a thumb behind media's door
		let (b_kept, b_new, b_old) = ("11".repeat(32), "22".repeat(32), "33".repeat(32));
		let mut db = DB::default();
		let mut facts = BTreeMap::new();
		let mut kept = fact("image", "attic.jpg", 100);
		kept.kept = true;
		kept.created = 900;
		let mut newest = fact("image", "lake.jpg", 100);
		newest.created = 500;
		let mut older = fact("image", "scan.jpg", 100);
		older.created = 100;
		facts.insert(b_kept.clone(), kept);
		facts.insert(b_new.clone(), newest);
		facts.insert(b_old.clone(), older);
		db.replace_facts(facts);
		let db = Arc::new(RwLock::new(db));
		for b3 in [&b_kept, &b_new] {
			up.thumbs
				.write()
				.unwrap()
				.insert(b3.clone(), b"\xFF\xD8\xFFjpeg".to_vec());
		}
		let client = reqwest::Client::new();

		// Budget one: the curated newest goes first, kept last
		let (p, moved, _) = pass_once(&env, "t", &client, &db, &Nudges::default()).await;
		assert_eq!((p.look_calls, p.look_budget), (1, 1));
		assert_eq!(up.look_calls.load(Ordering::SeqCst), 1);
		assert!(moved, "a caption landed on a facet leaf");
		{
			let db = db.read().unwrap();
			let f = db.get(&b_new).unwrap();
			assert!(f.caption.starts_with("A paddle boat"), "{f:?}");
			assert_eq!(f.tags.len(), 8);
			assert_eq!((f.people, f.when_guess.as_str()), (Some(30), "1990s"));
			assert_eq!(f.look_kind, "photo");
			assert!(db.get(&b_old).unwrap().caption.is_empty(), "budget held");
			let leaf = &db.facet("anna", "kind/image").unwrap()["files"][1];
			assert_eq!(leaf["name"], "lake.jpg");
			assert!(leaf["caption"].as_str().unwrap().contains("lake"));
		}

		// Next sweep: the older curated one has no picture — a named,
		// final refusal, no call spent — so the kept one gets the call
		let (p, ..) = pass_once(&env, "t", &client, &db, &Nudges::default()).await;
		assert_eq!((p.look_calls, p.look_refusals), (1, 1));
		assert_eq!(up.look_calls.load(Ordering::SeqCst), 2);
		{
			let db = db.read().unwrap();
			let j = db.judgment(&look::input_hash(&b_old)).unwrap();
			assert_eq!(j.refused(), Some(look::NO_PICTURE));
			assert!(!db.get(&b_kept).unwrap().caption.is_empty());
		}

		// A third pass spends nothing: seen once, cached forever
		let (p, moved, _) = pass_once(&env, "t", &client, &db, &Nudges::default()).await;
		assert_eq!((p.look_calls, p.look_refusals, p.look_hits), (0, 0, 0));
		assert_eq!(up.look_calls.load(Ordering::SeqCst), 2);
		assert!(!moved);

		// …and a re-derive (a fresh sweep, a dropped savefile) refills the
		// captions from the cache: same facts, no change counted
		{
			let mut db = db.write().unwrap();
			let mut again = BTreeMap::new();
			for (b3, f) in db.facts_iter() {
				let mut bare = f.clone();
				bare.set_look(None);
				again.insert(b3.clone(), bare);
			}
			db.fill_looks(&mut again);
			assert_eq!(db.replace_facts(again), 0, "regenerable, exactly");
		}
		// Search finds it in the model's words, and nothing tier-2-shaped
		// was ever asked
		let hits = db.read().unwrap().search("anna", "paddle", 10);
		let names: Vec<&str> = hits.iter().map(|h| h["name"].as_str().unwrap()).collect();
		assert_eq!(
			names,
			["attic.jpg", "lake.jpg"],
			"the two the model saw, same words, name as the tie"
		);
		assert_eq!(up.chat_calls.load(Ordering::SeqCst), 0);
		std::fs::remove_dir_all(&dir).ok();
	}

	#[tokio::test]
	async fn a_rambling_look_is_refused_briefly_and_a_missing_thumb_is_retried() {
		let up = Arc::new(Upstream {
			look_reply: RwLock::new("What a lovely lake!".into()),
			..Default::default()
		});
		let base = fake_box(up.clone()).await;
		let dir = scratch("look_refuse");
		let mut env = env_at(&base, &dir);
		env.upstream = None;
		let b3 = "44".repeat(32);
		let mut db = DB::default();
		let mut facts = BTreeMap::new();
		facts.insert(b3.clone(), fact("image", "lake.jpg", 100));
		db.replace_facts(facts);
		let db = Arc::new(RwLock::new(db));
		up.thumbs
			.write()
			.unwrap()
			.insert(b3.clone(), b"jpeg".to_vec());
		let client = reqwest::Client::new();

		let (p, ..) = pass_once(&env, "t", &client, &db, &Nudges::default()).await;
		assert_eq!((p.look_calls, p.look_refusals), (1, 1));
		{
			let db = db.read().unwrap();
			let j = db.judgment(&look::input_hash(&b3)).unwrap();
			assert_eq!(j.refused(), Some("the reply wasn't JSON"));
			assert!(db.get(&b3).unwrap().caption.is_empty(), "never made up");
		}
		// Fresh: not re-asked
		let (p, ..) = pass_once(&env, "t", &client, &db, &Nudges::default()).await;
		assert_eq!((p.look_calls, p.look_refusals), (0, 0));
		// Stale, and the model has learned manners: asked again, captioned
		{
			let mut db = db.write().unwrap();
			let key = look::input_hash(&b3);
			let mut stale = db.judgment(&key).unwrap().clone();
			stale.when = 1;
			db.remember(key, stale);
			*up.look_reply.write().unwrap() = LOOKED.into();
		}
		let (p, ..) = pass_once(&env, "t", &client, &db, &Nudges::default()).await;
		assert_eq!(p.look_calls, 1);
		assert!(!db.read().unwrap().get(&b3).unwrap().caption.is_empty());
		std::fs::remove_dir_all(&dir).ok();
	}

	// ── tier 4 ──────────────────────────────────────────────────────────────────────

	#[tokio::test]
	async fn tier4_judges_the_residue_budgeted_and_cached() {
		let up = Arc::new(Upstream {
			chat_reply: RwLock::new(GOOD.into()),
			..Default::default()
		});
		let base = fake_box(up.clone()).await;
		let dir = scratch("tier4");
		let mut env = env_at(&base, &dir);
		env.chat = None; // no tier 2: every chat call below is tier 4's
		env.tier4_budget = 1;

		// Two unconfident texts — the residue — with bytes behind the lease,
		// each sitting somewhere
		let mut db = DB::default();
		let mut facts = BTreeMap::new();
		for (b3, name, text) in [
			("aa".repeat(32), "scan_0001.txt", "Mietvertrag, Hauptstr. 5"),
			("bb".repeat(32), "scan_0002.txt", "Nebenkosten 2021"),
		] {
			facts.insert(b3.clone(), fact("text", name, 100));
			up.blobs
				.write()
				.unwrap()
				.insert(b3, text.as_bytes().to_vec());
		}
		db.replace_facts(facts);
		db.set_dirs(
			[placed("hosts/a/scans", &[
				(&"aa".repeat(32), "scan_0001.txt"),
				(&"bb".repeat(32), "scan_0002.txt"),
			])]
			.into(),
		);
		let db = Arc::new(RwLock::new(db));
		let client = reqwest::Client::new();

		// The budget is the wall: one call, one judgment
		let (p, _, proposals_moved) =
			pass_once(&env, "t", &client, &db, &Nudges::default()).await;
		assert_eq!((p.tier4_calls, p.tier4_budget), (1, 1));
		assert_eq!(up.chat_calls.load(Ordering::SeqCst), 1);
		assert!(p.blob_bytes > 0, "the lease bytes are counted");
		assert!(proposals_moved, "a sure judgment lands in the inbox");
		assert_eq!(p.proposals, 1);

		// The next sweep: the second file gets its call, the first answers
		// from cache — zero tokens
		let (p, ..) = pass_once(&env, "t", &client, &db, &Nudges::default()).await;
		assert_eq!((p.tier4_calls, p.tier4_hits), (1, 1), "resumed, cached");
		assert_eq!(up.chat_calls.load(Ordering::SeqCst), 2);

		// A second identical sweep spends zero tokens — the doc's gate
		let (p, ..) = pass_once(&env, "t", &client, &db, &Nudges::default()).await;
		assert_eq!((p.tier4_calls, p.tier4_hits), (0, 2));
		assert_eq!(up.chat_calls.load(Ordering::SeqCst), 2);

		// …and the rows read as one label group, tier invisible
		let groups = db.read().unwrap().proposal_groups("anna");
		let g = &groups.as_array().unwrap()[0];
		assert_eq!(g["batch"], "label/home/taxes", "{groups}");
		assert_eq!(g["count"], 2);
		std::fs::remove_dir_all(&dir).ok();
	}

	#[tokio::test]
	async fn tier4_refusals_are_named_and_the_final_ones_stay_final() {
		let up = Arc::new(Upstream {
			chat_reply: RwLock::new("It's probably taxes?".into()), // prose
			..Default::default()
		});
		let base = fake_box(up.clone()).await;
		let dir = scratch("tier4_refuse");
		let mut env = env_at(&base, &dir);
		env.chat = None;
		env.tier4_budget = 8;

		let b_image = "11".repeat(32); // no text to read: unjudgeable
		let b_big = "22".repeat(32); // no blob in the fake box: lease 413
		let b_text = "33".repeat(32); // fetched, but the model rambles
		let mut db = DB::default();
		let mut facts = BTreeMap::new();
		facts.insert(b_image.clone(), fact("image", "holiday.jpg", 100));
		facts.insert(b_big.clone(), fact("text", "huge.log", 100));
		facts.insert(b_text.clone(), fact("text", "notes.txt", 100));
		up.blobs
			.write()
			.unwrap()
			.insert(b_text.clone(), b"some notes".to_vec());
		db.replace_facts(facts);
		db.set_dirs(
			[
				placed("hosts/a/pics", &[(&b_image, "holiday.jpg")]),
				placed("hosts/a/logs", &[(&b_big, "huge.log")]),
				placed("hosts/a/misc", &[(&b_text, "notes.txt")]),
			]
			.into(),
		);
		let db = Arc::new(RwLock::new(db));
		let client = reqwest::Client::new();

		let (p, ..) = pass_once(&env, "t", &client, &db, &Nudges::default()).await;
		assert_eq!(p.tier4_refusals, 3, "every refusal named, none silent");
		assert_eq!(
			up.chat_calls.load(Ordering::SeqCst),
			1,
			"only readable content reaches the model"
		);
		{
			let db = db.read().unwrap();
			let reason = |b3: &str| {
				db.judgment(&tier4::input_hash(b3))
					.and_then(|j| j.refused().map(String::from))
			};
			assert_eq!(reason(&b_image).as_deref(), Some(tier4::UNJUDGEABLE));
			assert_eq!(reason(&b_big).as_deref(), Some(tier4::TOO_BIG));
			assert_eq!(
				reason(&b_text).as_deref(),
				Some("the reply wasn't JSON"),
				"never a made-up label"
			);
		}

		// The next pass re-asks nothing: the final two are final, the
		// malformed one is still cooling off
		let (p, ..) = pass_once(&env, "t", &client, &db, &Nudges::default()).await;
		assert_eq!((p.tier4_calls, p.tier4_refusals), (0, 0));
		assert_eq!(up.chat_calls.load(Ordering::SeqCst), 1);

		// A stale malformed refusal becomes a question again — and only it
		{
			let mut db = db.write().unwrap();
			let key = tier4::input_hash(&b_text);
			let mut stale = db.judgment(&key).unwrap().clone();
			stale.when = 1;
			db.remember(key, stale);
			*up.chat_reply.write().unwrap() = GOOD.into();
		}
		let (p, ..) = pass_once(&env, "t", &client, &db, &Nudges::default()).await;
		assert_eq!(p.tier4_calls, 1);
		assert_eq!(up.chat_calls.load(Ordering::SeqCst), 2);
		assert!(
			db.read()
				.unwrap()
				.judgment(&tier4::input_hash(&b_text))
				.unwrap()
				.label()
				.is_some()
		);
		std::fs::remove_dir_all(&dir).ok();
	}
}
