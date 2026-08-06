//! A shim over [`pool::cli`], so the exit hatch is usable and testable
//! before the `talebox` bin exists. `talebox` mounts the same
//! [`pool::cli::Cmd`] enum; nothing here is duplicated there.

use clap::Parser;
use env_logger::Env;
use pool::cli::{run, Cmd};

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

	if let Err(err) = run(Cli::parse().cmd) {
		eprintln!("{err}");
		std::process::exit(1);
	}
}
