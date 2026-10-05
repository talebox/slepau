//! **The node binary.** The clap surface over [`talebox`], and nothing
//! else: parse, dispatch, exit code. Every line of behaviour behind these
//! subcommands lives in the library beside this file, so a test can ask it
//! a question without spawning a process.
//!
//! ```text
//! talebox                       # serve: every carried slepau, one process
//! talebox --version             # what this build is, and it rides the heads
//! talebox doc show              # the record this box is running on
//! talebox status --json         # is my replica current?
//! talebox checkout D --to N     # move a dataset's pen, or refuse to
//! talebox spine auth ls         # a stopped box's tables, inspected
//! talebox export --out fam.tale # …and every `pool` subcommand, unduplicated
//! ```
//!
//! The subcommands are `pool::cli::Cmd`, flattened. Workstream D lands as
//! `talebox` subcommands and the library was written for exactly this, so
//! `pool export …` and `talebox export …` are the same code — not two
//! copies of it.

use clap::{Parser, Subcommand};
use env_logger::Env;
use talebox::{VERSION, doc, first_boot, serve, settings, spine, status, update};

#[derive(Parser)]
#[command(
	name = "talebox",
	version = VERSION,
	about = "The Talebox node \u{2014} every service in one process",
	long_about = "Run with no subcommand to serve: auth, chunk, kurji, tavla and \
	              vreji on their own ports, plus any optional slepau this build \
	              carries, and the embedded web dist.\n\
	              The subcommands get your data out (see `talebox export --help`); \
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
	/// The record — show it, sign the next one, hand it to the other boxes.
	/// The household's story, and the only thing that makes a new epoch.
	#[command(subcommand)]
	Doc(doc::DocCmd),
	/// Is my replica current? The merged `fed/*` view: peers, their epochs,
	/// their builds, and how far behind this box's datasets are.
	Status(status::StatusArgs),
	/// A stopped box's spine, read straight off the file: ls / cat / oplog /
	/// export / verify / compact — the inspection door db.json used to be.
	Spine(spine::SpineArgs),
	/// The box's settings, from a shell — list them, read one, turn one, or
	/// put one back to the default. A running box is turned from the page.
	Settings(settings::SettingsArgs),
	/// Move a dataset's pen to another node — the spelling the plan uses.
	///
	/// The same command as `talebox doc checkout`, which is where the code
	/// lives and which is honest about the fact that a flip mints an epoch.
	/// Two spellings because a human relocating the family's notes reaches
	/// for the verb, and a human reading the ceremony reaches for the noun.
	Checkout(doc::CheckoutArgs),
	/// export / verify / import / drill / seal / escrow — the same commands
	/// the `pool` binary runs, so there is one implementation and one wording.
	#[command(flatten)]
	Pool(pool::cli::Cmd),
}

fn main() {
	// Before anything allocates in earnest (docs/ram.md, Lane A). The one
	// binary carries five services in one process, so it is the box where
	// arena retention compounds hardest.
	common::alloc::tune();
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
		// Synchronous like `doc`: a stopped box's file, no runtime. The
		// spine is the home's own, so the verbs find *this box's* one from
		// any shell.
		Some(Cmd::Spine(args)) => {
			if let Err(err) = spine::run(args) {
				eprintln!("{err}");
				std::process::exit(1);
			}
		},
		// The same, for the one file every service on the box reads its
		// settings from: `knobs.json` is flat in the home, beside the pool.
		Some(Cmd::Settings(args)) => {
			if let Err(err) = settings::run(args) {
				eprintln!("{err}");
				std::process::exit(1);
			}
		},
		Some(Cmd::Pool(cmd)) => {
			// The exit hatch works on this box's own pool, not the cwd's:
			// `pool::cli`'s defaults are the home's.
			match pool::cli::run(cmd) {
				Ok(drilled) => record_drill(drilled.map(|report| report.vreji())),
				Err(err) => {
					eprintln!("{err}");
					std::process::exit(1);
				},
			}
		},
		None | Some(Cmd::Serve) => {
			// Workstream E point 3: the crash-loop supervisor, before anything
			// opens a file, so a build that dies during init is still counted.
			if let Ok(paths) = update::Paths::resolve() {
				let updater = pool::release::Updater::at(&paths.dir, &paths.binary);
				// First: finish a promote or rollback the last process left
				// half-done (POOL-4). The record it never got to write is
				// written here, and when the build in front is not this one,
				// this process is the one that lost — hand over, the way a
				// rollback below does.
				match updater.heal() {
					Ok(Some(healed)) => {
						use pool::release::Healed;
						match &healed {
							Healed::Promoted(p) => {
								common::vreji::log_node_now("release_update", p.vreji())
							},
							Healed::RolledBack(r) => {
								common::vreji::log_node_now("release_rollback", r.vreji())
							},
						}
						match updater.read_boots() {
							Ok(boots) if boots.version != VERSION => {
								log::warn!("[talebox] {healed}. Restarting to run what's in front.");
								let err = update::reexec(&paths);
								update::reexec_failed(&err, &paths);
								std::process::exit(1);
							},
							Ok(_) => log::warn!("[talebox] {healed}."),
							// Not a guess either way: no re-exec on a state nobody can
							// read, and no silence about it
							Err(err) => log::error!(
								"[talebox] {healed}, but the boot state won't read ({err}). Running on \
								 as this build."
							),
						}
					},
					Ok(None) => {},
					Err(err) => log::error!("[talebox] Couldn't finish the last flip: {err}"),
				}
				// Then, before anything relabels anything: the log's newest
				// word on which build moved here has to be the build that is
				// running. Read *before* `mark_started` below, which relabels
				// a boot state that disagrees — silently, which is the other
				// half of the same bug (`update::reconcile`, and the
				// `release_mismatch` row it writes).
				update::reconcile(&updater);
				if let Err(err) = updater.mark_started(VERSION) {
					log::error!(
						"[talebox] Couldn't note this start in the boot state: {err}. A crash loop \
						 won't be caught until it reads again."
					);
				}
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
	I'm every service in one process — and the front door too.\n\
	\n\
	Same ports, same config; the browser talks to me directly.\n\
	`talebox --help` to get your data out.\n\
	\n\
	"
			);
			// A config refusal is a sentence, not a backtrace: the person it
			// greets has just been told "We're live" by the ceremony above.
			if let Err(err) = tokio::runtime::Builder::new_multi_thread()
				.enable_all()
				.build()
				.unwrap()
				.block_on(serve::run())
			{
				eprintln!("[talebox] {err}");
				std::process::exit(1);
			}
		},
	}
}

/// The one thing the exit hatch leaves in the box's log: a drill that
/// finished is a fact about the box rather than the kit, and the watcher's
/// "restore drill due" row measures its year against this record
/// (`vreji::pulse`), the way `release_update` records a flip. The values
/// are [`pool::exit::DrillReport::vreji`]'s five columns.
///
/// **This is the one writer.** `pool`'s own shim can't write it — `pool`
/// never sees `common` (the graph runs `common` → `pool`, so the other edge
/// would be a cycle) — and that shim says so after a drill rather than
/// leaving no evidence silently. So a drill through either binary writes at
/// most one row, and through `talebox` exactly one.
fn record_drill(drilled: Option<[u64; 5]>) {
	if let Some(values) = drilled {
		common::vreji::log_node_now("node_drill", values);
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	/// F8: a finished drill is exactly one `node_drill` row, carrying the
	/// report's own columns, and a command that wasn't a drill writes none.
	/// A lane (not this cell) would assert the same through the `pool`
	/// binary once it could reach vreji.
	#[test]
	fn a_finished_drill_leaves_exactly_one_row() {
		common::test_env::own_home();
		let since = common::test_env::own_home_since();
		record_drill(Some([7, 8, 9, 10, 11]));
		let rows = common::test_env::node_logged_since("node_drill", since);
		assert_eq!(rows, vec![[7, 8, 9, 10, 11]], "one drill, one row");

		record_drill(None);
		assert_eq!(
			common::test_env::node_logged_since("node_drill", since).len(),
			1,
			"nothing else the exit hatch does writes a drill row"
		);
	}
}
