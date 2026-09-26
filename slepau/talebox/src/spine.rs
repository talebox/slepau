//! **`talebox spine <service> …`** — the inspection door for a stopped box.
//!
//! db.json was the inspection interface: anyone with the disk could read
//! it. The spine (redb) took that away; these verbs give it back, and
//! `config` is the sanctioned knob (docs/persistence.md, law 4 and "The
//! CLI door").
//!
//! ```text
//! talebox spine auth ls                    tables + row counts
//! talebox spine auth cat john12            one record, greppable JSON
//! talebox spine auth oplog 50              the newest 50 entries, oldest first
//! talebox spine auth export                break-glass plaintext dump
//! talebox spine auth verify                counts + cursor vs the pool's newest head
//! talebox spine auth compact               reclaim redb's never-shrinking file
//! talebox spine auth config                every policy row
//! talebox spine auth config max_age 3600   turn one; --unset for the code default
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
	spine::{Schema, Spine, config, seal},
};
use serde_json::Value;

#[derive(Args, Clone, Debug)]
pub struct SpineArgs {
	/// Whose spine: auth, chunk, kurji or zarci.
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
	/// The policy rows — the knobs. No key lists them all; a key reads
	/// one; a key and a value sets it; --unset takes it back to the code
	/// default.
	Config {
		key: Option<String>,
		/// JSON (`3600`, `{"media_limit":1000}`); a bare word is a string.
		value: Option<String>,
		/// Back to the code default.
		#[arg(long, conflicts_with = "value")]
		unset: bool,
	},
}

/// The service-name → schema dispatch. Each arm hands [`verb`] the
/// service's own spine path — kurji's takes no conf, the others resolve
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
		"kurji" => {
			verb::<kurji::db::spine::KurjiSchema>(&kurji::db::spine::path(), args.verb)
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
			"No spine for '{other}' — auth, chunk, kurji or zarci."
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
		Verb::Config { key, value, unset } => knob::<S>(path, key, value, unset),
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

/// The knob (docs/persistence.md, law 4): every policy row, one row, set
/// one, or drop one back to the code default. The core's own rows —
/// `initialized`, `oplog_next_seq`, `checkpoints` — list but never turn:
/// bookkeeping isn't a knob.
///
/// The CLI doesn't know a key's type; the service does. A value it can't
/// read is, to it, the default — so `max_age` wants a number, and the
/// service's `spine.rs` says what each key wants.
fn knob<S: Schema>(
	path: &Path,
	key: Option<String>,
	value: Option<String>,
	unset: bool,
) -> Result<(), String> {
	let spine = open::<S>(path)?;
	let Some(key) = key else {
		for (key, value) in spine.config_ls()? {
			println!("{key}\t{value}");
		}
		return Ok(());
	};
	if (unset || value.is_some()) && config::is_reserved(&key) {
		return Err(format!(
			"'{key}' is {}'s own bookkeeping, not a knob.",
			S::SERVICE
		));
	}
	if unset {
		match spine.config_del(&[&key])? {
			true => println!("{key}: back to the default."),
			false => println!("{key} was already the default."),
		}
		return Ok(());
	}
	match value {
		Some(text) => {
			// JSON when it parses; a bare word is the string it looks like
			let value = serde_json::from_str::<Value>(&text).unwrap_or(Value::String(text));
			spine.config_put(&key, &value)?;
			println!("{key}\t{value}");
			Ok(())
		},
		None => match spine.config_get::<Value>(&key) {
			Some(value) => {
				println!("{value}");
				Ok(())
			},
			None => Err(format!(
				"{} holds no '{key}' — it's on the default.",
				S::SERVICE
			)),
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
		// `common::spine::BOX_IS_RUNNING`, which `Spine::open` produces off
		// redb's *type*. This used to grep `"already open"` out of redb's own
		// message — a sentence a patch release could reword, after which this
		// silently became "Couldn't open …" and stopped telling anyone what
		// to do.
		if e == common::spine::BOX_IS_RUNNING {
			e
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
		assert!(err.contains("auth, chunk, kurji or zarci"), "{err}");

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

	/// **The clean cut, at the CLI** (docs/persistence.md, law 4): the verb
	/// still writes the row it is given — the core's bookkeeping refused — but
	/// the policy moved to `knobs.json`: a `max_age` row on the spine is not
	/// what the box boots on, and `--unset` takes the row away.
	#[test]
	fn config_writes_a_row_and_a_stale_one_is_not_the_knob() {
		use auth::db::spine::{AuthSchema, Spine as AuthSpine, adopt, load};
		let dir = common::test_env::TmpDir::new("talebox_spine", "config");
		let path = dir.join("auth.spine.redb");
		let mut db = auth::db::DBAuth::default();
		adopt(&mut db, AuthSpine::open(&path).unwrap());
		drop(db);

		let set = |key: &str, value: &str| {
			verb::<AuthSchema>(&path, Verb::Config {
				key: Some(key.into()),
				value: Some(value.into()),
				unset: false,
			})
		};
		set("max_age", "3600").unwrap();
		let spine = AuthSpine::open(&path).unwrap();
		assert_eq!(
			spine.config_get::<usize>("max_age"),
			Some(3600),
			"the CLI wrote the row it was given"
		);
		let db = load(spine);
		assert_eq!(
			db.max_age,
			auth::db::MAX_AGE_DEFAULT,
			"and the box boots on knobs.json, not on the row"
		);
		drop(db);

		let err = set("initialized", "false").unwrap_err();
		assert!(err.contains("bookkeeping"), "{err}");

		verb::<AuthSchema>(&path, Verb::Config {
			key: Some("max_age".into()),
			value: None,
			unset: true,
		})
		.unwrap();
		let spine = AuthSpine::open(&path).unwrap();
		assert_eq!(
			spine.config_get::<usize>("max_age"),
			None,
			"--unset takes the row away"
		);
		let db = load(spine);
		assert_eq!(
			db.max_age,
			auth::db::MAX_AGE_DEFAULT,
			"and the box stays on the code default"
		);
	}

	#[test]
	fn sizes_read_like_a_human_says_them() {
		assert_eq!(human(512), "512 B");
		assert_eq!(human(2048), "2.0 KB");
		assert_eq!(human(1_300_000), "1.2 MB");
	}
}
