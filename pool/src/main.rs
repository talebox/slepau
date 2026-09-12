//! A shim over [`pool::cli`], so the exit hatch is usable and testable
//! before the `talebox` bin exists. `talebox` mounts the same
//! [`pool::cli::Cmd`] enum; nothing here is duplicated there.

use std::path::Path;

use clap::Parser;
use env_logger::Env;
use pool::cli::{Cmd, run};

#[derive(Parser)]
#[command(
	name = "pool",
	version,
	about = "Talebox pool \u{2014} the exit hatch and escrow object #0",
	long_about = "Export, import, verify and drill the family's sealed storage.\n\
	              `verify` needs no keys at all; everything else reads keys/."
)]
struct Cli {
	#[command(subcommand)]
	cmd: Cmd,
}

fn main() {
	let env = Env::default()
		.filter_or("LOG_LEVEL", "info")
		.write_style_or("LOG_STYLE", "auto");
	env_logger::init_from_env(env);

	match run(Cli::parse().cmd) {
		// A drill is the exit hatch's one recorded verb. This shim can't
		// write the row — `pool` never sees `common` (the graph runs
		// `common` → `pool`, and the other edge would be a cycle) — so it
		// says the row is missing instead of leaving no evidence silently.
		Ok(Some(report)) => eprintln!("{}", unrecorded(&report.kit)),
		Ok(None) => {},
		Err(err) => {
			eprintln!("{err}");
			std::process::exit(1);
		},
	}
}

/// What `pool drill` says after the report: the `node_drill` row is the one
/// thing this binary can't write, and the spelling that can is one command
/// away. Kept here so the notice names the same path the drill just used.
fn unrecorded(kit: &Path) -> String {
	format!(
		"Note: this drill wasn't recorded — `pool` keeps no log. Run `talebox \
		 drill {kit:?}` for the yearly drill, so the box remembers it."
	)
}
