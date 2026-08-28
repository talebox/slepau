//! **`talebox status`** — is my replica current?
//!
//! ```text
//! talebox status          the merged federation view, as a block
//! talebox status --json   …as JSON, for a test lane that would rather assert
//! ```
//!
//! One question, one answer, one wording. The merge itself is
//! [`vreji::fed::status`] and the wording is that type's `Display`, which
//! the safety screen folds its federation columns out of as well — so the
//! command and the screen cannot end up disagreeing about what "current"
//! means. Nothing is computed here.
//!
//! Synchronous, like `talebox doc`: reading a sonnerie database is a folder
//! of files, and `main.rs` builds tokio for the serve path only.
//!
//! One entry point, [`run`], taking the flags clap parsed. There was
//! briefly a second, argument-less one for a unit `Cmd::Status` variant
//! that could not reach `--json` at all; two entry points where one will do
//! is how a flag ends up mounted on one of them and not the other.

use std::path::PathBuf;

use clap::Args;

#[derive(Args, Clone, Debug, Default)]
pub struct StatusArgs {
	/// Print the merged view as JSON. The same fields, unrounded: what a
	/// test lane asserts on instead of parsing a table.
	#[arg(long)]
	pub json: bool,
	/// Where this box's activity log lives (default: $DB_PATH_LOG).
	#[arg(long, value_name = "DIR")]
	pub log: Option<PathBuf>,
}

/// The merged view, printed the way the flags asked for it.
pub fn run(args: StatusArgs) -> Result<(), Box<dyn std::error::Error>> {
	let dir = log_dir(args.log);
	// sonnerie opens `<dir>/main` and nothing else will do, so this is the
	// question "has this box ever written a record", asked before
	// `common::sonnerie::db()` can answer it by panicking.
	if !dir.join("main").is_file() {
		println!(
			"No activity log at {:?} yet, so there is nothing to merge.\n\
			 `talebox status` reads the fed/* records a node writes while it runs; \
			 a box that has not served yet has none. That is not a fault.",
			dir
		);
		return Ok(());
	}
	// `common::sonnerie::db()` reads `DB_PATH_LOG` through a `lazy_static`,
	// and nothing in this process has touched it yet. Set it, because first
	// boot moves the data dir's paths into the environment *in-process*: a
	// fresh shell would otherwise look wherever the repo's default points
	// and report a busy federation as a box with no records — a wrong
	// answer, which is worse than an error. Same trap `doc::resolve` names.
	// Still single-threaded here: the CLI hasn't spawned anything yet.
	unsafe { std::env::set_var("DB_PATH_LOG", &dir) };

	let status = vreji::fed::status(&common::sonnerie::db(), common::utils::get_secs());
	match args.json {
		true => println!("{}", serde_json::to_string_pretty(&status)?),
		false => print!("{status}"),
	}
	Ok(())
}

/// Where the log actually is, in the order a box knows it: the flag a human
/// typed, the environment a config file set, and then the data dir first
/// boot put it in (`<TALEBOX_DATA>/vreji_db`, which is the one
/// `first_boot::default_config` writes).
fn log_dir(flag: Option<PathBuf>) -> PathBuf {
	flag
		.or_else(|| std::env::var_os("DB_PATH_LOG").map(PathBuf::from))
		.unwrap_or_else(|| crate::first_boot::data_dir().join("vreji_db"))
}
