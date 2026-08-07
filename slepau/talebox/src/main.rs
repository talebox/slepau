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
//! talebox doc show              # the placement doc this box is running on
//! talebox status --json         # is my replica current?
//! talebox checkout D --to N     # move a dataset's pen, or refuse to
//! talebox export --out fam.tale # …and every `pool` subcommand, unduplicated
//! ```
//!
//! The subcommands are `pool::cli::Cmd`, flattened. Workstream D lands as
//! `talebox` subcommands and the library was written for exactly this, so
//! `pool export …` and `talebox export …` are the same code — not two
//! copies of it.

use clap::{Parser, Subcommand};
use env_logger::Env;

mod blob;
mod doc;
mod fed;
mod first_boot;
mod heal;
mod release;
mod serve;
mod status;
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
	/// The placement doc — show it, sign the next one, push it to the peers.
	/// Federation's control surface, and the only thing that mints an epoch.
	#[command(subcommand)]
	Doc(doc::DocCmd),
	/// Is my replica current? The merged `fed/*` view: peers, their epochs,
	/// their builds, and how far behind this box's datasets are.
	Status(status::StatusArgs),
	/// Move a dataset's pen to another node — the spelling the plan uses.
	///
	/// The same command as `talebox doc checkout`, which is where the code
	/// lives and which is honest about the fact that a flip mints an epoch.
	/// Two spellings because a human relocating the family's notes reaches
	/// for the verb, and a human reading the ceremony reaches for the noun.
	Checkout(doc::CheckoutArgs),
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
		// Synchronous on purpose: a doc is a file, a signature and a fence,
		// and none of the three want a runtime spun up under them.
		Some(Cmd::Doc(cmd)) => {
			if let Err(err) = doc::run(cmd) {
				eprintln!("{err}");
				std::process::exit(1);
			}
		},
		// The alias, delegating rather than reimplementing: `doc::run` is the
		// one place a checkout's report is printed, so the two spellings
		// cannot end up wording a refusal differently.
		Some(Cmd::Checkout(args)) => {
			if let Err(err) = doc::run(doc::DocCmd::Checkout(args)) {
				eprintln!("{err}");
				std::process::exit(1);
			}
		},
		Some(Cmd::Status(args)) => {
			if let Err(err) = status::run(args) {
				eprintln!("{err}");
				std::process::exit(1);
			}
		},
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
	I'm every slepau this node runs, in one process — and the front door too.\n\
	\n\
	Same ports, same config; the browser talks to me directly.\n\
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
