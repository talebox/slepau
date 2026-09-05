//! The wire half of `dacru ingest` — have, blobs, tree
//! (`docs/anchor.md` §ingest, M1).
//!
//! Correctness is idempotence, never bookkeeping: every step keys on
//! content or upserts, so a kill -9 anywhere is answered by running
//! again — the have-protocol skips whatever already landed. The verbs
//! ride the client core (`client::batch`); nothing here speaks HTTP
//! itself, because anything the core can't express dacru must not do.
//!
//! Every run has an id (`client::batch::run_id`, `ingest_<ts>_<rand>`):
//! minted once per `ingest`, `adopt` or `watch` cycle, stamped on every
//! call of it, and named in the closing line (the watcher's rolling
//! receipt) — so a night's ingest can be matched to the group the
//! librarian makes of it (`docs/lanli.md`). It stays out of `receipt.txt`
//! on purpose: that file converges to one blob, and a re-run must move
//! nothing.

use std::{
	cell::Cell,
	collections::{HashMap, HashSet},
	fs,
	io::{self, BufRead, Write},
	path::Path,
};

use client::{
	batch::{self, Blob, TreeEntry},
	conn::{Config, NodeUploader, Posted, Uploader},
	hosts::query_escape,
	proto::mint_op,
	upload::Upload,
};

use crate::ingest::{Entry, GitFacts, Outcome, fmt_bytes, fmt_count};

/// A media-door config: same node, no stream — these are plain POSTs.
pub(crate) fn config(node: String) -> Config {
	Config {
		node,
		stream: "/media/stream".into(),
		brotli: false,
		primary: false,
		pocket: None,
	}
}

/// What one send did — the numbers adopt's ceremony and the watcher's
/// receipt both read.
pub(crate) struct SendStats {
	/// Blobs that actually crossed the wire this run
	pub(crate) sent: usize,
	pub(crate) sent_bytes: u64,
	/// Tree entries the upsert created (a re-run files zero — idempotence)
	pub(crate) created: u64,
	pub(crate) refused: Vec<batch::Refusal>,
}

/// Sends what the local half wrote: the missing content, then the tree.
/// One warm line per phase; refusals land in the receipt and the exit.
pub fn run(data: &Path, root: &Path, out: &Outcome, token: &str) -> i32 {
	let entries = match entries_of(&out.manifest) {
		Ok(v) => v,
		Err(err) => {
			eprintln!("Couldn't read the manifest back: {err}");
			return 1;
		},
	};
	let cfg = config(crate::node_url(data, None));
	let run = batch::run_id();
	let rt = tokio::runtime::Runtime::new().expect("a tokio runtime");
	match rt.block_on(send(&cfg, Some(token), &run, root, &entries, true)) {
		Ok(stats) => {
			if !stats.refused.is_empty() {
				receipt_refusals(&out.receipt, &entries, &stats.refused).ok();
			}
			// The receipt converges too (docs/anchor.md §seam census): its
			// final bytes — refusals and all — land as one immutable blob,
			// filed under `hosts/<host>/.receipts/` so the audit trail is
			// browsable through the mount. Best-effort: the files are safe
			// either way, and a re-run converges it then.
			if let Err(why) = rt.block_on(converge_receipt(
				&cfg,
				Some(token),
				Some(&run),
				root,
				&out.receipt,
			)) {
				eprintln!(
					"Couldn't file the receipt on your node ({why}) — it's still at {}.",
					out.receipt.display()
				);
			}
			if stats.refused.is_empty() {
				println!(
					"All done — everything's on your node. Receipt: {} (run {run})",
					out.receipt.display()
				);
				0
			} else {
				eprintln!(
					"Done, but your node refused {} — see the receipt: {} (run {run})",
					fmt_count(stats.refused.len()),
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
/// business. `run` is this run's id, stamped on every call; `progress`
/// gates the warm lines: the watcher runs this quietly, many times a day.
pub(crate) async fn send(
	cfg: &Config,
	token: Option<&str>,
	run: &str,
	root: &Path,
	entries: &[Entry],
	progress: bool,
) -> Result<SendStats, String> {
	let mut stats = SendStats {
		sent: 0,
		sent_bytes: 0,
		created: 0,
		refused: Vec::new(),
	};
	if entries.is_empty() {
		return Ok(stats);
	}

	if progress {
		println!("Checking what your node already has...");
	}
	let mut seen = HashSet::new();
	let unique: Vec<String> = entries
		.iter()
		.filter_map(|e| e.blake3.as_deref())
		.filter(|h| seen.insert(*h))
		.map(String::from)
		.collect();
	let missing: HashSet<String> = batch::have(cfg, token, Some(run), &unique)
		.await?
		.into_iter()
		.collect();

	let blobs = to_send(entries, root, &missing);
	if blobs.is_empty() {
		if progress {
			println!("Your node already has every file.");
		}
	} else {
		let already = unique.len() - blobs.len();
		let mut files_left = blobs.len();
		let mut bytes_left: u64 = blobs.iter().map(|b| b.size).sum();
		stats.sent = files_left;
		stats.sent_bytes = bytes_left;
		if progress {
			match already {
				0 => println!(
					"Sending {} files, {}...",
					fmt_count(files_left),
					fmt_bytes(bytes_left)
				),
				n => println!(
					"Sending {} files, {} — {} already there...",
					fmt_count(files_left),
					fmt_bytes(bytes_left),
					fmt_count(n)
				),
			}
		}
		let batches = batch::split(blobs);
		let many = batches.len() > 1;
		for blobs in &batches {
			let reply = batch::send_blobs(cfg, token, Some(run), blobs).await?;
			// The contract: every hash lands or is refused. One that got
			// neither answer surfaces — never assumed landed.
			for hash in batch::unaccounted(blobs, &reply) {
				stats.refused.push(batch::Refusal {
					hash,
					why: "your node never answered for this one".into(),
				});
			}
			stats.refused.extend(reply.refused);
			files_left -= blobs.len();
			bytes_left -= blobs.iter().map(|b| b.size).sum::<u64>();
			if progress && many && files_left > 0 {
				println!(
					"{} files, {} to go...",
					fmt_count(files_left),
					fmt_bytes(bytes_left)
				);
			}
		}
	}

	if progress {
		println!("Filing {} paths...", fmt_count(entries.len()));
	}
	let tree: Vec<TreeEntry> = entries
		.iter()
		.map(|e| TreeEntry {
			path: e.path.clone(),
			kind: e.kind.clone(),
			size: e.size,
			mtime: e.mtime,
			blake3: e.blake3.clone(),
		})
		.collect();
	let (created, _) = batch::tree(
		cfg,
		token,
		Some(run),
		&hostname(),
		&root.to_string_lossy(),
		&tree,
	)
	.await?;
	stats.created = created;
	// Say what the upsert did — a re-run filing nothing new is the
	// idempotence the resume story rests on, so it's worth a line.
	if progress {
		match created {
			0 => println!(
				"Filed {} paths — all already there.",
				fmt_count(entries.len())
			),
			n => println!(
				"Filed {} paths — {} new.",
				fmt_count(entries.len()),
				fmt_count(n as usize)
			),
		}
	}
	Ok(stats)
}

/// Reads the manifest back — the send trusts the file, not memory, so a
/// resume after a kill and a fresh run walk the same road.
pub(crate) fn entries_of(manifest: &Path) -> io::Result<Vec<Entry>> {
	io::BufReader::new(fs::File::open(manifest)?)
		.lines()
		.map(|l| l.and_then(|l| serde_json::from_str::<Entry>(&l).map_err(io::Error::other)))
		.collect()
}

/// The manifest → missing-set filter: one blob per missing hash, first
/// path wins — two equal files are one upload, and content the node
/// already holds stays home.
fn to_send(entries: &[Entry], root: &Path, missing: &HashSet<String>) -> Vec<Blob> {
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
pub(crate) fn receipt_refusals(
	receipt: &Path,
	entries: &[Entry],
	refused: &[batch::Refusal],
) -> io::Result<()> {
	let rel: HashMap<&str, &str> = entries
		.iter()
		.filter_map(|e| e.blake3.as_deref().map(|h| (h, e.path.as_str())))
		.collect();
	let mut w = fs::OpenOptions::new().append(true).open(receipt)?;
	for r in refused {
		writeln!(
			w,
			"refused\t{}\t{}\t{}",
			rel.get(r.hash.as_str()).unwrap_or(&"?"),
			r.hash,
			r.why
		)?;
	}
	Ok(())
}

/// The receipt converges (`docs/anchor.md` §seam census — "Receipts are
/// bytes"): one immutable blob in the anchor, one tree entry under
/// `hosts/<host>/.receipts/<root-key>.txt` pointing at it. Keyed on
/// content and upserted — a re-run with an identical receipt moves
/// nothing, which is the same idempotence the send itself rests on.
pub(crate) async fn converge_receipt(
	cfg: &Config,
	token: Option<&str>,
	run: Option<&str>,
	root: &Path,
	receipt: &Path,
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
		.map(|md| crate::ingest::mtime_ns(&md))
		.unwrap_or(0);
	batch::tree(cfg, token, run, &hostname(), ".receipts", &[TreeEntry {
		path: format!("{}.txt", crate::ingest::out_key(root)),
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
			cfg: Config {
				node,
				stream: "/progra/stream".into(),
				brotli: false,
				primary: false,
				pocket: None,
			},
			token,
			rt: tokio::runtime::Runtime::new().expect("a tokio runtime"),
			dead: Cell::new(false),
			kept: Cell::new(0),
			nth: Cell::new(0),
		}
	}

	/// How many repos the node took this run
	pub(crate) fn kept(&self) -> usize { self.kept.get() }

	/// One repo, handed off whole. `None` means the ladder's old rungs
	/// should answer — never an error the walk has to care about.
	pub(crate) fn preserve(&self, dir: &Path, facts: &GitFacts) -> Option<String> {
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
		if crate::ingest::git(dir, &["bundle", "create", &bundle_str, "--all", "HEAD"])
			.is_none()
		{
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
		let uploader = NodeUploader::new(self.cfg.clone(), endpoint);
		let posted = self.rt.block_on(uploader.post(
			Some(self.token.clone()),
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

/// This machine's name — the `hosts/<host>/…` key
pub(crate) fn hostname() -> String {
	let mut buf = [0u8; 256];
	let ok = unsafe { libc::gethostname(buf.as_mut_ptr().cast(), buf.len()) } == 0;
	let end = buf.iter().position(|&b| b == 0).unwrap_or(0);
	if ok && end > 0 {
		String::from_utf8_lossy(&buf[..end]).into_owned()
	} else {
		"unknown".into()
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn entry(path: &str, hash: &str, size: u64) -> Entry {
		Entry {
			path: path.into(),
			kind: "file".into(),
			size,
			mtime: 7,
			blake3: Some(hash.into()),
		}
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
		let path =
			std::env::temp_dir().join(format!("dacru_send_receipt_{}", std::process::id()));
		fs::write(&path, "total\t0\n").unwrap();
		let entries = vec![entry("pics/x.jpg", "aa", 3)];
		let refused = vec![batch::Refusal {
			hash: "aa".into(),
			why: "too weird".into(),
		}];
		receipt_refusals(&path, &entries, &refused).unwrap();
		let text = fs::read_to_string(&path).unwrap();
		fs::remove_file(&path).ok();
		assert_eq!(text, "total\t0\nrefused\tpics/x.jpg\taa\ttoo weird\n");
	}
}
