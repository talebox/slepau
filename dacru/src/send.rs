//! The wire half of `dacru ingest` — have, blobs (sliced when a file
//! outgrows a batch), tree (`docs/anchor.md` §ingest, M1).
//!
//! Correctness is idempotence, never bookkeeping: every step keys on
//! content or upserts, so a kill -9 anywhere is answered by running
//! again — the have-protocol skips whatever already landed, and a big
//! file killed mid-crossing picks up at the node's acked offset. The
//! verbs ride the client core (`client::batch`); nothing here speaks
//! HTTP itself, because anything the core can't express dacru must not do.
//!
//! Every run has an id (`client::batch::run_id`, `ingest_<ts>_<rand>`):
//! minted once per `ingest`, `adopt` or `watch` cycle, stamped on every
//! call of it, and named in the closing line (the watcher's rolling
//! receipt) — so a night's ingest can be matched to the group the
//! librarian makes of it (`docs/lanli.md`). It stays out of `receipt.txt`
//! on purpose: that file converges to one blob, and a re-run must move
//! nothing.
//! raw guards: the takes below `#[cfg(test)]` are deliberate. Every
//! production lock in this crate goes through `lock_ok` (`src/lock.rs`),
//! which also clears the poison and names the caller once; in a test a
//! poisoned lock is a finding and it should be loud.

use std::{
	cell::Cell,
	collections::{HashMap, HashSet},
	fs, io,
	path::Path,
	sync::OnceLock,
};

use client::{
	batch::{self, Blob, TreeEntry},
	conn::{Config, NodeUploader, Posted, Uploader},
	hosts::query_escape,
	proto::mint_op,
	upload::Upload,
};
use tokio::task::JoinSet;

use crate::{
	fmt, git, hashing,
	ingest::Outcome,
	manifest::{self, OnBadLine, Row},
	receipt, session,
};

/// One request's worth of blob bytes — the batch bound, and the slice the
/// big ones cross in. `INGEST_SLICE_BYTES` shrinks it: a test seam only
/// (the it-suite slices a small file instead of hauling a 128MB fixture),
/// read once, never user-facing.
pub(crate) fn slice_bytes() -> u64 {
	static BYTES: OnceLock<u64> = OnceLock::new();
	*BYTES.get_or_init(|| {
		std::env::var("INGEST_SLICE_BYTES")
			.ok()
			.and_then(|v| v.parse().ok())
			.filter(|v| *v > 0)
			.unwrap_or(batch::MAX_BYTES)
	})
}

/// How many blob requests ride the wire at once. A node spends most of a
/// request fsyncing and recording what landed, and the client is idle for
/// every millisecond of it — so the next batch's bytes go out while it
/// works. `INGEST_IN_FLIGHT` changes it: a test seam only (and the way out
/// if a box doesn't like the company), read once, never user-facing. One
/// is the old lockstep, exactly.
pub(crate) fn in_flight() -> usize {
	static AT_ONCE: OnceLock<usize> = OnceLock::new();
	*AT_ONCE.get_or_init(|| {
		std::env::var("INGEST_IN_FLIGHT")
			.ok()
			.and_then(|v| v.parse().ok())
			.filter(|v| *v > 0)
			.unwrap_or(4)
	})
}

/// A media-door config: same node, no stream — these are plain POSTs.
/// One builder for it, in [`session`], where every other door's lives.
pub(crate) fn config(node: String) -> Config { session::media_config(node) }

/// What one send did — the numbers adopt's ceremony and the watcher's
/// receipt both read.
#[derive(Default)]
pub(crate) struct SendStats {
	/// Blobs the node acknowledged this run — what crossed, never the plan
	pub(crate) sent: usize,
	pub(crate) sent_bytes: u64,
	/// Tree entries the upsert created (a re-run files zero — idempotence)
	pub(crate) created: u64,
	pub(crate) refused: Vec<batch::Refusal>,
}

/// What a door's "too big" teaches: the smallest size it refused whole.
/// One gate per process — the watcher keeps its across passes, the
/// one-shot verbs mint a fresh one — so a capped blob is refused up
/// front, by name, every pass, without another read of its bytes. A
/// restart is the retry. ([`RepoShelf`]'s give-up latch, with a size on
/// it.)
#[derive(Default)]
pub(crate) struct SendGate {
	floor: Cell<Option<u64>>,
}

impl SendGate {
	pub(crate) fn new() -> Self { Self::default() }

	/// Would the door just say no again? True at or above the floor.
	fn refuses(&self, size: u64) -> bool { self.floor.get().is_some_and(|f| size >= f) }

	/// The door refused `size` whole — the floor comes down to it.
	fn learn(&self, size: u64) {
		self
			.floor
			.set(Some(self.floor.get().map_or(size, |f| f.min(size))));
	}
}

/// Sends what the local half wrote: the missing content, then the tree.
/// One warm line per phase; refusals land in the receipt and the exit.
/// `machine` is this install's identity, presented on every tree call
/// (`crate::machine`).
pub fn run(
	data: &Path,
	root: &Path,
	out: &Outcome,
	token: &str,
	machine: &batch::Machine,
) -> i32 {
	let entries = match entries_of(&out.manifest) {
		Ok(v) => v,
		Err(err) => {
			eprintln!("Couldn't read the manifest back: {err}");
			return 1;
		},
	};
	let cfg = config(crate::door_url(data));
	let run = batch::run_id();
	let rt = session::runtime();
	let gate = SendGate::new();
	match rt.block_on(send(
		&cfg,
		Some(token),
		&run,
		root,
		&entries,
		true,
		// One-shot ingest: one run, one whole plan
		true,
		&gate,
		slice_bytes(),
		machine,
	)) {
		Ok(stats) => {
			// A refusal nobody could write down is the one thing a receipt
			// exists to prevent, so this is said out loud now
			if let Err(err) = receipt_refusals(&out.receipt, &entries, &stats.refused) {
				eprintln!("Couldn't write the refusals into your receipt ({err}).");
			}
			// The receipt converges too (docs/anchor.md §seam census): its
			// final bytes — refusals and all — land as one immutable blob,
			// filed under `hosts/<host>/.receipts/` so the audit trail is
			// browsable through the mount. Best-effort: the files are safe
			// either way, and a re-run converges it then.
			if let Err(why) = rt.block_on(converge_receipt(
				&cfg,
				Some(token),
				batch::Run::of(&run),
				&manifest::out_key(root),
				&out.receipt,
				machine,
			)) {
				eprintln!(
					"Couldn't file the receipt on your node ({why}) — it's still at {}.",
					out.receipt.display()
				);
			}
			// The run ran to its end, refusals and all (those are the
			// receipt's business): say so, so the box can call it `sent` now
			// instead of after its quiet window. The `Err(why)` arm says
			// nothing — a send that died on the wire never reached its end.
			announce_end(&cfg, Some(token), &run);
			if stats.refused.is_empty() {
				println!(
					"All done — everything's on your node. Receipt: {} (run {run})",
					out.receipt.display()
				);
				0
			} else {
				eprintln!(
					"Done, but your node refused {} — see the receipt: {} (run {run})",
					fmt::count(stats.refused.len()),
					out.receipt.display()
				);
				1
			}
		},
		Err(why) => {
			eprintln!("Couldn't send: {why}");
			eprintln!("Run it again when you're ready — it picks up where it left off.");
			1
		},
	}
}

/// The three phases, in order. Returns what moved and what was refused —
/// a wire that never answered is an `Err` instead, and a re-run's
/// business; a refusal never stops the tree from filing. `run` is this
/// run's id, stamped on every call; `progress` gates the warm lines: the
/// watcher runs this quietly, many times a day. `whole_run` says whether
/// this send's own missing numbers *are* the run's plan: true for a
/// one-shot `ingest` and an `adopt`, false for a watcher, whose one run
/// crosses folder by folder and cannot state a whole it has not walked —
/// a folder's share would be a made-up denominator, so it states none.
/// `gate` holds the door's "too big" — what it refused once stays home up
/// front, unread — and guards the batch lane only: the sliced door exists
/// for what's over the bound. `slice` is one request's worth
/// ([`slice_bytes`]); the batches ride [`in_flight`] of them at a time
/// ([`send_batches`]), the big ones one at a time behind them.
#[allow(clippy::too_many_arguments)]
pub(crate) async fn send(
	cfg: &Config,
	token: Option<&str>,
	run: &str,
	root: &Path,
	entries: &[Row],
	progress: bool,
	whole_run: bool,
	gate: &SendGate,
	slice: u64,
	machine: &batch::Machine,
) -> Result<SendStats, String> {
	send_with(
		cfg,
		token,
		run,
		root,
		entries,
		progress,
		whole_run,
		gate,
		slice,
		in_flight(),
		machine,
	)
	.await
}

/// [`send`] with the wave depth in hand instead of read from
/// [`in_flight`] — the tests pin it, so a scripted door still answers the
/// requests in the order it was written.
#[allow(clippy::too_many_arguments)]
async fn send_with(
	cfg: &Config,
	token: Option<&str>,
	run: &str,
	root: &Path,
	entries: &[Row],
	progress: bool,
	whole_run: bool,
	gate: &SendGate,
	slice: u64,
	at_once: usize,
	machine: &batch::Machine,
) -> Result<SendStats, String> {
	let mut stats = SendStats::default();
	if entries.is_empty() {
		return Ok(stats);
	}

	if progress {
		println!("Checking what your node already has...");
	}
	let unique = manifest::unique_hashes(entries);
	let missing: HashSet<String> = batch::have(cfg, token, batch::Run::of(run), &unique)
		.await?
		.into_iter()
		.collect();

	// The plan is what this send is about to offer, known only here and
	// only after the have-protocol answered — the CLI's own "Sending N
	// files" numbers. It rides every call of the run from here on; the
	// door keeps the first, once. A watcher's folder-by-folder send says
	// nothing (see `whole_run`), and so does a run with nothing to send.
	let mut plan: Option<(u64, u64)> = None;
	let blobs = to_send(entries, root, &missing);
	if blobs.is_empty() {
		if progress {
			println!("Your node already has every file.");
		}
	} else {
		let already = unique.len() - blobs.len();
		let files = blobs.len();
		let bytes: u64 = blobs.iter().map(|b| b.size).sum();
		if whole_run {
			plan = Some((files as u64, bytes));
		}
		if progress {
			match already {
				0 => println!(
					"Sending {} files, {}...",
					fmt::count(files),
					fmt::bytes(bytes)
				),
				n => println!(
					"Sending {} files, {} — {} already there...",
					fmt::count(files),
					fmt::bytes(bytes),
					fmt::count(n)
				),
			}
		}
		let plan_batches = batch::plan(blobs, slice);
		let many = plan_batches.batches.len() + plan_batches.big.len() > 1;
		let mut to_go = ToGo {
			files,
			bytes,
			say: progress && many,
		};
		send_batches(
			cfg,
			token,
			run,
			plan,
			&plan_batches.batches,
			gate,
			at_once,
			&mut stats,
			&mut to_go,
		)
		.await?;
		// The big ones after the batches, one at a time: the smalls land
		// fast, the folder's bulk fills in behind, and a file crossing in
		// slices already has the wire to itself — company would only slow
		// it. The gate stays out of their way too — slices fit any door —
		// but a cap on a slice still teaches it, like any other.
		for b in &plan_batches.big {
			if progress {
				let name = b
					.path
					.file_name()
					.map(|n| n.to_string_lossy().into_owned())
					.unwrap_or_else(|| b.path.display().to_string());
				println!(
					"Sending the big ones piece by piece — {name} ({})...",
					fmt::bytes(b.size)
				);
			}
			let reply =
				batch::send_blob_sliced(cfg, token, stamp_of(run, plan), b, slice, |at| {
					if progress {
						println!("...picking up at {}.", fmt::bytes(at));
					}
				})
				.await?;
			// One blob, always answered for: landed or refused, by shape
			if !reply.landed.is_empty() {
				stats.sent += 1;
				stats.sent_bytes += b.size;
			}
			for r in &reply.refused {
				if r.why == batch::TOO_BIG {
					gate.learn(b.size);
				}
			}
			stats.refused.extend(reply.refused);
			to_go.settled(1, b.size);
		}
	}

	if progress {
		println!("Filing {} paths...", fmt::count(entries.len()));
	}
	// The manifest's rows *are* the wire's tree lines ([`manifest::Row`]),
	// so filing them costs no copy of the whole vec any more (P13)
	let (created, _) = batch::tree(
		cfg,
		token,
		stamp_of(run, plan),
		machine,
		&root.to_string_lossy(),
		entries,
	)
	.await?;
	stats.created = created;
	// Say what the upsert did — a re-run filing nothing new is the
	// idempotence the resume story rests on, so it's worth a line.
	if progress {
		match created {
			0 => println!(
				"Filed {} paths — all already there.",
				fmt::count(entries.len())
			),
			n => println!(
				"Filed {} paths — {} new.",
				fmt::count(entries.len()),
				fmt::count(n as usize)
			),
		}
	}
	Ok(stats)
}

/// The countdown behind the warm lines: what's still out there, and
/// whether to say so (one folder's worth, quietly, is no news). Replies
/// land out of order now, so the count follows what came back — never
/// where the plan thinks we are.
struct ToGo {
	files: usize,
	bytes: u64,
	say: bool,
}

impl ToGo {
	/// This much is settled — quietly, for the half of a batch the gate
	/// kept home while the rest is still crossing
	fn gone(&mut self, files: usize, bytes: u64) {
		self.files -= files;
		self.bytes -= bytes;
	}

	/// …and the same, with the line — one per request that finishes
	fn settled(&mut self, files: usize, bytes: u64) {
		self.gone(files, bytes);
		if self.say && self.files > 0 {
			println!(
				"{} files, {} to go...",
				fmt::count(self.files),
				fmt::bytes(self.bytes)
			);
		}
	}
}

/// The batch lane, `at_once` requests deep. The gate stays out here on
/// the outer task — it filters before anything is dispatched, and learns
/// from every reply as it lands — so the tasks own their blobs and never
/// touch it. One consequence, and it's a fair trade: a floor learned
/// mid-wave comes down a beat late, so up to `at_once - 1` batches can
/// already be gone when it does. They come back refused by name, which is
/// the same answer, one wave later.
///
/// The first wire error ends the send: whatever is still in flight goes
/// with the wave, and a re-run picks it all up — every door here keys on
/// content. The answers that did land don't paper over it.
#[allow(clippy::too_many_arguments)]
async fn send_batches(
	cfg: &Config,
	token: Option<&str>,
	run: &str,
	plan: Option<(u64, u64)>,
	batches: &[Vec<Blob>],
	gate: &SendGate,
	at_once: usize,
	stats: &mut SendStats,
	to_go: &mut ToGo,
) -> Result<(), String> {
	let at_once = at_once.max(1);
	let mut wave: JoinSet<(Vec<Blob>, Result<batch::BlobsReply, String>)> = JoinSet::new();
	let mut queued = batches.iter();
	loop {
		// Top the wave back up, then wait on whichever lands first
		while wave.len() < at_once {
			let Some(blobs) = queued.next() else { break };
			// The gate first: what the door already called too big stays
			// home — refused again by name, so the receipts re-earn their
			// lines each pass, but never read again.
			let mut going = Vec::with_capacity(blobs.len());
			let (mut home, mut home_bytes) = (0usize, 0u64);
			for b in blobs {
				if gate.refuses(b.size) {
					stats.refused.push(batch::Refusal {
						hash: b.hash.clone(),
						why: batch::TOO_BIG.into(),
					});
					home += 1;
					home_bytes += b.size;
				} else {
					going.push(b.clone());
				}
			}
			if going.is_empty() {
				to_go.settled(home, home_bytes);
				continue;
			}
			to_go.gone(home, home_bytes);
			let (cfg, run) = (cfg.clone(), run.to_string());
			let token = token.map(String::from);
			wave.spawn(async move {
				let reply =
					batch::send_blobs(&cfg, token.as_deref(), stamp_of(&run, plan), &going).await;
				(going, reply)
			});
		}
		let Some(landed) = wave.join_next().await else {
			break;
		};
		let (going, reply) =
			landed.map_err(|err| format!("one of the sends stopped partway ({err})"))?;
		let reply = reply?;
		// The contract: every hash lands or is refused. One that got
		// neither answer surfaces — never assumed landed.
		for hash in batch::unaccounted(&going, &reply) {
			stats.refused.push(batch::Refusal {
				hash,
				why: "your node never answered for this one".into(),
			});
		}
		let size_of: HashMap<&str, u64> =
			going.iter().map(|b| (b.hash.as_str(), b.size)).collect();
		// Landed is what crossed — the count and the bytes follow it, never
		// the plan
		stats.sent += reply.landed.len();
		stats.sent_bytes += reply
			.landed
			.iter()
			.filter_map(|h| size_of.get(h.as_str()))
			.sum::<u64>();
		// A "too big" from the door teaches the gate its floor
		for r in &reply.refused {
			if r.why == batch::TOO_BIG
				&& let Some(size) = size_of.get(r.hash.as_str())
			{
				gate.learn(*size);
			}
		}
		stats.refused.extend(reply.refused);
		to_go.settled(going.len(), going.iter().map(|b| b.size).sum());
	}
	Ok(())
}

/// The run's stamp for one call: the id, and — when this send could state
/// them for the whole run — the plan's two numbers.
fn stamp_of(run: &str, plan: Option<(u64, u64)>) -> batch::Run<'_> {
	match plan {
		Some((files, bytes)) => batch::Run::planned(run, files, bytes),
		None => batch::Run::of(run),
	}
}

/// Reads the manifest back — the send trusts the file, not memory, so a
/// resume after a kill and a fresh run walk the same road.
///
/// The send lane's policy is [`OnBadLine::Fail`] (D6): a manifest with a
/// torn line names a *different* tree than the one that was hashed, and
/// filing a different tree is worse than filing none. The walkers, who can
/// simply hash the file again, read the same manifest forgivingly.
pub(crate) fn entries_of(at: &Path) -> io::Result<Vec<Row>> {
	manifest::read(at, OnBadLine::Fail).map(|(rows, _)| rows)
}

/// The manifest → missing-set filter: one blob per missing hash, first
/// path wins — two equal files are one upload, and content the node
/// already holds stays home.
fn to_send(entries: &[Row], root: &Path, missing: &HashSet<String>) -> Vec<Blob> {
	let mut seen = HashSet::new();
	entries
		.iter()
		.filter_map(|e| e.blake3.as_deref().map(|h| (e, h)))
		.filter(|(_, h)| missing.contains(*h) && seen.insert(*h))
		.map(|(e, h)| Blob {
			hash: h.into(),
			size: e.size,
			path: root.join(&e.path),
		})
		.collect()
}

/// Refusals join the receipt: `refused\t<path>\t<hash>\t<why>`, appended
/// after the local half's lines — every byte that stayed behind, and why.
///
/// Two things it does now that it didn't (D7): the line is built in
/// [`receipt`], so a tab in a filename can't invent a column (R23), and the
/// file is *created* when the local half never wrote one — with the error
/// handed back instead of swallowed at the call site.
///
/// A hash with several names is named by its **first** path (C5) — the one
/// whose bytes the send actually offered.
pub(crate) fn receipt_refusals(
	at: &Path,
	entries: &[Row],
	refused: &[batch::Refusal],
) -> io::Result<()> {
	let rel = manifest::path_of(entries);
	let lines: Vec<String> = refused
		.iter()
		.map(|r| {
			receipt::refused_blob(rel.get(r.hash.as_str()).unwrap_or(&"?"), &r.hash, &r.why)
		})
		.collect();
	receipt::append(at, &lines)
}

/// The run's end, said to the node (`client::batch::end`): the cheap
/// accelerator that lets the box call a finished run `sent` now instead of
/// after its quiet window. Best-effort and silent — a lost end costs time,
/// never truth (the box's lease converges to `stopped`), and a receipt that
/// landed outranks it. One line at each verb's exit that reached its own end.
pub(crate) fn announce_end(cfg: &Config, token: Option<&str>, run: &str) {
	let _ = session::block_on(batch::end(cfg, token, batch::Run::of(run)));
}

/// The receipt converges (`docs/anchor.md` §seam census — "Receipts are
/// bytes"): one immutable blob in the anchor, one tree entry under
/// `hosts/<host>/.receipts/<entry>.txt` pointing at it. Keyed on content
/// and upserted — a re-run with an identical receipt moves nothing, which
/// is the same idempotence the send itself rests on.
///
/// `run` is the stamp its calls carry — the ingest run the receipt
/// belongs to, when there is one — and never a plan: the receipt is not
/// part of what the run set out to send ([`batch::Run::of`]), and the
/// door keeps a run's plan from its first sight.
///
/// `entry` names the receipt in the node's audit trail, and only the
/// caller knows what the receipt is about: the one-shot verbs pass the
/// folder's [`manifest::out_key`] — the root the receipt is about — and
/// the watcher's rolling receipt, which spans every folder, passes its
/// own key (`watch::receipt_key`).
pub(crate) async fn converge_receipt(
	cfg: &Config,
	token: Option<&str>,
	run: batch::Run<'_>,
	entry: &str,
	receipt: &Path,
	machine: &batch::Machine,
) -> Result<(), String> {
	let bytes = fs::read(receipt).map_err(|e| e.to_string())?;
	let size = bytes.len() as u64;
	let hash = blake3::hash(&bytes).to_hex().to_string();
	drop(bytes);
	let missing = batch::have(cfg, token, run, std::slice::from_ref(&hash)).await?;
	if !missing.is_empty() {
		let reply = batch::send_blobs(cfg, token, run, &[Blob {
			hash: hash.clone(),
			size,
			path: receipt.to_path_buf(),
		}])
		.await?;
		if let Some(r) = reply.refused.first() {
			return Err(r.why.clone());
		}
	}
	let mtime = fs::metadata(receipt)
		.map(|md| hashing::mtime_ns(&md))
		.unwrap_or(0);
	batch::tree(cfg, token, run, machine, ".receipts", &[TreeEntry {
		path: format!("{entry}.txt"),
		kind: "file".into(),
		size,
		mtime,
		blake3: Some(hash),
	}])
	.await?;
	Ok(())
}

/// The git rule's native path — the wire side (`docs/anchor.md` §ingest,
/// the rule's named upgrade seam). One shelf per run: it bundles a repo
/// (`git bundle create`, all refs), hands it to progra's one door
/// (`POST /progra/repos/bundle?name=…&remote=…` — create-or-match, then
/// the push), and answers the repo id the receipt records. progra is
/// optional: the first answer the node won't give turns the shelf off for
/// the run, with one warm line — the ladder's old rungs take over, and
/// the ingest never fails over it.
pub(crate) struct RepoShelf {
	cfg: Config,
	token: String,
	rt: tokio::runtime::Runtime,
	/// The node said no once — don't keep asking this run
	dead: Cell<bool>,
	kept: Cell<usize>,
	nth: Cell<u32>,
}

impl RepoShelf {
	pub(crate) fn new(node: String, token: String) -> Self {
		Self {
			cfg: session::progra_config(node),
			token,
			rt: session::runtime(),
			dead: Cell::new(false),
			kept: Cell::new(0),
			nth: Cell::new(0),
		}
	}

	/// How many repos the node took this run
	pub(crate) fn kept(&self) -> usize { self.kept.get() }

	/// One repo, handed off whole. `None` means the ladder's old rungs
	/// should answer — never an error the walk has to care about.
	pub(crate) fn preserve(&self, dir: &Path, facts: &git::Facts) -> Option<String> {
		if self.dead.get() {
			return None;
		}
		let n = self.nth.get();
		self.nth.set(n + 1);
		let bundle = std::env::temp_dir()
			.join(format!("dacru_bundle_{}_{n}.bundle", std::process::id()));
		let bundle_str = bundle.to_string_lossy().into_owned();
		// All refs plus HEAD, so a clone of the saved bundle lands on the
		// same branch this one is on
		if git::run(dir, &["bundle", "create", &bundle_str, "--all", "HEAD"]).is_none() {
			// This repo couldn't be bundled (odd shapes exist — shallow
			// clones, for one); it alone falls back
			fs::remove_file(&bundle).ok();
			return None;
		}
		let size = fs::metadata(&bundle).map(|m| m.len()).unwrap_or(0);
		let name = dir
			.file_name()
			.map(|n| n.to_string_lossy().into_owned())
			.unwrap_or_else(|| "repo".into());
		let mut endpoint = format!("/progra/repos/bundle?name={}", query_escape(&name));
		if let Some(remote) = &facts.remote {
			endpoint.push_str(&format!("&remote={}", query_escape(remote)));
		}
		let uploader = NodeUploader::new(endpoint);
		let posted = self.rt.block_on(uploader.post(
			Some(self.token.clone()),
			self.cfg.target.clone(),
			Upload {
				file: String::new(),
				mime: "application/octet-stream".into(),
				size,
			},
			bundle.clone(),
			mint_op(),
		));
		fs::remove_file(&bundle).ok();
		match posted {
			Posted::Landed { id: Some(id), .. } => {
				self.kept.set(self.kept.get() + 1);
				Some(id)
			},
			Posted::Landed { id: None, .. } => None,
			Posted::Refused(why) | Posted::Unreachable(why) => {
				if !self.dead.get() {
					println!(
						"Your node isn't taking repos right now ({why}) — the receipt \
						 notes them instead."
					);
					self.dead.set(true);
				}
				None
			},
		}
	}
}

#[cfg(test)]
mod tests {
	use std::{
		net::{TcpListener, TcpStream},
		sync::{Arc, Mutex},
		time::Duration,
	};

	use common::test_env::TmpDir;

	use super::*;
	use crate::door::{self, Door};

	fn entry(path: &str, hash: &str, size: u64) -> Row {
		Row {
			path: path.into(),
			kind: "file".into(),
			size,
			mtime: 7,
			blake3: Some(hash.into()),
		}
	}

	/// The Door's script wants `'static` bodies; the hashes are computed.
	/// Leaked, like the Door's own thread — gone with the test process.
	fn leak(s: String) -> &'static str { Box::leak(s.into_boxed_str()) }

	#[test]
	fn the_gate_learns_the_smallest_no_and_holds_the_floor() {
		let gate = SendGate::new();
		assert!(!gate.refuses(u64::MAX), "no floor until the door speaks");
		gate.learn(200);
		assert!(gate.refuses(200) && gate.refuses(u64::MAX));
		assert!(!gate.refuses(199), "under the floor still goes");
		gate.learn(400);
		assert!(!gate.refuses(199), "a bigger no doesn't move the floor");
		gate.learn(150);
		assert!(gate.refuses(150), "a smaller no lowers it");
		assert!(!gate.refuses(149));
	}

	/// A capped *batch*, end to end over a real loopback wire (the oversize
	/// rider of old goes through the sliced door now — the tests below).
	/// The door caps the rider's request mid-run; the batches around it
	/// land, the tree still files, `sent` counts what the node acknowledged
	/// — and the next pass with the same gate refuses the rider up front,
	/// without touching the disk (the file is gone by then: a read would
	/// answer "couldn't read it here", not the door's own why).
	///
	/// Pinned to one request at a time: the scripted door answers in the
	/// order it was written, so which of three overlapping requests gets
	/// the 413 would otherwise be a race. The promise under test is the
	/// gate's, not the wave's — the wave has its own tests below.
	#[test]
	fn a_capped_rider_is_refused_not_fatal_and_never_read_again() {
		let tmp = TmpDir::new("dacru_send", "capped");
		let root = tmp.path().to_owned();
		fs::write(root.join("a.txt"), "aaa").unwrap();
		// Honest at the bound: exactly one request's worth rides the batch
		// lane in a request of its own (one byte more would go sliced). The
		// send holds every file against its manifest size now, so the size
		// must be real — sparse (`set_len`), it costs no disk, and since the
		// wire streams it off disk it never sits in RAM either. The hash is
		// the manifest's name for it; the scripted door never checks.
		fs::File::create(root.join("big.mkv"))
			.and_then(|f| f.set_len(batch::MAX_BYTES))
			.unwrap();
		fs::write(root.join("b.txt"), "bbbbb").unwrap();
		let h = |b: &[u8]| blake3::hash(b).to_hex().to_string();
		let (ha, hb, hc) = (h(b"aaa"), h(b"MOVIE"), h(b"bbbbb"));
		let entries = vec![
			entry("a.txt", &ha, 3),
			entry("big.mkv", &hb, batch::MAX_BYTES),
			entry("b.txt", &hc, 5),
		];
		let door = Door::open(vec![
			(
				200,
				leak(format!(r#"{{"missing":["{ha}","{hb}","{hc}"]}}"#)),
			),
			(200, leak(format!(r#"{{"landed":["{ha}"]}}"#))),
			(413, "<html>entity too large</html>"),
			(200, leak(format!(r#"{{"landed":["{hc}"]}}"#))),
			(200, r#"{"created":3,"updated":0}"#),
		]);
		let rt = tokio::runtime::Runtime::new().unwrap();
		let gate = SendGate::new();
		let stats = rt
			.block_on(send_with(
				&door.config(),
				Some("t"),
				"ingest_t1h69s_test00",
				&root,
				&entries,
				false,
				true,
				&gate,
				batch::MAX_BYTES,
				1,
				&batch::Machine::named("laptop"),
			))
			.unwrap();
		assert_eq!(
			(stats.sent, stats.sent_bytes),
			(2, 8),
			"what the node acknowledged, not the plan"
		);
		assert_eq!(
			stats
				.refused
				.iter()
				.map(|r| (r.hash.as_str(), r.why.as_str()))
				.collect::<Vec<_>>(),
			vec![(hb.as_str(), batch::TOO_BIG)]
		);
		assert_eq!(stats.created, 3, "the tree filed — no path goes nameless");
		assert_eq!(
			door.asked(),
			vec![
				batch::HAVE,
				batch::BLOBS,
				batch::BLOBS,
				batch::BLOBS,
				batch::TREE
			],
			"the batches after the cap still went, and then the tree"
		);

		// Pass 2, same gate: the rider is refused before the disk or the
		// wire — no blobs ask at all, and the why is still the door's
		fs::remove_file(root.join("big.mkv")).unwrap();
		let door = Door::open(vec![
			(200, leak(format!(r#"{{"missing":["{hb}"]}}"#))),
			(200, r#"{"created":0,"updated":3}"#),
		]);
		let stats = rt
			.block_on(send_with(
				&door.config(),
				Some("t"),
				"ingest_t1h69s_test01",
				&root,
				&entries,
				false,
				true,
				&gate,
				batch::MAX_BYTES,
				1,
				&batch::Machine::named("laptop"),
			))
			.unwrap();
		assert_eq!((stats.sent, stats.sent_bytes), (0, 0));
		assert_eq!(
			stats
				.refused
				.iter()
				.map(|r| (r.hash.as_str(), r.why.as_str()))
				.collect::<Vec<_>>(),
			vec![(hb.as_str(), batch::TOO_BIG)],
			"the gate answers before the disk is touched"
		);
		assert_eq!(
			door.asked(),
			vec![batch::HAVE, batch::TREE],
			"no blobs ask for what the door already capped"
		);
	}

	/// The sliced lane end to end over the loopback wire: the plan routes
	/// what's over one request's worth through the sliced door, after the
	/// batches — and `sent=` counts the landing like any other
	/// acknowledgment.
	#[test]
	fn a_big_blob_crosses_in_slices_after_the_batches() {
		let tmp = TmpDir::new("dacru_send", "sliced");
		let root = tmp.path().to_owned();
		fs::write(root.join("a.txt"), "aaa").unwrap();
		fs::write(root.join("big.mkv"), "MOVIE!").unwrap();
		let h = |b: &[u8]| blake3::hash(b).to_hex().to_string();
		let (ha, hb) = (h(b"aaa"), h(b"MOVIE!"));
		// One request's worth is 4 bytes here, so the 6-byte movie is big —
		// two slices — while the note still rides a batch
		let entries = vec![entry("a.txt", &ha, 3), entry("big.mkv", &hb, 6)];
		let door = Door::open(vec![
			(200, leak(format!(r#"{{"missing":["{ha}","{hb}"]}}"#))),
			(200, leak(format!(r#"{{"landed":["{ha}"]}}"#))),
			(200, r#"{"landed":false,"offset":4}"#),
			(200, r#"{"landed":true,"offset":6}"#),
			(200, r#"{"created":2,"updated":0}"#),
		]);
		let rt = tokio::runtime::Runtime::new().unwrap();
		let gate = SendGate::new();
		let stats = rt
			.block_on(send(
				&door.config(),
				Some("t"),
				"ingest_t1h69s_test02",
				&root,
				&entries,
				false,
				true,
				&gate,
				4,
				&batch::Machine::named("laptop"),
			))
			.unwrap();
		assert_eq!(
			(stats.sent, stats.sent_bytes),
			(2, 9),
			"the sliced landing counts like any other"
		);
		assert!(stats.refused.is_empty());
		assert_eq!(
			door.asked(),
			vec![
				batch::HAVE.to_string(),
				batch::BLOBS.to_string(),
				format!("{}/{hb}?size=6&offset=0", batch::BLOB),
				format!("{}/{hb}?size=6&offset=4", batch::BLOB),
				batch::TREE.to_string(),
			],
			"batches first, then the big one slice by slice, then the tree"
		);
	}

	/// The gate guards the batch lane only: a floor that keeps a small blob
	/// home never stands before the sliced door — and a cap on a slice
	/// still refuses that blob and teaches the gate, like any other 413.
	#[test]
	fn the_gate_never_stands_before_the_sliced_door() {
		let tmp = TmpDir::new("dacru_send", "sliced_gate");
		let root = tmp.path().to_owned();
		fs::write(root.join("small.txt"), "aaa").unwrap();
		fs::write(root.join("big.mkv"), "MOVIE!").unwrap();
		let h = |b: &[u8]| blake3::hash(b).to_hex().to_string();
		let (ha, hb) = (h(b"aaa"), h(b"MOVIE!"));
		let entries = vec![entry("small.txt", &ha, 3), entry("big.mkv", &hb, 6)];
		// A floor of 3 from some earlier pass: the 3-byte small (batch lane —
		// it fits a request) stays home, the 6-byte big crosses sliced anyway
		let gate = SendGate::new();
		gate.learn(3);
		let door = Door::open(vec![
			(200, leak(format!(r#"{{"missing":["{ha}","{hb}"]}}"#))),
			(200, r#"{"landed":false,"offset":4}"#),
			(200, r#"{"landed":true,"offset":6}"#),
			(200, r#"{"created":2,"updated":0}"#),
		]);
		let rt = tokio::runtime::Runtime::new().unwrap();
		let stats = rt
			.block_on(send(
				&door.config(),
				Some("t"),
				"ingest_t1h69s_test03",
				&root,
				&entries,
				false,
				true,
				&gate,
				4,
				&batch::Machine::named("laptop"),
			))
			.unwrap();
		assert_eq!(
			(stats.sent, stats.sent_bytes),
			(1, 6),
			"the big one crossed"
		);
		assert_eq!(
			stats
				.refused
				.iter()
				.map(|r| (r.hash.as_str(), r.why.as_str()))
				.collect::<Vec<_>>(),
			vec![(ha.as_str(), batch::TOO_BIG)],
			"the floor kept the small one home, not the big one"
		);
		assert_eq!(
			door.asked(),
			vec![
				batch::HAVE.to_string(),
				format!("{}/{hb}?size=6&offset=0", batch::BLOB),
				format!("{}/{hb}?size=6&offset=4", batch::BLOB),
				batch::TREE.to_string(),
			],
			"no batch ask (the gate answered it), and the sliced door never asked the gate"
		);

		// And the latch: a fresh gate learns from a slice's 413 the same way
		let entries = vec![entry("big.mkv", &hb, 6)];
		let gate = SendGate::new();
		let door = Door::open(vec![
			(200, leak(format!(r#"{{"missing":["{hb}"]}}"#))),
			(413, "<html>entity too large</html>"),
			(200, r#"{"created":0,"updated":1}"#),
		]);
		let stats = rt
			.block_on(send(
				&door.config(),
				Some("t"),
				"ingest_t1h69s_test04",
				&root,
				&entries,
				false,
				true,
				&gate,
				4,
				&batch::Machine::named("laptop"),
			))
			.unwrap();
		assert_eq!((stats.sent, stats.sent_bytes), (0, 0));
		assert_eq!(
			stats
				.refused
				.iter()
				.map(|r| (r.hash.as_str(), r.why.as_str()))
				.collect::<Vec<_>>(),
			vec![(hb.as_str(), batch::TOO_BIG)]
		);
		assert!(gate.refuses(6), "a capped slice teaches the floor");
	}

	/// How busy the door ever got: open right now, and the most it ever
	/// held at once.
	#[derive(Default)]
	struct Busy {
		now: usize,
		most: usize,
	}

	/// A door that answers every batch honestly — the hashes it was handed
	/// come back landed — and remembers how many requests were ever open
	/// at once. One thread per connection, so the overlap it counts is the
	/// client's doing and not its own; the threads outlive the test, like
	/// [`Door`]'s.
	struct BusyDoor {
		port: u16,
		busy: Arc<Mutex<Busy>>,
	}

	impl BusyDoor {
		fn open() -> Self {
			let listener = TcpListener::bind("127.0.0.1:0").expect("a loopback port");
			let port = listener.local_addr().unwrap().port();
			let busy = Arc::new(Mutex::new(Busy::default()));
			let busy_ = busy.clone();
			std::thread::spawn(move || {
				while let Ok((stream, _)) = listener.accept() {
					let busy = busy_.clone();
					std::thread::spawn(move || answer(stream, &busy));
				}
			});
			Self { port, busy }
		}

		/// The most requests it ever had open at the same time
		fn most(&self) -> usize { self.busy.lock().unwrap().most }

		fn config(&self) -> Config { config(format!("http://127.0.0.1:{}", self.port)) }
	}

	/// One request, read whole, then held a beat — long enough that a
	/// second one overlapping it is unmistakable — and answered with every
	/// hash it carried, landed. The count comes down before the answer
	/// goes out, so a client waiting on this reply can't be miscounted as
	/// company.
	///
	/// The framer is [`crate::door`]'s (D15); what's left here is this
	/// door's own decision.
	fn answer(mut stream: TcpStream, busy: &Mutex<Busy>) {
		let Ok(asked) = door::read_request(&mut stream) else {
			return;
		};
		{
			let mut busy = busy.lock().unwrap();
			busy.now += 1;
			busy.most = busy.most.max(busy.now);
		}
		std::thread::sleep(Duration::from_millis(25));
		busy.lock().unwrap().now -= 1;
		// Each part is named for its hash (`client::batch`'s framer)
		let request = String::from_utf8_lossy(&asked.body);
		let landed: Vec<&str> = request
			.match_indices("name=\"")
			.filter_map(|(at, tag)| {
				let rest = &request[at + tag.len()..];
				rest.find('"').map(|end| &rest[..end])
			})
			.collect();
		let body = serde_json::json!({ "landed": landed }).to_string();
		door::answer(&mut stream, 200, body.as_bytes()).ok();
	}

	/// `n` one-blob batches of small notes on disk — the shape the batch
	/// lane sees, without 128MB of fixture to make `batch::split` cut.
	fn notes(root: &Path, n: usize) -> Vec<Vec<Blob>> {
		(0..n)
			.map(|i| {
				let body = format!("note {i}");
				let path = root.join(format!("n{i}.txt"));
				fs::write(&path, &body).unwrap();
				vec![Blob {
					hash: blake3::hash(body.as_bytes()).to_hex().to_string(),
					size: body.len() as u64,
					path,
				}]
			})
			.collect()
	}

	/// One batch lane over a [`BusyDoor`], `at_once` requests deep: the
	/// most the door ever held open, and the books that came of it.
	fn ride(batches: &[Vec<Blob>], at_once: usize) -> (usize, SendStats) {
		let door = BusyDoor::open();
		let rt = tokio::runtime::Runtime::new().unwrap();
		let gate = SendGate::new();
		let mut stats = SendStats::default();
		let mut to_go = ToGo {
			files: batches.iter().map(Vec::len).sum(),
			bytes: batches.iter().flatten().map(|b| b.size).sum(),
			say: false,
		};
		rt.block_on(send_batches(
			&door.config(),
			Some("t"),
			"ingest_t1h69s_test05",
			None,
			batches,
			&gate,
			at_once,
			&mut stats,
			&mut to_go,
		))
		.unwrap();
		assert_eq!(
			(to_go.files, to_go.bytes),
			(0, 0),
			"the countdown reached zero, however the replies came back"
		);
		(door.most(), stats)
	}

	/// The wave is real: with four allowed, the door sees more than one
	/// request open at a time — and never more than four — while the books
	/// come out exactly as they would in lockstep.
	#[test]
	fn the_batches_ride_the_wire_together() {
		let tmp = TmpDir::new("dacru_send", "at_once");
		let batches = notes(tmp.path(), 8);
		let (most, stats) = ride(&batches, 4);
		assert!(most > 1, "the requests overlapped, {most} at once");
		assert!(most <= 4, "...and never more than the wave: {most}");
		assert_eq!(
			(stats.sent, stats.sent_bytes),
			(8, 48),
			"every note landed once, and the bytes follow what landed"
		);
		assert!(stats.refused.is_empty());
	}

	/// The knob at one is the old lockstep, exactly: the door never holds
	/// two at the same time.
	#[test]
	fn the_knob_at_one_keeps_them_in_lockstep() {
		let tmp = TmpDir::new("dacru_send", "lockstep");
		let batches = notes(tmp.path(), 4);
		let (most, stats) = ride(&batches, 1);
		assert_eq!(most, 1, "one request at a time, like before");
		assert_eq!((stats.sent, stats.sent_bytes), (4, 24));
		assert!(stats.refused.is_empty());
	}

	#[test]
	fn only_missing_content_is_sent_and_only_once() {
		let entries = vec![
			entry("a.txt", "aa", 3),
			entry("copy of a.txt", "aa", 3),
			entry("b.txt", "bb", 5),
			entry("deep/c.txt", "cc", 7),
		];
		let missing: HashSet<String> = ["aa", "cc"].into_iter().map(String::from).collect();
		let blobs = to_send(&entries, Path::new("/root"), &missing);
		assert_eq!(
			blobs.iter().map(|b| b.hash.as_str()).collect::<Vec<_>>(),
			vec!["aa", "cc"],
			"one copy per hash, present content stays home"
		);
		assert_eq!(blobs[0].path, Path::new("/root/a.txt"));
		assert_eq!(blobs[1].path, Path::new("/root/deep/c.txt"));
		assert_eq!(blobs[1].size, 7);
	}

	#[test]
	fn refusals_join_the_receipt_with_their_paths() {
		let tmp = TmpDir::new("dacru_send", "refusals");
		let path = tmp.join("receipt.txt");
		fs::write(&path, "total\t0\n").unwrap();
		let entries = vec![entry("pics/x.jpg", "aa", 3)];
		let refused = vec![batch::Refusal {
			hash: "aa".into(),
			why: "too weird".into(),
		}];
		receipt_refusals(&path, &entries, &refused).unwrap();
		assert_eq!(
			fs::read_to_string(&path).unwrap(),
			"total\t0\nrefused\tpics/x.jpg\taa\ttoo weird\n"
		);
	}

	/// D7: the local half may never have written a receipt at all (a kill
	/// between the manifest and the receipt), and a refusal nobody can
	/// write down is the one thing a receipt exists to prevent. So the
	/// append creates the file, and the error — when there is one — comes
	/// back instead of being `.ok()`'d at the call site.
	#[test]
	fn refusals_are_written_even_with_no_receipt_yet_and_never_swallowed() {
		let tmp = TmpDir::new("dacru_send", "refusals_create");
		let entries = vec![entry("pics/x.jpg", "aa", 3)];
		let refused = vec![batch::Refusal {
			hash: "aa".into(),
			why: "too weird".into(),
		}];
		let fresh = tmp.join("receipt.txt");
		receipt_refusals(&fresh, &entries, &refused).unwrap();
		assert_eq!(
			fs::read_to_string(&fresh).unwrap(),
			"refused\tpics/x.jpg\taa\ttoo weird\n",
			"it created the receipt rather than losing the refusal"
		);
		// A path that can't be a file is an error the caller gets to see
		assert!(
			receipt_refusals(tmp.path(), &entries, &refused).is_err(),
			"a receipt that can't be written is not a silent success"
		);
		// Nothing refused, nothing to write — and no file invented for it
		let untouched = tmp.join("nothing.txt");
		receipt_refusals(&untouched, &entries, &[]).unwrap();
		assert!(!untouched.exists());
	}

	/// C5: two names for the same bytes, and the refusal names the
	/// **first** — the one whose bytes the send actually offered
	/// ([`to_send`] keeps the first sighting too). It used to name the last,
	/// so a receipt could point at a file the wire never touched.
	#[test]
	fn a_refusal_names_the_first_path_that_carries_the_bytes() {
		let tmp = TmpDir::new("dacru_send", "first_path");
		let path = tmp.join("receipt.txt");
		let entries = vec![
			entry("pics/a.jpg", "aa", 3),
			entry("backup/pics/a.jpg", "aa", 3),
		];
		receipt_refusals(&path, &entries, &[batch::Refusal {
			hash: "aa".into(),
			why: batch::TOO_BIG.into(),
		}])
		.unwrap();
		let text = fs::read_to_string(&path).unwrap();
		assert!(
			text.starts_with("refused\tpics/a.jpg\taa\t"),
			"the first path, which is the one that was offered: {text}"
		);
	}

	/// The receipt converges too (`docs/anchor.md` §seam census): its bytes
	/// land as one blob and one tree entry under
	/// `hosts/<host>/.receipts/<entry>.txt`. Its first test — and it pins
	/// the two things a re-run rests on: the blob is asked about before it
	/// is sent, and the entry is named by the caller's key (for a one-shot,
	/// the root's), never by the receipt file's own name.
	#[test]
	fn the_receipt_converges_as_one_blob_and_one_tree_entry() {
		let tmp = TmpDir::new("dacru_send", "converge");
		let root = tmp.join("pics");
		fs::create_dir_all(&root).unwrap();
		let at = tmp.join("receipt.txt");
		fs::write(&at, "total\t7\n").unwrap();
		let key = manifest::out_key(&root);
		let hash = blake3::hash(b"total\t7\n").to_hex().to_string();
		let door = Door::open(vec![
			(200, leak(format!(r#"{{"missing":["{hash}"]}}"#))),
			(200, leak(format!(r#"{{"landed":["{hash}"]}}"#))),
			(200, r#"{"created":1,"updated":0}"#),
		]);
		let rt = tokio::runtime::Runtime::new().unwrap();
		rt.block_on(converge_receipt(
			&door.config(),
			Some("t"),
			batch::Run::of("ingest_t1h69s_test06"),
			&key,
			&at,
			&batch::Machine::named("laptop"),
		))
		.unwrap();
		assert_eq!(door.asked(), vec![batch::HAVE, batch::BLOBS, batch::TREE]);
		// The tree call files it where the mount browses receipts, under the
		// key the caller named — the run's stamp rides the same call
		let tree = door
			.asked_bodies()
			.into_iter()
			.find(|(path, _)| path == batch::TREE)
			.expect("the tree leg went");
		let body: serde_json::Value = serde_json::from_slice(&tree.1).unwrap();
		assert_eq!(body["root"], ".receipts");
		assert_eq!(body["entries"][0]["path"], format!("{key}.txt"));

		// The second run: the node already holds those bytes, so only the
		// upsert goes — which is the idempotence the whole lane rests on
		let door = Door::open(vec![
			(200, r#"{"missing":[]}"#),
			(200, r#"{"created":0,"updated":1}"#),
		]);
		rt.block_on(converge_receipt(
			&door.config(),
			Some("t"),
			batch::Run::of("ingest_t1h69s_test07"),
			&key,
			&at,
			&batch::Machine::named("laptop"),
		))
		.unwrap();
		assert_eq!(
			door.asked(),
			vec![batch::HAVE, batch::TREE],
			"nothing re-crossed for a receipt the node already had"
		);

		// A receipt that isn't there is an error, not a silent nothing
		assert!(
			rt.block_on(converge_receipt(
				&door.config(),
				Some("t"),
				batch::Run::default(),
				&key,
				&tmp.join("gone.txt"),
				&batch::Machine::named("laptop"),
			))
			.is_err()
		);
	}
}
