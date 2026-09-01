//! **`talebox spine <service> …`** — the inspection door for a stopped box.
//!
//! db.json was the inspection interface: anyone with the disk could read
//! it. The spine (redb) took that away; these six verbs give it back, and
//! they are the sanctioned config surface (docs/persistence.md, "The CLI
//! door").
//!
//! ```text
//! talebox spine auth ls              tables + row counts
//! talebox spine auth cat john12      one record, greppable JSON
//! talebox spine auth oplog 50        the newest 50 entries, oldest first
//! talebox spine auth export          break-glass plaintext dump
//! talebox spine auth verify          counts + cursor vs the pool's newest head
//! talebox spine auth compact         reclaim redb's never-shrinking file
//! ```
//!
//! **Stopped-box mode only.** redb holds its file exclusively, so a
//! running box wins the lock and every verb answers with one line: stop
//! it first. The running-box door (the same verbs over localhost with
//! admin auth) is persistence.md's other half, not built yet — that
//! refusal is the interface for now.
//!
//! Synchronous, like `status` and `doc`: a stopped box's file wants no
//! runtime spun up over it. Dispatch is one match from a service name to
//! the generic [`verb`] — the point of [`Schema`] being a trait. Paths
//! come from each service's own `spine::path` under `node_env()`
//! (`main.rs` sets it), never guessed from the cwd.

use std::{
	collections::BTreeMap,
	fs,
	path::{Path, PathBuf},
};

use clap::{Args, Subcommand};
use common::{
	conf::Conf,
	spine::{Schema, Spine, seal},
};

#[derive(Args, Clone, Debug)]
pub struct SpineArgs {
	/// Whose spine: auth, chunk, media or zarci.
	pub service: String,
	#[command(subcommand)]
	pub verb: Verb,
}

#[derive(Subcommand, Clone, Debug)]
pub enum Verb {
	/// Every table and its row count.
	Ls,
	/// One record, as greppable JSON. Exits 1 when the id isn't held.
	Cat { id: String },
	/// The newest entries, oldest first, one JSON line each.
	Oplog {
		/// How many (default 20).
		n: Option<usize>,
	},
	/// The whole spine as plaintext JSON — the break-glass dump.
	Export {
		/// Write here instead of stdout.
		out: Option<PathBuf>,
	},
	/// Counts and op-log cursor vs the pool's newest head. Exits 1 when
	/// they disagree.
	Verify,
	/// Reclaim the file's free space — redb never shrinks on its own.
	Compact,
}

/// The service-name → schema dispatch. Each arm hands [`verb`] the
/// service's own spine path — media's takes no conf, the others resolve
/// beside their `DB_PATH`.
pub fn run(args: SpineArgs) -> Result<(), String> {
	match args.service.as_str() {
		"auth" => verb::<auth::db::spine::AuthSchema>(
			&auth::db::spine::path(Conf::of("auth")),
			args.verb,
		),
		"chunk" => verb::<chunk::db::spine::ChunkSchema>(
			&chunk::db::spine::path(Conf::of("chunk")),
			args.verb,
		),
		"media" => {
			verb::<media::db::spine::MediaSchema>(&media::db::spine::path(), args.verb)
		},
		#[cfg(feature = "zarci")]
		"zarci" => verb::<zarci::store::spine::ZarciSchema>(
			&zarci::store::spine::path(Conf::of("zarci")),
			args.verb,
		),
		#[cfg(not(feature = "zarci"))]
		"zarci" => {
			Err("This build doesn't carry zarci — rebuild with --features zarci.".into())
		},
		other => Err(format!(
			"No spine for '{other}' — auth, chunk, media or zarci."
		)),
	}
}

/// One verb against one schema's file.
fn verb<S: Schema>(path: &Path, verb: Verb) -> Result<(), String> {
	match verb {
		Verb::Ls => {
			for (table, rows) in open::<S>(path)?.ls()? {
				println!("{table}\t{rows}");
			}
			Ok(())
		},
		Verb::Cat { id } => match open::<S>(path)?.cat(&id)? {
			Some(record) => {
				let text = serde_json::to_string_pretty(&record).map_err(|e| e.to_string())?;
				println!("{text}");
				Ok(())
			},
			None => Err(format!("{} holds no record '{id}'.", S::SERVICE)),
		},
		Verb::Oplog { n } => {
			for entry in open::<S>(path)?.oplog_tail(n.unwrap_or(20)) {
				println!(
					"{}",
					serde_json::to_string(&entry).map_err(|e| e.to_string())?
				);
			}
			Ok(())
		},
		Verb::Export { out } => {
			let data = open::<S>(path)?.export()?;
			let text = serde_json::to_string_pretty(&data).map_err(|e| e.to_string())?;
			eprintln!(
				"Careful — this is everything {} knows, in the clear.",
				S::SERVICE
			);
			match out {
				Some(out) => {
					fs::write(&out, text).map_err(|e| format!("Writing {}: {e}", out.display()))?;
					eprintln!("Wrote {}.", out.display());
				},
				None => println!("{text}"),
			}
			Ok(())
		},
		Verb::Verify => verify::<S>(path),
		Verb::Compact => {
			let before = size(path);
			let mut spine = open::<S>(path)?;
			let shrank = spine.compact()?;
			drop(spine);
			match shrank {
				true => println!("Compacted: {} → {}.", human(before), human(size(path))),
				false => println!("Nothing to reclaim ({}).", human(before)),
			}
			Ok(())
		},
	}
}

/// The stopped spine vs the pool's newest verified head: the op-log
/// cursor, then each state table's row count. The head's counts come from
/// folding its Data into a scratch spine — ops that rode past its
/// checkpoint aren't replayed (only the service can), so when any ride,
/// its counts are the checkpoint's and the cursor is the verdict.
fn verify<S: Schema>(path: &Path) -> Result<(), String> {
	let spine = open::<S>(path)?;
	let counts: BTreeMap<String, u64> = spine.ls()?.into_iter().collect();
	let end = spine.oplog_end();
	drop(spine);

	let dataset = Conf::of(S::SERVICE).pool_dataset.clone();
	let pool = pool::cli::PoolArgs::default()
		.open()
		.map_err(|e| format!("Couldn't open the pool: {e}"))?;
	let head = pool
		.latest_head(&dataset)
		.map_err(|e| format!("Couldn't read '{dataset}''s heads: {e}"))?
		.ok_or(format!("The pool holds no head for '{dataset}' yet."))?;
	let sealed = head.head.seq;
	let plain = pool
		.restore_head(&head)
		.map_err(|e| format!("Couldn't restore '{dataset}' seq {sealed}: {e}"))?;
	let (data, ops, head_end) = seal::from_pool_head_with_end::<S>(&plain)?;
	let head_counts = scratch_counts::<S>(&data)?;

	println!(
		"{} here vs the pool's newest head ('{dataset}', sealed seq {sealed}):",
		S::SERVICE
	);
	let mut agrees = true;
	match head_end {
		Some(h) if h == end => println!("  op-log: ends at {end} on both sides — agree"),
		Some(h) => {
			println!("  op-log: ends at {end} here, {h} in the head — DIFFER");
			agrees = false;
		},
		None => println!("  op-log: ends at {end} here; a plain head carries no cursor"),
	}
	if !ops.is_empty() {
		println!(
			"  ({} op(s) ride the head past its checkpoint, so its counts below are the \
			 checkpoint's)",
			ops.len()
		);
	}
	for table in S::tables() {
		let here = counts.get(*table).copied().unwrap_or(0);
		let there = head_counts.get(*table).copied().unwrap_or(0);
		if here == there {
			println!("  {table}: {here} row(s) on both sides — agree");
		} else {
			println!("  {table}: {here} here, {there} in the head — DIFFER");
			// Riding ops explain a count drift; a stale cursor never has one
			agrees &= !ops.is_empty();
		}
	}
	match agrees {
		true => {
			println!("Everything agrees.");
			Ok(())
		},
		false => Err("They disagree — see above.".into()),
	}
}

/// The head Data's row counts, the trait-shaped way: imported into a
/// scratch spine (`S::import` verifies counts itself), read back, deleted.
fn scratch_counts<S: Schema>(data: &S::Data) -> Result<BTreeMap<String, u64>, String> {
	let dir =
		std::env::temp_dir().join(format!("talebox_spine_verify_{}", std::process::id()));
	fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
	let counts = (|| {
		let spine = Spine::<S>::open(&dir.join("head.redb"))?;
		spine.import(data)?;
		Ok(spine.ls()?.into_iter().collect())
	})();
	fs::remove_dir_all(&dir).ok();
	counts
}

/// The file, directly — redb's exclusive lock means a running box wins,
/// and that one-line refusal is the running-box interface for now.
fn open<S: Schema>(path: &Path) -> Result<Spine<S>, String> {
	if !path.is_file() {
		return Err(format!(
			"No spine for {} at {} yet.",
			S::SERVICE,
			path.display()
		));
	}
	Spine::open(path).map_err(|e| {
		// redb's `DatabaseError::DatabaseAlreadyOpen`, by its one wording
		if e.contains("already open") {
			"The box is running — stop it first, it holds the spine.".into()
		} else {
			format!("Couldn't open {}: {e}", path.display())
		}
	})
}

fn size(path: &Path) -> u64 { fs::metadata(path).map(|m| m.len()).unwrap_or(0) }

/// `1234567` → `1.2 MB` — for compact's before/after line.
fn human(bytes: u64) -> String {
	const UNITS: [&str; 4] = ["B", "KB", "MB", "GB"];
	let mut value = bytes as f64;
	let mut unit = 0;
	while value >= 1024.0 && unit < UNITS.len() - 1 {
		value /= 1024.0;
		unit += 1;
	}
	match unit {
		0 => format!("{bytes} B"),
		_ => format!("{value:.1} {}", UNITS[unit]),
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	/// The dispatch's refusals — the arms that never touch a file or the
	/// process env. The real verbs run end-to-end in `tests/it/cli.rs`.
	#[test]
	fn the_dispatch_knows_its_services() {
		let err = run(SpineArgs {
			service: "chnuk".into(),
			verb: Verb::Ls,
		})
		.unwrap_err();
		assert!(err.contains("auth, chunk, media or zarci"), "{err}");

		#[cfg(not(feature = "zarci"))]
		{
			let err = run(SpineArgs {
				service: "zarci".into(),
				verb: Verb::Ls,
			})
			.unwrap_err();
			assert!(err.contains("--features zarci"), "{err}");
		}
	}

	#[test]
	fn sizes_read_like_a_human_says_them() {
		assert_eq!(human(512), "512 B");
		assert_eq!(human(2048), "2.0 KB");
		assert_eq!(human(1_300_000), "1.2 MB");
	}
}
