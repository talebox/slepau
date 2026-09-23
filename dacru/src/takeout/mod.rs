//! `dacru takeout <dir>` — a Google Takeout, moved in.
//!
//! Promise 9's named migration (`docs/talebox_plan.md`): *"without Google"
//! begins by moving out cleanly*. This is **not** an ingest.
//! [`crate::ingest`] mirrors a machine's folders into the attic — `kept`
//! records the gallery never shows — because a home dir is a backup. A
//! Takeout is somebody's photo library, and it belongs in the gallery,
//! with its albums and its dates. So it is a **folder drop**, shaped
//! exactly like the one the web makes when you drag a folder onto it
//! (`web/common/stores/media.ts`), and nothing is invented on the node:
//!
//! - **the album is `X-Path`** — the folder a photo sat in, which media
//!   keeps as `arrival.path`; one import is one `X-Batch`, which is what
//!   "came in together" means to the librarian (`docs/lanli.md`).
//! - **the date is the sidecar's `photoTakenTime`**, set through the
//!   record patch as the date ladder's hand-set rung. Google's timestamp
//!   is what *your old library believed*, corrected by hand over the
//!   years, and it has to outlive whatever the bytes' EXIF says — `told`
//!   is the one rung nothing below can overwrite (`slepau/kurji/src/db/taken.rs`).
//! - **the re-run is harmless** — media dedups on content (`by_hash`), so
//!   a second run over the same tree makes no second record, and the
//!   have-protocol keeps the bytes home before that even comes up.
//!
//! Every file we decide not to carry is receipted — [`crate::ingest`]'s
//! rule, kept: every byte we decided not to carry, accounted for. A kill
//! -9 mid-run is answered by running it again: the manifest is only an
//! optimization, the content address is the correctness.
//!
//! ## The two halves
//!
//! [`plan`] is what needs no node: the kinds, the album, the pairing (most
//! of the job), the sidecar's facts, the walk. This file is the run — the
//! verb, the manifest, the receipt, and the resume.
//!
//! **The wire is `client::media`'s**, not this file's: the drop door and
//! the record patch, streamed off disk, on the core's one retry ladder,
//! with the session renewed at the door when the node says it ran out.
//! takeout used to own a second copy of all of it — its own `call`, its
//! own `post`, its own 429 rule — which is exactly the thing the design
//! doc forbids ("write paths are the client core's, full stop"). What
//! stays here is what a *reader* decides: which photo, under what name, in
//! what album, with what date.
//! raw guards: the takes below `#[cfg(test)]` are deliberate. Every
//! production lock in this crate goes through `lock_ok` (`src/lock.rs`),
//! which also clears the poison and names the caller once; in a test a
//! poisoned lock is a finding and it should be loud.

pub(crate) mod plan;

use std::{
	collections::{HashMap, HashSet},
	fs, io,
	path::{Path, PathBuf},
	sync::OnceLock,
};

use client::{
	batch::{self, RetryPolicy},
	conn::Config,
	media::{self, Arrival, Auth, Nope},
	secret::TokenStore,
};
use plan::{Line, Photo, Plan};
use serde::{Deserialize, Serialize};
use tokio::task::JoinSet;

use crate::{atomic, fmt, hashing, manifest, paths, receipt, rules, send, session, walk};

// ── the manifest ────────────────────────────────────────────────────────

/// One manifest line: what a path was, and what became of it. Read back
/// next run so unchanged `(size, mtime)` skips the rehash and a photo
/// already on record skips the wire entirely.
#[derive(Serialize, Deserialize, Clone)]
pub(crate) struct Kept {
	pub(crate) path: String,
	#[serde(default, skip_serializing_if = "String::is_empty")]
	pub(crate) album: String,
	pub(crate) size: u64,
	pub(crate) mtime: u64,
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub(crate) blake3: Option<String>,
	/// The capture date the *record* carries — not what the sidecar
	/// wanted. The two differ exactly until the patch lands.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub(crate) taken: Option<i64>,
	/// The record these bytes landed on
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub(crate) id: Option<String>,
}

/// The last run's notes, and how many lines of them didn't read. A bad
/// line is not a failure here — the photo it named gets read and offered
/// again, which is safe by content address — but it is never swallowed
/// either: the run says how many (D6's `SkipCounted`).
fn read_manifest(path: &Path) -> (Vec<Kept>, usize) {
	let Ok(text) = fs::read_to_string(path) else {
		return (Vec::new(), 0);
	};
	let mut kept = Vec::new();
	let mut skipped = 0;
	for line in text.lines().filter(|l| !l.trim().is_empty()) {
		match serde_json::from_str::<Kept>(line) {
			Ok(k) => kept.push(k),
			Err(_) => skipped += 1,
		}
	}
	(kept, skipped)
}

/// Written whole, fsync'd, then renamed — so a crash mid-write leaves the
/// previous manifest intact for the next run to resume from, and a
/// manifest that says a photo landed is a manifest the disk really has
/// (one durability policy, [`atomic`]).
fn write_manifest(path: &Path, kept: &[Kept]) -> io::Result<()> {
	atomic::write_with(path, |w| {
		for k in kept {
			writeln!(w, "{}", serde_json::to_string(k)?)?;
		}
		Ok(())
	})
}

/// The receipt: [`receipt`]'s writer, so it lands whole and fsync'd
/// rather than truncated in place (R8) and every path in it is escaped —
/// a tab in a filename used to invent a column in a file `dacru status`
/// and the librarian both read (R23).
fn write_receipt(path: &Path, root: &Path, lines: &[Line], total: u64) -> io::Result<()> {
	let mut out = receipt::Receipt::new(
		"takeout",
		root,
		"what came across, what didn't, and why — fields are tab-separated",
	);
	for line in lines {
		out.say(&line.render());
	}
	out.write_full(path, total)
}

// ── the run ─────────────────────────────────────────────────────────────

/// How many photos ride the wire at once. Every request is a fresh
/// TCP+TLS handshake the core dials and closes (`connection: close`), and
/// the client is idle for every millisecond the node spends storing what
/// landed — so 10,000 photos in lockstep is 10,000 sequential handshakes
/// with nothing in them (P6). A small wave overlaps them; it stays small
/// because a bulk import is the one client that could bury a node.
/// `TAKEOUT_IN_FLIGHT` changes it — a test seam, and the way out if a box
/// doesn't like the company. One is the old lockstep, exactly.
pub(crate) fn in_flight() -> usize {
	static AT_ONCE: OnceLock<usize> = OnceLock::new();
	*AT_ONCE.get_or_init(|| {
		std::env::var("TAKEOUT_IN_FLIGHT")
			.ok()
			.and_then(|v| v.parse().ok())
			.filter(|v| *v > 0)
			.unwrap_or(4)
	})
}

/// How many records may be learned before the manifest is written again.
/// The ids are the only thing a re-run can't re-derive — a photo the node
/// already holds is skipped by *remembering its record*, so an id thrown
/// away is a whole file re-crossing a slow link (C1). Written as the run
/// goes, so a kill -9 costs at most this many.
const KEEP_EVERY: usize = 100;

/// What the run does with the manifest as it fills in. [`run`] writes it;
/// a test watches it.
pub(crate) type Keep<'a> = &'a dyn Fn(&[Kept]);

/// Why a run ended before its last photo.
pub(crate) enum Stop {
	/// **Nobody is signed in here any more** — the token was renewed at
	/// the door and the node still said no. Every remaining photo would
	/// answer the same, so the run stops instead of carrying all of them
	/// across just to collect refusals (R12).
	SignedOut(String),
	/// **Nobody answered.** A node that stopped talking hasn't taken the
	/// next photo either; the same run picks up later where it stopped.
	Wire(String),
}

#[derive(Default)]
pub(crate) struct Carried {
	/// Photos whose bytes crossed the wire
	pub(crate) sent: usize,
	pub(crate) sent_bytes: u64,
	/// Posted, and the node answered with a record it already had —
	/// `by_hash`, which is what makes a re-run harmless
	pub(crate) rejoined: usize,
	/// Skipped without a request: the node holds these bytes and there is
	/// nothing left to say about them
	pub(crate) already: usize,
	pub(crate) dated: usize,
	pub(crate) refused: usize,
	pub(crate) lines: Vec<Line>,
	pub(crate) manifest: Vec<Kept>,
	/// Set when the run ended early — the manifest still holds every id it
	/// learned before it did
	pub(crate) stopped: Option<Stop>,
}

/// One photo's crossing, as a task gets it — everything owned, because it
/// rides the wave.
struct Crossing {
	at: usize,
	hash: String,
	/// The record we already know, when we do — then the drop door is
	/// skipped and only the date may still go
	id: Option<String>,
	on_record: Option<i64>,
	/// What the sidecar says the date is
	wanted: Option<i64>,
	name: String,
	album: String,
	path: PathBuf,
	size: u64,
	mime: &'static str,
}

/// …and what came of it.
#[derive(Default)]
struct Crossed {
	at: usize,
	hash: String,
	/// The record it landed on, and the date that record carries. Kept
	/// even when the run stops right after: an id learned is an id
	/// written down (C1).
	landed: Option<(String, Option<i64>)>,
	/// Its bytes went out the drop door
	posted: bool,
	dated: bool,
	/// The node said no about this photo — one receipt line, and the run
	/// carries on
	refused: Option<String>,
	/// …or about the run, which ends here
	stop: Option<Stop>,
	/// A fresh session this crossing was handed at the door, for whatever
	/// crosses next
	fresh: Option<String>,
}

/// A no, sorted: the photo's own (`Ok`, a receipt line) or the run's
/// (`Err`, it ends here).
fn sort_out(nope: Nope) -> Result<String, Stop> {
	match nope {
		Nope::Refused(why) => Ok(why),
		Nope::SignedOut(why) => Err(Stop::SignedOut(why)),
		Nope::Wire(why) => Err(Stop::Wire(why)),
	}
}

/// **One photo across**: the drop door when the node needs its bytes,
/// then the date when the record isn't carrying it yet. Both through
/// `client::media`, which streams the file off disk rather than holding it
/// (R12) and renews the session at the door if the node says it ran out.
async fn cross(
	cfg: Config,
	token: String,
	data: Option<PathBuf>,
	run: String,
	job: Crossing,
	policy: RetryPolicy,
) -> Crossed {
	// One session per crossing, renewable at the door: what it is handed
	// back is the run's from here on ([`Crossed::fresh`])
	let mut auth = Auth::new(token, data);
	let mut out = Crossed {
		at: job.at,
		hash: job.hash,
		..Default::default()
	};
	'photo: {
		let (id, mut on_record) = match job.id {
			Some(id) => (id, job.on_record),
			None => {
				let file = Arrival {
					path: &job.path,
					name: &job.name,
					album: &job.album,
					size: job.size,
					mime: job.mime,
				};
				match media::post_file(&cfg, &mut auth, Some(&run), &file, &policy).await {
					Ok(record) => {
						out.posted = true;
						let ts = record.taken_ts();
						(record.id, ts)
					},
					Err(nope) => {
						match sort_out(nope) {
							Ok(why) => out.refused = Some(why),
							Err(stop) => out.stop = Some(stop),
						}
						break 'photo;
					},
				}
			},
		};
		if plan::date_needed(job.wanted, on_record) {
			let ts = job.wanted.expect("a date that's needed is a date we have");
			match media::set_taken(&cfg, &mut auth, &id, ts, &policy).await {
				Ok(landed) => {
					out.dated = true;
					on_record = Some(landed);
				},
				// The bytes are home either way — the id is the thing worth
				// keeping, so this falls through rather than breaking out
				Err(nope) => match sort_out(nope) {
					Ok(why) => out.refused = Some(format!("its date wouldn't take: {why}")),
					Err(stop) => out.stop = Some(stop),
				},
			}
		}
		out.landed = Some((id, on_record));
	}
	out.fresh = (auth.renewals() > 0).then(|| auth.token().to_owned());
	out
}

/// The wire half: one have-check, then the photos the node doesn't
/// already hold for us, then their dates — [`in_flight`] of them at a
/// time. Answers what moved; a run that ended early says so in
/// [`Carried::stopped`] and still hands back every id it learned.
#[allow(clippy::too_many_arguments)]
pub(crate) async fn carry(
	cfg: &Config,
	token: &str,
	data: Option<&Path>,
	run: &str,
	photos: &[Photo],
	known: &[Kept],
	progress: bool,
	keep: Keep<'_>,
) -> Carried {
	carry_with(
		cfg,
		token,
		data,
		run,
		photos,
		known,
		progress,
		keep,
		in_flight(),
		RetryPolicy::default(),
	)
	.await
}

/// [`carry`] with the wave depth and the retry ladder in hand instead of
/// read from [`in_flight`] and the core's default — the tests pin both, so
/// a faked node answers in the order it was written and a bad minute costs
/// no wall clock.
#[allow(clippy::too_many_arguments)]
pub(crate) async fn carry_with(
	cfg: &Config,
	token: &str,
	data: Option<&Path>,
	run: &str,
	photos: &[Photo],
	known: &[Kept],
	progress: bool,
	keep: Keep<'_>,
	at_once: usize,
	policy: RetryPolicy,
) -> Carried {
	let mut out = Carried::default();
	// hash → (record id, the date the record carries)
	let mut landed: HashMap<String, (String, Option<i64>)> = HashMap::new();

	// One record per unique blob: the second path with the same bytes is
	// receipted, not uploaded
	let mut order: Vec<usize> = (0..photos.len()).collect();
	order.sort_by(|a, b| plan::priority(&photos[*a]).cmp(&plan::priority(&photos[*b])));
	let mut carrier: HashMap<&str, usize> = HashMap::new();
	let mut carriers: Vec<usize> = Vec::new();
	let mut want: HashMap<usize, Option<i64>> = HashMap::new();
	for i in order {
		let Some(hash) = photos[i].hash.as_deref() else {
			continue;
		};
		match carrier.get(hash) {
			Some(&first) => {
				// The album's copy leads, but if it is the bucket's copy
				// that knows the date, the date still comes across
				if want[&first].is_none() {
					want.insert(first, photos[i].taken);
				}
				out.lines.push(Line::Dup {
					rel: photos[i].rel.clone(),
					of: photos[first].rel.clone(),
				});
			},
			None => {
				carrier.insert(hash, i);
				want.insert(i, photos[i].taken);
				carriers.push(i);
			},
		}
	}

	let unique: Vec<String> = carriers
		.iter()
		.filter_map(|i| photos[*i].hash.clone())
		.collect();
	if unique.is_empty() {
		return out;
	}

	// Everything below may end early — and whatever it learned is written
	// down all the same, which is the whole of C1
	'wire: {
		if progress {
			println!("Checking what your node already has...");
		}
		let mut token = token.to_owned();
		let data = data.map(Path::to_path_buf);
		let missing: HashSet<String> =
			match batch::have(cfg, Some(&token), batch::Run::of(run), &unique).await {
				Ok(missing) => missing.into_iter().collect(),
				Err(why) => {
					out.stopped = Some(Stop::Wire(why));
					break 'wire;
				},
			};
		let remembered: HashMap<&str, &Kept> = known
			.iter()
			.filter(|k| k.id.is_some())
			.filter_map(|k| k.blake3.as_deref().map(|h| (h, k)))
			.collect();
		if progress {
			let fresh = missing.len();
			// Saturating: a node that answers with hashes we never asked
			// about is odd, not a reason to panic on the way to a status line
			match unique.len().saturating_sub(fresh) {
				0 => println!("Sending {} photos...", fmt::count(fresh)),
				_ if fresh == 0 => println!("Your node already has every photo."),
				n => println!(
					"Sending {} photos — {} already there...",
					fmt::count(fresh),
					fmt::count(n)
				),
			}
		}

		let mut wave: JoinSet<Crossed> = JoinSet::new();
		let mut queued = carriers.iter().copied();
		let mut since_kept = 0usize;
		loop {
			// Top the wave back up — unless the run is over, in which case
			// what's already out there is the last of it
			while out.stopped.is_none() && wave.len() < at_once.max(1) {
				let Some(i) = queued.next() else { break };
				let photo = &photos[i];
				let hash = photo.hash.clone().expect("a carrier is a hashed photo");
				let wanted = want[&i];
				let held = remembered
					.get(hash.as_str())
					.filter(|_| !missing.contains(&hash));
				let known_id = held.and_then(|k| k.id.clone());
				let on_record = held.and_then(|k| k.taken);
				// Nothing left to ask about: the node holds these bytes and
				// either we know the record's date is right, or there is no
				// date to tell it. The bytes stay home — re-POSTing a photo
				// the node already has costs every byte of it just to hear
				// its id again (C1).
				if !missing.contains(&hash) && !plan::date_needed(wanted, on_record) {
					out.already += 1;
					if let Some(id) = known_id {
						landed.insert(hash, (id, on_record));
					}
					continue;
				}
				if known_id.is_some() {
					out.already += 1;
				}
				let job = Crossing {
					at: i,
					hash,
					id: known_id,
					on_record,
					wanted,
					name: photo.name.clone(),
					album: photo.album.clone(),
					path: photo.abs.clone(),
					size: photo.size,
					mime: plan::mime_of(&photo.name).unwrap_or(""),
				};
				wave.spawn(cross(
					cfg.clone(),
					token.clone(),
					data.clone(),
					run.to_owned(),
					job,
					policy,
				));
			}
			let Some(done) = wave.join_next().await else {
				break;
			};
			let done = match done {
				Ok(done) => done,
				Err(err) => {
					if out.stopped.is_none() {
						out.stopped = Some(Stop::Wire(format!(
							"one of the sends stopped partway ({err})"
						)));
					}
					continue;
				},
			};
			// A session the door minted for one photo is the run's now
			if let Some(fresh) = done.fresh {
				token = fresh;
			}
			if done.posted {
				if missing.contains(&done.hash) {
					out.sent += 1;
					out.sent_bytes += photos[done.at].size;
				} else {
					// The node had these bytes and answered with the record
					// they already belong to — `by_hash`
					out.rejoined += 1;
				}
			}
			if done.dated {
				out.dated += 1;
			}
			if let Some(why) = done.refused {
				out.refused += 1;
				out.lines.push(Line::Refused {
					rel: photos[done.at].rel.clone(),
					why,
				});
			}
			if let Some((id, on_record)) = done.landed {
				landed.insert(done.hash, (id, on_record));
				since_kept += 1;
			}
			if out.stopped.is_none() {
				out.stopped = done.stop;
			}
			if since_kept >= KEEP_EVERY {
				since_kept = 0;
				keep(&manifest_of(photos, &landed));
			}
		}
	}

	out.manifest = manifest_of(photos, &landed);
	out
}

/// Every path gets a manifest line — the duplicates too, so the next run
/// reuses their hashes instead of reading them again, and the ones that
/// landed carry the record they landed on.
fn manifest_of(
	photos: &[Photo],
	landed: &HashMap<String, (String, Option<i64>)>,
) -> Vec<Kept> {
	photos
		.iter()
		.map(|p| {
			let seen = p.hash.as_deref().and_then(|h| landed.get(h));
			Kept {
				path: p.rel.clone(),
				album: p.album.clone(),
				size: p.size,
				mtime: p.mtime,
				blake3: p.hash.clone(),
				taken: seen.and_then(|(_, ts)| *ts),
				id: seen.map(|(id, _)| id.clone()),
			}
		})
		.collect()
}

// ── the verb ────────────────────────────────────────────────────────────

/// `dacru takeout <dir>`: read the export, send the photos, keep the
/// receipt. Run it again any time — the second run moves nothing.
pub fn run(data: &Path, dir: &Path) -> i32 {
	// The one preamble (D9): canonicalize — so two spellings of a folder
	// are one folder — then is-it-a-folder, then dacru's own walls at it or
	// above it, then can-it-be-read
	let mut ground = walk::Ground::here(data);
	let root = match rules::rooted(dir, "takeout", ground.house()) {
		Ok(root) => root,
		Err(why) => {
			eprintln!("{why}");
			return 1;
		},
	};
	let mut plan = match plan::plan(&root, &mut ground) {
		Ok(plan) => plan,
		Err(err) => {
			eprintln!("Couldn't read {}: {err}", dir.display());
			return 1;
		},
	};
	if plan.photos.is_empty() {
		println!(
			"No photos in {} — is that the folder Google gave you?",
			dir.display()
		);
		return 1;
	}
	let key = manifest::out_key(&root);
	let out_dir = paths::takeout_dir(data, &key);
	if let Err(err) = fs::create_dir_all(&out_dir) {
		eprintln!("Couldn't write to {}: {err}", out_dir.display());
		return 1;
	}
	let manifest = paths::takeout_manifest(data, &key);
	let receipt = paths::takeout_receipt(data, &key);
	let (known, unread) = read_manifest(&manifest);
	if unread > 0 {
		println!(
			"{} of last time's notes didn't read — those photos get read again.",
			fmt::count(unread)
		);
	}

	let prev = prev_of(&known);
	match plan.albums() {
		0 => println!("Reading {} photos...", fmt::count(plan.photos.len())),
		n => println!(
			"Reading {} photos from {} albums...",
			fmt::count(plan.photos.len()),
			fmt::count(n)
		),
	}
	let (_, reused) = hash_photos(&mut plan, &prev);
	if reused > 0 {
		println!("{} unchanged since last time.", fmt::count(reused));
	}

	let token = match session::require_token(data) {
		Ok(store) => store.get().unwrap_or_default(),
		Err(why) => {
			write_manifest(&manifest, &hashes_only(&plan.photos)).ok();
			match write_receipt(&receipt, &root, &plan.lines, plan.skipped) {
				Ok(()) => println!("Saved the plan to {}.", receipt.display()),
				Err(err) => eprintln!("Couldn't write the plan down ({err})."),
			}
			println!("{why} Then run this again to send.");
			return 0;
		},
	};

	let cfg = session::media_config(crate::door_url(data));
	// One run is one drop: it rides `X-Batch` on every photo of it and
	// media keeps it as `arrival.batch` — what "came in together" means to
	// the librarian
	let run = batch::run_id_for("takeout");
	let keep = |kept: &[Kept]| {
		write_manifest(&manifest, kept).ok();
	};
	let carried = session::block_on(carry(
		&cfg,
		&token,
		Some(data),
		&run,
		&plan.photos,
		&known,
		true,
		&keep,
	));

	plan.lines.extend(carried.lines);
	// The notes are how the next run knows what the node already holds —
	// worth a line when they can't be kept, because losing them costs
	// every photo's bytes again
	if let Err(err) = write_manifest(&manifest, &carried.manifest) {
		eprintln!(
			"Couldn't save what came across ({err}) — the next run reads it all again."
		);
	}
	if let Err(err) = write_receipt(&receipt, &root, &plan.lines, plan.skipped) {
		eprintln!("Couldn't write the receipt: {err}");
	}
	if carried.sent > 0 {
		println!(
			"Sent {} photos, {}.",
			fmt::count(carried.sent),
			fmt::bytes(carried.sent_bytes)
		);
	}
	match carried.already + carried.rejoined {
		0 => {},
		n => println!("{} were already there.", fmt::count(n)),
	}
	if carried.dated > 0 {
		println!(
			"Dated {} of them the way Google had them.",
			fmt::count(carried.dated)
		);
	}
	// The import reached its end with nothing refused. A `Stop::SignedOut` or
	// a `Stop::Wire` stopped it mid-run, and a refusal left photos home — in
	// both cases nothing is said, and the box's own lease converging to
	// `stopped` is the honest word then.
	if carried.stopped.is_none() && carried.refused == 0 {
		send::announce_end(&cfg, Some(&token), &run);
	}
	match carried.stopped {
		// Nobody is signed in here any more. Every remaining photo would
		// answer the same, so the run stopped instead of carrying them all
		// across to collect refusals (R12).
		Some(Stop::SignedOut(why)) => {
			eprintln!("Couldn't send: your session ran out ({why}).");
			eprintln!("Sign in again, then run this again — it picks up where it left off.");
			1
		},
		Some(Stop::Wire(why)) => {
			eprintln!("Couldn't send: {why}");
			eprintln!("Run it again when you're ready — it picks up where it left off.");
			1
		},
		None if carried.refused == 0 => {
			println!(
				"All done — your photos are on your node. Receipt: {} (run {run})",
				receipt.display()
			);
			0
		},
		None => {
			eprintln!(
				"Done, but your node refused {} — see the receipt: {} (run {run})",
				fmt::count(carried.refused),
				receipt.display()
			);
			1
		},
	}
}

/// What the walk knows on its own: every path, its hash, and no record
/// yet. Written when there is nobody to send to — the next run picks the
/// hashes back up instead of reading every photo again.
fn hashes_only(photos: &[Photo]) -> Vec<Kept> { manifest_of(photos, &HashMap::new()) }

/// What the last run's notes can vouch for: rel path → `(size, mtime,
/// hash)`. [`hashing::prev_of`]'s twin for takeout's richer row, which
/// carries an album, a date and a record id as well.
fn prev_of(known: &[Kept]) -> hashing::Prev {
	known
		.iter()
		.map(|k| (k.path.clone(), (k.size, k.mtime, k.blake3.clone())))
		.collect()
}

/// The blake3 pass — [`hashing`]'s, the one in this crate. Unchanged
/// `(size, mtime)` reuses the recorded hash; a photo that turned
/// unreadable since the walk becomes a receipt line instead of vanishing.
/// Returns `(hashed, reused)`.
fn hash_photos(plan: &mut Plan, prev: &hashing::Prev) -> (usize, usize) {
	let mut files: Vec<hashing::FileMeta> = plan
		.photos
		.iter()
		.map(|p| hashing::FileMeta {
			rel: p.rel.clone(),
			abs: p.abs.clone(),
			size: p.size,
			mtime: p.mtime,
			hash: None,
		})
		.collect();
	let tally = hashing::hash_all(&mut files, prev);
	for lost in tally.lost {
		plan.skipped += lost.bytes;
		plan.lines.push(Line::Unreadable {
			rel: lost.rel,
			bytes: lost.bytes,
			why: lost.why,
		});
	}
	let hashes: HashMap<String, String> = files
		.into_iter()
		.filter_map(|f| f.hash.map(|h| (f.rel, h)))
		.collect();
	// A photo that couldn't be read is already receipted; it doesn't ride
	plan.photos.retain(|p| hashes.contains_key(&p.rel));
	for photo in plan.photos.iter_mut() {
		photo.hash = hashes.get(&photo.rel).cloned();
	}
	(tally.hashed, tally.reused)
}

#[cfg(test)]
mod tests {
	use std::{
		collections::BTreeMap,
		net::{TcpListener, TcpStream},
		sync::{Arc, Mutex},
		time::Duration,
	};

	use common::test_env::TmpDir;

	use super::*;
	use crate::door;

	/// The albums + JSON-sidecar fixture promise 9 asks for, checked in at
	/// `dacru/tests/fixtures/takeout` (the crate had no fixture convention
	/// before this). Two albums a person made, one `Photos from <year>`
	/// bucket, both sidecar spellings, a truncated one, the `(1)` duplicate
	/// dance, a shouting extension, a non-ASCII name, an `-edited`
	/// derivative, a photo with no sidecar at all, the same photo filed in
	/// an album *and* the bucket, and Takeout's own paperwork.
	pub(crate) fn fixture() -> PathBuf { Path::new(FIXTURES).join("takeout") }

	const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures");

	/// A walk with no walls in it — what a plan of a fixture wants, and
	/// cheap: a wall check with nothing to compare against does nothing.
	pub(crate) fn no_walls() -> walk::Ground {
		walk::Ground::of(rules::House::new(Path::new("/nonexistent/dacru"), &[]))
	}

	/// The workspace's one guard (docs/dedup_2026-08-30.md 2.16) — kept on
	/// panic with its path announced, gone otherwise.
	fn tmp_dir(test: &str) -> TmpDir { TmpDir::new("dacru_takeout", test) }

	/// Where a run of the fixture keeps its notes.
	fn notes_at(data: &Path) -> PathBuf {
		let key = manifest::out_key(&fixture().canonicalize().unwrap());
		paths::takeout_manifest(data, &key)
	}

	/// …and its receipt.
	fn receipt_at(data: &Path) -> PathBuf {
		let key = manifest::out_key(&fixture().canonicalize().unwrap());
		paths::takeout_receipt(data, &key)
	}

	// ── a node, faked ─────────────────────────────────────────────────────

	/// Close enough to kurji's doors where it matters: `have` answers off
	/// the record index, the upload door dedups on the blake3 of the bytes
	/// and answers with the record it *already had* (`by_hash`), and the
	/// record patch sets the told date. Every request is kept, so a test
	/// can say exactly what crossed the wire.
	struct FakeNode {
		port: u16,
		state: Arc<Mutex<NodeState>>,
	}

	/// How the drop door is feeling.
	#[derive(Default, Clone, Copy, PartialEq, Eq)]
	enum Mood {
		#[default]
		Fine,
		/// Asks the next this-many requests to slow down (429), then takes
		/// them. A per-IP limit is real on these doors, and the answer to
		/// being asked to wait is to wait (R13).
		Busy(usize),
		/// Honest for this many photos, then nobody answers properly again
		/// — a node that went quiet mid-run
		SourAfter(usize),
		/// The answer kurji gives a session that ran out: the token
		/// resolves to nobody, and nobody may upload (a 403, not a 401)
		SignedOut,
	}

	#[derive(Default)]
	struct NodeState {
		by_hash: HashMap<String, Record>,
		by_id: HashMap<String, String>,
		asks: Vec<(String, String)>,
		batches: HashSet<String>,
		mood: Mood,
	}

	#[derive(Clone)]
	struct Record {
		id: String,
		name: String,
		path: String,
		taken: Option<i64>,
	}

	impl Record {
		fn json(&self) -> String {
			let taken = match self.taken {
				Some(ts) => format!(r#","taken":{{"ts":{ts},"confidence":"told"}}"#),
				None => String::new(),
			};
			format!(
				r#"{{"id":"{}","name":"{}","tier":"curated"{taken}}}"#,
				self.id, self.name
			)
		}
	}

	/// A proquint, the way every id in this house is spelled.
	fn quint(n: u16) -> String {
		const C: &[u8] = b"bdfghjklmnprstvz";
		const V: &[u8] = b"aiou";
		let n = n as usize;
		let s = [
			C[(n >> 12) & 0xF],
			V[(n >> 10) & 0x3],
			C[(n >> 6) & 0xF],
			V[(n >> 4) & 0x3],
			C[n & 0xF],
		];
		String::from_utf8(s.to_vec()).unwrap()
	}

	impl NodeState {
		fn answer(
			&mut self,
			method: &str,
			path: &str,
			headers: &BTreeMap<String, String>,
			body: &[u8],
		) -> (u16, String) {
			self.asks.push((method.to_owned(), path.to_owned()));
			if let Some(batch) = headers.get("x-batch") {
				self.batches.insert(batch.clone());
			}
			match (method, path) {
				("POST", "/kurji/ingest/have") => {
					let v: serde_json::Value = serde_json::from_slice(body).unwrap();
					let missing: Vec<&str> = v["hashes"]
						.as_array()
						.unwrap()
						.iter()
						.filter_map(|h| h.as_str())
						.filter(|h| !self.by_hash.contains_key(*h))
						.collect();
					(200, serde_json::json!({ "missing": missing }).to_string())
				},
				// The box's run's-end door: the cheapest ask there is, and a
				// no-op however often it's made
				("POST", "/kurji/ingest/end") => (200, "{}".into()),
				("POST", "/kurji/kurji") => {
					match self.mood {
						Mood::SignedOut => {
							return (403, "Public isn't allowed to upload.".into());
						},
						Mood::Busy(0) => self.mood = Mood::Fine,
						Mood::Busy(left) => {
							self.mood = Mood::Busy(left - 1);
							return (429, "slow down".into());
						},
						Mood::SourAfter(0) => return (500, String::new()),
						Mood::SourAfter(left) => self.mood = Mood::SourAfter(left - 1),
						Mood::Fine => {},
					}
					let hash = blake3::hash(body).to_hex().to_string();
					if let Some(had) = self.by_hash.get(&hash) {
						return (200, had.json());
					}
					let n = self.by_hash.len() as u16 + 1;
					let record = Record {
						id: format!("{}_{}", quint(0xBABA), quint(n)),
						name: disposition_name(
							headers
								.get("content-disposition")
								.map_or("", String::as_str),
						),
						path: pct_decode(headers.get("x-path").map_or("", String::as_str)),
						taken: None,
					};
					let json = record.json();
					self.by_id.insert(record.id.clone(), hash.clone());
					self.by_hash.insert(hash, record);
					(200, json)
				},
				("PATCH", p) if p.starts_with("/kurji/") => {
					let v: serde_json::Value = serde_json::from_slice(body).unwrap();
					let Some(hash) = self.by_id.get(&p["/kurji/".len()..]).cloned() else {
						return (404, "no such record".into());
					};
					let record = self.by_hash.get_mut(&hash).unwrap();
					record.taken = v["taken"]["ts"].as_i64();
					(200, record.json())
				},
				_ => (404, "no such door".into()),
			}
		}
	}

	/// `attachment; filename*=UTF-8''<pct-encoded>` — what the web sends,
	/// and what media reads back out.
	fn disposition_name(value: &str) -> String {
		value
			.split_once("filename*=UTF-8''")
			.map(|(_, v)| pct_decode(v.trim()))
			.unwrap_or_default()
	}

	fn pct_decode(v: &str) -> String {
		let bytes = v.as_bytes();
		let mut out = Vec::with_capacity(bytes.len());
		let mut i = 0;
		while i < bytes.len() {
			if bytes[i] == b'%' && i + 2 < bytes.len() {
				if let Ok(b) = u8::from_str_radix(&v[i + 1..i + 3], 16) {
					out.push(b);
					i += 3;
					continue;
				}
			}
			out.push(bytes[i]);
			i += 1;
		}
		String::from_utf8_lossy(&out).into_owned()
	}

	impl FakeNode {
		fn open() -> Self { Self::in_mood(Mood::Fine) }

		fn in_mood(mood: Mood) -> Self {
			let listener = TcpListener::bind("127.0.0.1:0").expect("a loopback port");
			let port = listener.local_addr().unwrap().port();
			let state = Arc::new(Mutex::new(NodeState {
				mood,
				..Default::default()
			}));
			let theirs = state.clone();
			// One connection per ask, the way `connection: close` means it.
			// A thread per connection, because the client sends a few at
			// once now. No shutdown: they die with the test process, like
			// `crate::door`'s.
			std::thread::spawn(move || {
				for stream in listener.incoming().flatten() {
					let mine = theirs.clone();
					std::thread::spawn(move || serve(stream, &mine));
				}
			});
			Self { port, state }
		}

		fn url(&self) -> String { format!("http://127.0.0.1:{}", self.port) }

		/// The drop door is well again.
		fn cheer_up(&self) { self.state.lock().unwrap().mood = Mood::Fine; }

		/// Every ask so far, `"<METHOD> <path>"`
		fn asks(&self) -> Vec<String> {
			self
				.state
				.lock()
				.unwrap()
				.asks
				.iter()
				.map(|(m, p)| format!("{m} {p}"))
				.collect()
		}

		/// How many photos were offered to the drop door
		fn drops(&self) -> usize {
			self
				.asks()
				.iter()
				.filter(|a| *a == "POST /kurji/kurji")
				.count()
		}

		/// The records it holds, by the name they were uploaded under
		fn records(&self) -> HashMap<String, Record> {
			self
				.state
				.lock()
				.unwrap()
				.by_hash
				.values()
				.map(|r| (r.name.clone(), r.clone()))
				.collect()
		}

		fn batches(&self) -> Vec<String> {
			let mut v: Vec<String> =
				self.state.lock().unwrap().batches.iter().cloned().collect();
			v.sort();
			v
		}
	}

	/// The framer is [`crate::door`]'s (D15) — this fake kept a copy of
	/// "head to the blank line, then exactly the announced body" that was
	/// subtly its own. What stays here is the only part that is this
	/// node's: turning the head into the map [`NodeState::answer`] reads.
	fn serve(mut stream: TcpStream, state: &Arc<Mutex<NodeState>>) {
		let Ok(asked) = door::read_request(&mut stream) else {
			return;
		};
		let headers: BTreeMap<String, String> = asked
			.head
			.lines()
			.skip(1)
			.filter_map(|line| line.split_once(':'))
			.map(|(k, v)| (k.trim().to_lowercase(), v.trim().to_owned()))
			.collect();
		let (status, reply) =
			state
				.lock()
				.unwrap()
				.answer(&asked.method, &asked.path, &headers, &asked.body);
		door::answer(&mut stream, status, reply.as_bytes()).ok();
	}

	/// What `dacru login` leaves behind, written straight in.
	fn sign_in(data: &Path, node: &FakeNode) {
		fs::create_dir_all(data).unwrap();
		fs::write(paths::node(data), node.url()).unwrap();
		fs::write(paths::token(data), "a-token").unwrap();
	}

	/// One [`carry`] over the fixture, wired the way [`run`] wires it — with
	/// the wave pinned to one photo and a ladder that never waits, so a
	/// node in a mood answers in the order it was written and a bad minute
	/// costs no wall clock. Writes the notes back, like the verb does.
	fn carry_once(node: &FakeNode, data: &Path, notes: &Path) -> Carried {
		carry_once_trying(node, data, notes, 1)
	}

	/// …with the ladder's attempts in hand, for the one test that is about
	/// the ladder.
	fn carry_once_trying(
		node: &FakeNode,
		data: &Path,
		notes: &Path,
		tries: u32,
	) -> Carried {
		let mut plan = plan::plan(&fixture(), &mut no_walls()).expect("the fixture reads");
		let (known, unread) = read_manifest(notes);
		assert_eq!(unread, 0, "the notes we wrote read back");
		hash_photos(&mut plan, &prev_of(&known));
		let carried = session::block_on(carry_with(
			&session::media_config(node.url()),
			"a-token",
			Some(data),
			"takeout_t1h69s_test",
			&plan.photos,
			&known,
			false,
			&|_| {},
			1,
			RetryPolicy {
				tries,
				start: Duration::ZERO,
				retry_429: true,
			},
		));
		write_manifest(notes, &carried.manifest).unwrap();
		carried
	}

	// ── the gate: promise 9's two asks ────────────────────────────────────

	#[test]
	fn a_takeout_lands_every_photo_with_its_album_and_its_date() {
		let node = FakeNode::open();
		let tmp = tmp_dir("first_run");
		let data = tmp.join("dacru");
		sign_in(&data, &node);

		assert_eq!(run(&data, &fixture()), 0, "the import finishes clean");

		let records = node.records();
		let mut landed: Vec<&str> = records.keys().map(String::as_str).collect();
		landed.sort_unstable();
		assert_eq!(
			landed,
			vec![
				"IMG_0001(1).jpg",
				"IMG_0001.jpg",
				"IMG_0002.JPG",
				"IMG_0004.png",
				"IMG_0005-edited.jpg",
				"IMG_0005.jpg",
				"IMG_0006.jpg",
				"VID_0003.mp4",
				"a_really_long_photo_name_from_the_old_phone_2019.jpg",
				"café_niño.jpg",
			],
			"every photo in the export, and the twice-filed one exactly once"
		);

		// The album is `X-Path`, the year bucket is nothing
		assert_eq!(records["IMG_0001.jpg"].path, "Beach 2019");
		assert_eq!(records["café_niño.jpg"].path, "Beach 2019");
		assert_eq!(records["VID_0003.mp4"].path, "Cumpleaños");
		assert_eq!(records["IMG_0005-edited.jpg"].path, "Cumpleaños");
		assert_eq!(
			records["IMG_0006.jpg"].path, "",
			"Google's year bucket is not an album a person made"
		);

		// The dates came off the sidecars, the derivative off its original,
		// and the photo Google lost the JSON for is honestly undated
		assert_eq!(records["IMG_0001.jpg"].taken, Some(1562952600));
		assert_eq!(records["IMG_0001(1).jpg"].taken, Some(1562952601));
		assert_eq!(records["IMG_0002.JPG"].taken, Some(1562953000));
		assert_eq!(records["café_niño.jpg"].taken, Some(1562953100));
		assert_eq!(
			records["a_really_long_photo_name_from_the_old_phone_2019.jpg"].taken,
			Some(1562953200)
		);
		assert_eq!(records["VID_0003.mp4"].taken, Some(1565000000));
		assert_eq!(records["IMG_0005.jpg"].taken, Some(1565001000));
		assert_eq!(records["IMG_0005-edited.jpg"].taken, Some(1565001000));
		assert_eq!(records["IMG_0006.jpg"].taken, Some(1562960000));
		assert_eq!(
			records["IMG_0004.png"].taken, None,
			"no sidecar, no invented date — the door's own ladder still has EXIF"
		);

		// One import is one drop: one batch id on every photo of it
		let batches = node.batches();
		assert_eq!(batches.len(), 1, "one run, one batch: {batches:?}");
		assert!(
			batches[0].starts_with("takeout_"),
			"named for the door it came through: {batches:?}"
		);

		// The receipt says what happened to the copy Google filed twice
		let receipt = fs::read_to_string(receipt_at(&data)).unwrap();
		assert!(
			receipt.contains(
				"dup\tTakeout/Google Photos/Photos from 2019/IMG_0001.jpg\t\
				 Takeout/Google Photos/Beach 2019/IMG_0001.jpg\n"
			),
			"one record, and the album's copy is the one that named it: {receipt}"
		);
	}

	#[test]
	fn a_second_run_over_the_same_tree_is_one_have_and_nothing_more() {
		let node = FakeNode::open();
		let tmp = tmp_dir("second_run");
		let data = tmp.join("dacru");
		sign_in(&data, &node);

		assert_eq!(run(&data, &fixture()), 0);
		let first = node.asks().len();
		let landed = node.records();

		assert_eq!(run(&data, &fixture()), 0, "the second run finishes clean");
		assert_eq!(
			node.asks()[first..],
			["POST /kurji/ingest/have", "POST /kurji/ingest/end"],
			"the have-check and the run's end, and not one byte after them"
		);
		assert_eq!(
			node.records().len(),
			landed.len(),
			"no second record — `by_hash` never had to be asked"
		);
		for (name, before) in &landed {
			assert_eq!(
				node.records()[name].taken,
				before.taken,
				"{name}'s date didn't move either"
			);
		}
	}

	#[test]
	fn a_re_run_that_forgot_everything_makes_no_second_record() {
		let node = FakeNode::open();
		let tmp = tmp_dir("forgetful");
		let data = tmp.join("dacru");
		sign_in(&data, &node);
		assert_eq!(run(&data, &fixture()), 0);
		let landed = node.records();
		let first = node.asks().len();

		// A new laptop, a restored backup, a wiped data dir: nothing
		// remembered, so every photo whose date we can't vouch for is
		// offered again. `by_hash` is what makes that harmless.
		let fresh = tmp.join("dacru_again");
		sign_in(&fresh, &node);
		assert_eq!(run(&fresh, &fixture()), 0, "the re-run finishes clean");

		let asks = node.asks();
		let after = &asks[first..];
		assert_eq!(
			after.iter().filter(|a| a.starts_with("PATCH")).count(),
			0,
			"the records already carry their dates — nothing to say: {after:?}"
		);
		let records = node.records();
		assert_eq!(
			records.len(),
			landed.len(),
			"the same bytes made the same records: {}",
			records.len()
		);
		for (name, before) in &landed {
			assert_eq!(records[name].id, before.id, "{name} is the same record");
			assert_eq!(records[name].taken, before.taken, "{name} kept its date");
			assert_eq!(records[name].path, before.path, "{name} kept its album");
		}
		// C1's other half: the node holds these bytes, and the one photo
		// with no date to tell it about is skipped without a request at all
		assert!(
			node.drops() < 2 * landed.len(),
			"the undated one wasn't offered again: {} drops for {} records",
			node.drops(),
			landed.len()
		);
	}

	/// R13: being asked to slow down is weather, not an answer. Both lanes
	/// climb the core's one ladder now ([`RetryPolicy`], `retry_429`) — the
	/// ingest lane used to die on the first 429 while a takeout waited the
	/// same one out, and per-IP limits on these doors are real.
	#[test]
	fn a_slow_down_is_waited_out_not_carried_home_as_a_refusal() {
		let node = FakeNode::in_mood(Mood::Busy(1));
		let tmp = tmp_dir("busy");
		let data = tmp.join("dacru");
		sign_in(&data, &node);
		let notes = tmp.join("manifest.jsonl");

		let carried = carry_once_trying(&node, &data, &notes, 2);
		assert!(carried.stopped.is_none(), "it waited, and then it landed");
		assert_eq!(carried.refused, 0, "a wait is nobody's refusal");
		assert_eq!(carried.sent, 10, "every unique photo crossed");
		assert_eq!(
			node.drops(),
			11,
			"ten photos and the one that had to ask twice"
		);
	}

	// ── when the node says no ──────────────────────────────────────────────

	/// R12: a session that ran out ends the run. It used to carry *every
	/// remaining photo's full bytes* across just to collect a refusal for
	/// each — an overnight import whose token expired at 3am uploaded the
	/// whole library to a door that was never going to take it.
	///
	/// kurji answers a run-out session with a **403**, not a 401: auth
	/// resolves a dead token to `public`, and public may not upload.
	#[test]
	fn a_session_that_ran_out_ends_the_run_instead_of_offering_the_rest() {
		let node = FakeNode::in_mood(Mood::SignedOut);
		let tmp = tmp_dir("signed_out");
		let data = tmp.join("dacru");
		sign_in(&data, &node);

		assert_eq!(run(&data, &fixture()), 1, "and it says so in the exit");
		let drops = node.drops();
		assert!(
			(1..=in_flight()).contains(&drops),
			"it stopped at the first no, not after all ten: {drops}"
		);

		// The hashes are still written down — the next run reads them back
		// instead of re-reading every photo — and nothing claims a record
		let (kept, unread) = read_manifest(&notes_at(&data));
		assert_eq!((kept.len(), unread), (11, 0), "every path, no torn line");
		assert!(kept.iter().all(|k| k.blake3.is_some()), "hashes kept");
		assert!(kept.iter().all(|k| k.id.is_none()), "nothing landed");
		assert!(receipt_at(&data).exists(), "and the plan is on disk");
	}

	/// C1: the ids of what landed are written down as the run goes, so a
	/// wire that goes quiet costs the *rest* of the import and not the
	/// beginning of it. Before this, a `Nope::Wire` threw every id away and
	/// the next run re-POSTed each photo whole — the node deduped by hash,
	/// so nothing double-stored, but every byte crossed a slow link twice.
	#[test]
	fn a_wire_that_goes_quiet_keeps_the_ids_and_the_resume_re_sends_nothing() {
		let node = FakeNode::in_mood(Mood::SourAfter(3));
		let tmp = tmp_dir("resume");
		let data = tmp.join("dacru");
		sign_in(&data, &node);
		let notes = tmp.join("manifest.jsonl");

		let first = carry_once(&node, &data, &notes);
		assert!(
			matches!(first.stopped, Some(Stop::Wire(_))),
			"the node stopped answering"
		);
		assert_eq!(first.sent, 3, "three crossed before it did");
		assert_eq!(node.records().len(), 3);
		let (kept, _) = read_manifest(&notes);
		assert_eq!(
			kept.iter().filter(|k| k.id.is_some()).count(),
			4,
			"and their records are on disk, though the run ended badly — four \
			 paths for three records, because Google filed one of them twice"
		);

		// The node is well again. What it already holds must not re-cross:
		// seven photos never made it, and seven is what goes.
		node.cheer_up();
		let before = node.drops();
		let second = carry_once(&node, &data, &notes);
		assert_eq!(
			node.drops() - before,
			7,
			"only what the node never got — not one byte of the first three"
		);
		assert!(second.stopped.is_none(), "and it finished this time");
		assert_eq!(
			second.already, 3,
			"the three it holds were skipped without a request"
		);
		assert_eq!(second.sent, 7);
		assert_eq!(node.records().len(), 10, "one record per unique photo");
	}
}
