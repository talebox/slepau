//! **The node binary.** Every slepau's router in one process, the web
//! dist inside it, and the exit hatch's CLI on the front.
//!
//! This is a *packaging* change and nothing else (`docs/talebox_family.md`,
//! workstream E point 1): the services stay exactly the crates they are,
//! keep their own ports, and read the same config. `main.rs` per service
//! still exists and still works — the dev loop runs those. This is the
//! release artifact: one file per arch.
//!
//! ```text
//! talebox                       # serve: every carried slepau, one process
//! talebox --version             # what this build is, and it rides the heads
//! talebox print-nginx           # the nginx block this build wants, on stdout
//! talebox export --out fam.tale # …and every `pool` subcommand, unduplicated
//! ```
//!
//! The subcommands are `pool::cli::Cmd`, flattened. Workstream D lands as
//! `talebox` subcommands and the library was written for exactly this, so
//! `pool export …` and `talebox export …` are the same code — not two
//! copies of it.

use clap::{Parser, Subcommand};
use env_logger::Env;

mod first_boot;
mod release;
mod serve;
mod update;
mod web;

/// What this build is. Stamped into `--version`, into `GET /version` on
/// the web listener (E point 3's toast), and \u2014 through
/// `pool::head::HEAD_FORMAT` \u2014 into every head it signs, which is what
/// lets an older build refuse a snapshot from the future (E point 4).
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Parser)]
#[command(
	name = "talebox",
	version = VERSION,
	about = "The Talebox node \u{2014} every slepau in one process",
	long_about = "Run with no subcommand to serve: auth, chunk, media and vreji \
	              on their own ports, plus the embedded web dist.\n\
	              The subcommands are the exit hatch (see `talebox export --help`); \
	              `verify` needs no keys at all."
)]
struct Cli {
	#[command(subcommand)]
	cmd: Option<Cmd>,
}

#[derive(Subcommand)]
enum Cmd {
	/// Serve. The default, spelled out for a systemd unit that prefers it.
	Serve,
	/// Print the nginx server block this build wants, on stdout.
	///
	/// First boot writes the same text beside the data dir; this is for
	/// every time after — the box moved, the file was lost, the ports
	/// changed under an upgrade:
	///
	/// `talebox print-nginx | sudo tee /etc/nginx/sites-enabled/talebox.conf`
	PrintNginx,
	/// export / verify / import / drill / seal / escrow — `pool::cli`,
	/// mounted, so there is one implementation and one wording.
	#[command(flatten)]
	Pool(pool::cli::Cmd),
}

fn main() {
	let cli = Cli::parse();
	let env = Env::default()
		.filter_or("LOG_LEVEL", "info")
		.write_style_or("LOG_STYLE", "auto");
	env_logger::init_from_env(env);

	match cli.cmd {
		Some(Cmd::PrintNginx) => print!("{}", first_boot::nginx_config()),
		Some(Cmd::Pool(cmd)) => {
			if let Err(err) = pool::cli::run(cmd) {
				eprintln!("{err}");
				std::process::exit(1);
			}
		},
		None | Some(Cmd::Serve) => {
			// Workstream E point 3: the crash-loop supervisor, before anything
			// opens a file, so a build that dies during init is still counted.
			if let Ok(paths) = update::Paths::resolve() {
				let updater = pool::release::Updater::at(&paths.dir, &paths.binary);
				updater.mark_started(VERSION).ok();
				if let Some(looping) = updater.should_roll_back() {
					log::warn!("[talebox] {looping}");
					if looping.can_roll_back {
						match updater.roll_back() {
							Ok(record) => {
								common::vreji::log_node_now("release_rollback", record.vreji());
								log::warn!("[talebox] {record}");
								let err = update::reexec(&paths);
								update::reexec_failed(&err, &paths);
								std::process::exit(1);
							},
							Err(err) => log::error!("[talebox] Rollback failed: {err}"),
						}
					}
				}
			}
			if let Err(err) = first_boot::run() {
				eprintln!("[talebox] First boot failed: {err}");
				std::process::exit(1);
			}
			print!(
				"\
					Hi, I'm Talebox 📦 {VERSION}!\n\
	I'm every slepau this node runs, in one process.\n\
	\n\
	Same ports, same config, same nginx in front.\n\
	`talebox --help` for the exit hatch.\n\
	\n\
	"
			);
			tokio::runtime::Builder::new_multi_thread()
				.enable_all()
				.build()
				.unwrap()
				.block_on(serve::run());
		},
	}
}
