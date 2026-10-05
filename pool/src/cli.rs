//! The exit hatch's command line.
//!
//! One [`Cmd`] enum and one [`run`]. The `pool` binary is a five-line shim
//! over them, and the `talebox` bin mounts the same enum as its own
//! subcommands — so `pool export …` and `talebox export …` are the same
//! code, not two copies of it:
//!
//! ```ignore
//! #[derive(clap::Subcommand)]
//! enum TaleboxCmd {
//!   Serve(ServeArgs),
//!   #[command(flatten)]
//!   Pool(pool::cli::Cmd),
//! }
//! ```
//!
//! Every report is printed through its `Display`, which lives in
//! [`crate::exit`] — the wording is part of the library, so both binaries
//! say the same thing.

use std::{
	fs,
	path::{Path, PathBuf},
};

use clap::{Args, Subcommand};
use log::warn;

use crate::{
	Budget, K_RELEASE, K_RELEASE_PUB, Pool, PoolError, PoolResult,
	escrow::{DICEWARE_WORDS, ESCROW_FILE, Escrow, Kdf, Secrets, escrow_seal_with},
	exit::{
		DrillOptions, DrillReport, ExportOptions, ImportOptions, drill, export, human_bytes,
		import, parse_as_of, verify,
	},
	home,
	release::{
		Channel, Kind, NewArtifact, PublishOptions, RootKey, STABLE, Updater, Want,
		host_target, not_newer, root_public, seed, version_cmp,
	},
	tree,
};

/// Where the keyring lives. Separate from [`PoolArgs`] because `drill`
/// needs the keys but builds its own throwaway pool.
#[derive(Args, Clone, Debug, Default)]
pub struct KeyArgs {
	/// The symmetric sealing key (default: <this box's home>/family.k).
	#[arg(long = "k-family", value_name = "FILE")]
	pub family: Option<PathBuf>,
	/// The node's Ed25519 signing key (default: <this box's home>/node.k).
	#[arg(long = "k-node", value_name = "FILE")]
	pub node: Option<PathBuf>,
}

impl KeyArgs {
	pub fn family(&self) -> PathBuf {
		self
			.family
			.clone()
			.unwrap_or_else(|| home::file("family.k"))
	}
	pub fn node(&self) -> PathBuf {
		self.node.clone().unwrap_or_else(|| home::file("node.k"))
	}
}

/// The release root's key pair. Separate from [`KeyArgs`] because only
/// `publish` and `rollback` want the secret half, and a family node should
/// never have it at all.
#[derive(Args, Clone, Debug, Default)]
pub struct RootArgs {
	/// The release root's secret (default: $K_RELEASE, else keys/release.k).
	/// Publisher only — minted, with its public half, on first publish.
	#[arg(long = "k-release", value_name = "FILE")]
	pub release: Option<PathBuf>,
	/// Its public half (default: $K_RELEASE_PUB, else keys/release.pub).
	#[arg(long = "k-release-pub", value_name = "FILE")]
	pub release_pub: Option<PathBuf>,
}

impl RootArgs {
	pub fn secret(&self) -> PathBuf {
		self
			.release
			.clone()
			.unwrap_or_else(|| K_RELEASE.as_str().into())
	}
	pub fn public(&self) -> PathBuf {
		self
			.release_pub
			.clone()
			.unwrap_or_else(|| K_RELEASE_PUB.as_str().into())
	}
	/// The publisher's half, minting the pair if this is the first release.
	pub fn load_or_mint(&self) -> PoolResult<RootKey> {
		RootKey::load_or_mint(&self.secret(), &self.public())
	}
}

#[derive(Args, Clone, Debug, Default)]
pub struct PoolArgs {
	/// Where the box's storage lives (default: <this box's home>/pool).
	#[arg(long, value_name = "DIR")]
	pub pool: Option<PathBuf>,
	#[command(flatten)]
	pub keys: KeyArgs,
}

impl PoolArgs {
	pub fn open(&self) -> PoolResult<Pool> {
		let root = self.pool.clone().unwrap_or_else(home::pool);
		Pool::open_at(root, &self.keys.family(), &self.keys.node())
	}
}

#[derive(Subcommand, Clone, Debug)]
pub enum Cmd {
	/// Seal a file or a folder into the pool as one snapshot. The manual
	/// trigger; the node's backup service is the automatic one.
	Seal(SealArgs),
	/// Pack your things into a sealed archive — or, with --decrypt,
	/// into ordinary files.
	Export(ExportArgs),
	/// Check an archive. Offline, and needs no keys at all.
	Verify(VerifyArgs),
	/// The same code backwards: land an archive's things here.
	Import(ImportArgs),
	/// The yearly rehearsal: restore a kit for real, print what came back.
	Drill(DrillArgs),
	/// The recovery kit — the family's keys under a generated passphrase.
	#[command(subcommand)]
	Escrow(EscrowCmd),
	/// The release channel — publish, inspect, stage, promote, roll back.
	#[command(subcommand)]
	Release(ReleaseCmd),
}

#[derive(Args, Clone, Debug)]
pub struct SealArgs {
	#[command(flatten)]
	pub pool: PoolArgs,
	/// The dataset to seal under: 1-32 characters of [a-z0-9_].
	#[arg(long, value_name = "NAME")]
	pub dataset: String,
	/// A file, sealed as it is — or a folder, packed as a tree so
	/// `export --decrypt` gives the photos back in their folders.
	pub path: PathBuf,
}

#[derive(Args, Clone, Debug)]
pub struct ExportArgs {
	#[command(flatten)]
	pub pool: PoolArgs,
	/// The archive directory to write (or the folder, with --decrypt).
	#[arg(long, short, value_name = "PATH")]
	pub out: PathBuf,
	/// Export only this dataset. Repeatable; default is all of them.
	#[arg(long, value_name = "NAME")]
	pub dataset: Vec<String>,
	/// Point in time: the newest head per dataset at or before this.
	/// `2026-01-01` means midnight UTC going *into* that day.
	#[arg(long, value_name = "WHEN")]
	pub as_of: Option<String>,
	/// Materialize instead of sealing: plain files, readable with no
	/// talebox binary left in the world.
	#[arg(long)]
	pub decrypt: bool,
}

#[derive(Args, Clone, Debug)]
pub struct VerifyArgs {
	/// The archive directory.
	pub path: PathBuf,
}

#[derive(Args, Clone, Debug)]
pub struct ImportArgs {
	#[command(flatten)]
	pub pool: PoolArgs,
	/// The archive directory.
	pub kit: PathBuf,
	/// Import only this dataset's heads. Repeatable. Blobs always come
	/// across whole — they are content-addressed, and anything left
	/// unreferenced is swept by the next GC.
	#[arg(long, value_name = "NAME")]
	pub dataset: Vec<String>,
}

#[derive(Args, Clone, Debug)]
pub struct DrillArgs {
	#[command(flatten)]
	pub keys: KeyArgs,
	/// The recovery kit to rehearse. Positional, like every other command
	/// that takes one — `verify`, `import`, `escrow open` — one grammar for
	/// "the kit path".
	pub kit: PathBuf,
	/// Rehearse here. Defaults to `<kit>.drill-<date>` beside the kit,
	/// because a drill materializes the whole estate in the clear and that
	/// is where the room is. Must not already exist.
	#[arg(long, value_name = "DIR")]
	pub into: Option<PathBuf>,
	/// Filenames to print per dataset.
	#[arg(long, default_value_t = crate::exit::DRILL_SAMPLE, value_name = "N")]
	pub sample: usize,
}

#[derive(Subcommand, Clone, Debug)]
pub enum EscrowCmd {
	/// Seal your keys under a freshly generated passphrase and print it
	/// once. Write it down.
	Seal(EscrowSealArgs),
	/// Open a recovery kit and write the keys back into a folder.
	Open(EscrowOpenArgs),
	/// Say what a recovery kit holds and what it will cost to open. No
	/// passphrase needed — the envelope is public by design.
	Show(EscrowShowArgs),
}

#[derive(Args, Clone, Debug)]
pub struct EscrowSealArgs {
	#[command(flatten)]
	pub pool: PoolArgs,
	/// A secret to include, as `PATH` or `NAME=PATH`. Repeatable. Without
	/// any, the family's standard keyring is used — and this is how the
	/// family root, release and APK signing keys join the kit.
	#[arg(long = "secret", value_name = "NAME=PATH")]
	pub secrets: Vec<String>,
	/// Also write the envelope here. An export always carries one anyway.
	#[arg(long, value_name = "FILE")]
	pub out: Option<PathBuf>,
	/// Words in the generated passphrase. The floor is 128 bits.
	#[arg(long, default_value_t = DICEWARE_WORDS, value_name = "N")]
	pub words: usize,
}

#[derive(Args, Clone, Debug)]
pub struct EscrowOpenArgs {
	/// An archive directory, or an escrow.json.
	pub kit: PathBuf,
	/// Write the keys into this folder. `keys/` is the usual answer.
	#[arg(long, value_name = "DIR")]
	pub out: PathBuf,
	/// Read the passphrase from here instead of stdin.
	#[arg(long, value_name = "FILE")]
	pub passphrase_file: Option<PathBuf>,
	/// Overwrite a key that's already there with different contents.
	/// Without it, opening a kit never replaces a live key.
	#[arg(long)]
	pub force: bool,
}

#[derive(Args, Clone, Debug)]
pub struct EscrowShowArgs {
	/// An archive directory, or an escrow.json.
	pub kit: PathBuf,
}

#[derive(Subcommand, Clone, Debug)]
pub enum ReleaseCmd {
	/// Seal built artifacts into the pool and root-sign a channel head.
	/// This is the command a maintainer runs; it needs the release secret.
	Publish(ReleasePublishArgs),
	/// Seal the release's non-node artifacts and sign a node-less document
	/// into a seed — the release the node binary it is appended to will
	/// carry. Seals blobs, writes no head: `release publish` lands that.
	/// `--append-to` puts it on the file it names, which is how
	/// `build node --seed` and `release publish` make a build carry its
	/// apps — onto `<binary>.seeded`, a *copy* of the build, never the
	/// build itself (`docs/talebox_release.md`, "The seed").
	Seed(ReleaseSeedArgs),
	/// What a channel points at, and what it pointed at before.
	Show(ReleaseShowArgs),
	/// Would this version publish? The same refusal `publish` gives, before
	/// anything is built.
	Gate(ReleaseGateArgs),
	/// Is there anything newer than what is running? Needs only the public
	/// half, and never fails over a release it can't read.
	Check(ReleaseCheckArgs),
	/// Pull the artifact, check its address, check the root signature, and
	/// write it beside the current binary. Nothing is executed.
	Stage(ReleaseStageArgs),
	/// Put the staged binary in place, keeping the current one as the
	/// rollback target. The supervisor re-execs; this does not.
	Promote(ReleasePromoteArgs),
	/// Point the head back: a new sequence naming the build before this one.
	Rollback(ReleaseRollbackArgs),
	/// Hand out one artifact: the family's APK for a phone, a binary for a
	/// box that isn't this one. Address- and digest-checked, no signature
	/// needed — the address is over the bytes at rest.
	Fetch(ReleaseFetchArgs),
	/// The supervisor's boot mark. Rolls the kept binary back, and says so,
	/// when the starts on record are a crash-loop.
	Boot(ReleaseBootArgs),
}

#[derive(Args, Clone, Debug)]
pub struct ReleasePublishArgs {
	#[command(flatten)]
	pub pool: PoolArgs,
	#[command(flatten)]
	pub root: RootArgs,
	/// The channel to move: stable, canary, or any [a-z0-9_] name.
	#[arg(long, default_value = STABLE, value_name = "NAME")]
	pub channel: String,
	/// The version this release ships.
	#[arg(long, value_name = "VERSION")]
	pub version: String,
	/// A built file, as `<kind>:<target>:<path>`. Repeatable. Kinds are
	/// node, dacru, desktop, apk and arch; the target is a Rust triple for
	/// a binary and the platform for a bundle.
	#[arg(long = "artifact", required = true, value_name = "KIND:TARGET:PATH")]
	pub artifacts: Vec<String>,
	/// What changed, for the human reading `release show` in a year.
	#[arg(long, default_value = "", value_name = "TEXT")]
	pub notes: String,
	/// Publish a version older than the channel's current one on purpose.
	#[arg(long)]
	pub rollback: bool,
	/// The head format the shipped build writes (default: this build's).
	#[arg(long, default_value_t = crate::head::HEAD_FORMAT, value_name = "N")]
	pub pool_format: u32,
}

#[derive(Args, Clone, Debug)]
pub struct ReleaseSeedArgs {
	#[command(flatten)]
	pub pool: PoolArgs,
	#[command(flatten)]
	pub root: RootArgs,
	/// The channel the document names — where the publish will land it.
	#[arg(long, default_value = STABLE, value_name = "NAME")]
	pub channel: String,
	/// The version this release ships.
	#[arg(long, value_name = "VERSION")]
	pub version: String,
	/// A built file, as `<kind>:<target>:<path>`. Repeatable. Kinds are
	/// dacru, desktop, apk and arch — a seed cannot carry a node, which
	/// cannot contain its own final digest.
	#[arg(long = "artifact", value_name = "KIND:TARGET:PATH")]
	pub artifacts: Vec<String>,
	/// What changed, for the human reading `release show` in a year.
	#[arg(long, default_value = "", value_name = "TEXT")]
	pub notes: String,
	/// Where to write the seed, if it should also land as a file. Optional:
	/// `--append-to` alone is the release lane's use.
	#[arg(long, value_name = "FILE")]
	pub out: Option<PathBuf>,
	/// Append the seed — trailer and all — to this file, mutating it. The
	/// lane's shape is a sibling: `build node --seed` and `release publish`
	/// copy the bare build to `<binary>.seeded` and append *there*, so the
	/// build stays byte-identical and a publish never grows the file it
	/// built (`docs/talebox_release.md`, "The seed"). A second append to
	/// one file replaces the seed it already carries rather than stacking
	/// one on it ([`seed::append_to`]).
	#[arg(long, value_name = "BINARY")]
	pub append_to: Option<PathBuf>,
}

#[derive(Args, Clone, Debug)]
pub struct ReleaseShowArgs {
	#[command(flatten)]
	pub pool: PoolArgs,
	#[command(flatten)]
	pub root: RootArgs,
	#[arg(long, default_value = STABLE, value_name = "NAME")]
	pub channel: String,
}

#[derive(Args, Clone, Debug)]
pub struct ReleaseGateArgs {
	#[command(flatten)]
	pub pool: PoolArgs,
	#[command(flatten)]
	pub root: RootArgs,
	#[arg(long, default_value = STABLE, value_name = "NAME")]
	pub channel: String,
	/// The version about to be built.
	#[arg(long, value_name = "VERSION")]
	pub version: String,
}

#[derive(Args, Clone, Debug)]
pub struct ReleaseCheckArgs {
	#[command(flatten)]
	pub pool: PoolArgs,
	#[command(flatten)]
	pub root: RootArgs,
	#[arg(long, default_value = STABLE, value_name = "NAME")]
	pub channel: String,
	/// The version running here (default: this binary's).
	#[arg(long, default_value = env!("CARGO_PKG_VERSION"), value_name = "VERSION")]
	pub running: String,
	/// Where the running binary lives, so poisoned versions are known.
	#[arg(long, value_name = "DIR")]
	pub into: Option<PathBuf>,
	/// The binary's filename in that folder.
	#[arg(long, default_value = "talebox", value_name = "NAME")]
	pub binary: String,
}

#[derive(Args, Clone, Debug)]
pub struct ReleaseStageArgs {
	#[command(flatten)]
	pub pool: PoolArgs,
	#[command(flatten)]
	pub root: RootArgs,
	#[arg(long, default_value = STABLE, value_name = "NAME")]
	pub channel: String,
	/// The folder the running binary lives in. `<binary>.next` lands here.
	#[arg(long, value_name = "DIR")]
	pub into: PathBuf,
	#[arg(long, default_value = "talebox", value_name = "NAME")]
	pub binary: String,
	/// Which artifact: node, dacru, desktop, apk or arch.
	#[arg(long, default_value = "node", value_name = "KIND")]
	pub kind: String,
	/// Which target (default: this machine's triple).
	#[arg(long, value_name = "TRIPLE")]
	pub target: Option<String>,
	/// Stage a version that crash-looped here before.
	#[arg(long)]
	pub force: bool,
}

#[derive(Args, Clone, Debug)]
pub struct ReleasePromoteArgs {
	/// The folder the running binary lives in.
	#[arg(long, value_name = "DIR")]
	pub into: PathBuf,
	#[arg(long, default_value = "talebox", value_name = "NAME")]
	pub binary: String,
	/// The version being promoted — what `<binary>.next` is.
	#[arg(long, value_name = "VERSION")]
	pub version: String,
}

#[derive(Args, Clone, Debug)]
pub struct ReleaseRollbackArgs {
	#[command(flatten)]
	pub pool: PoolArgs,
	#[command(flatten)]
	pub root: RootArgs,
	#[arg(long, default_value = STABLE, value_name = "NAME")]
	pub channel: String,
}

#[derive(Args, Clone, Debug)]
pub struct ReleaseFetchArgs {
	#[command(flatten)]
	pub pool: PoolArgs,
	#[command(flatten)]
	pub root: RootArgs,
	#[arg(long, default_value = STABLE, value_name = "NAME")]
	pub channel: String,
	/// node, dacru, desktop, apk or arch. `--kind apk --target android` is the phone's.
	#[arg(long, default_value = "node", value_name = "KIND")]
	pub kind: String,
	/// Which target (default: this machine's triple).
	#[arg(long, value_name = "TRIPLE")]
	pub target: Option<String>,
	/// Where to write it. `-` is stdout.
	#[arg(long, value_name = "FILE")]
	pub out: PathBuf,
}

#[derive(Args, Clone, Debug)]
pub struct ReleaseBootArgs {
	/// The folder the running binary lives in.
	#[arg(long, value_name = "DIR")]
	pub into: PathBuf,
	#[arg(long, default_value = "talebox", value_name = "NAME")]
	pub binary: String,
	/// The version starting now. Left out, it is whatever the boot state
	/// says is in front — the answer a supervisor hook wants, since the
	/// binary it runs this with is not the binary that just failed.
	#[arg(long, value_name = "VERSION")]
	pub version: Option<String>,
	/// Report a crash-loop without acting on it.
	#[arg(long)]
	pub dry_run: bool,
}

/// Runs one subcommand, printing its report.
///
/// Returns the report when the command was a drill — the one exit whose
/// *completion* the box records (`node_drill`), so the watcher can answer
/// "when was the estate last rehearsed?". The `talebox` bin writes the
/// record; `pool`'s shim can't reach a log (`pool` never sees `common`) and
/// says so after a drill, pointing at `talebox drill`.
pub fn run(cmd: Cmd) -> PoolResult<Option<DrillReport>> {
	let drilled = match cmd {
		Cmd::Seal(args) => {
			let pool = args.pool.open()?;
			let (head, stats) = if args.path.is_dir() {
				// Streamed end to end: the folder never sits in memory, which
				// is what lets a Pi seal a media folder bigger than its RAM.
				pool.snapshot_reader(
					&args.dataset,
					tree::pack_dir_reader(&args.path)?,
					&Budget::unlimited(),
				)?
			} else {
				let plain = fs::read(&args.path)
					.map_err(|e| PoolError::Io(format!("{:?}: {e}", args.path)))?;
				pool.snapshot(&args.dataset, &plain, &Budget::unlimited())?
			};
			println!(
				"sealed {:?} → {} seq {}\n  {} chunk(s), {} new, {} of {} written",
				args.path,
				head.head.dataset,
				head.head.seq,
				stats.chunks,
				stats.new_chunks,
				human_bytes(stats.sealed_bytes),
				human_bytes(stats.plain_bytes)
			);
			None
		},
		Cmd::Export(args) => {
			let report = export(&args.pool.open()?, &ExportOptions {
				out: args.out,
				datasets: args.dataset,
				as_of_secs: args.as_of.as_deref().map(parse_as_of).transpose()?,
				decrypt: args.decrypt,
			})?;
			println!("{report}");
			None
		},
		Cmd::Verify(args) => {
			let report = verify(&args.path)?;
			println!("{report}");
			if !report.ok {
				return Err(PoolError::Refused(format!(
					"{:?} did not verify. Do not trust it; take another copy.",
					args.path
				)));
			}
			None
		},
		Cmd::Import(args) => {
			let report = import(&args.pool.open()?, &ImportOptions {
				kit: args.kit,
				datasets: args.dataset,
				release_pub: None,
			})?;
			println!("{report}");
			None
		},
		Cmd::Drill(args) => {
			let report = drill(&DrillOptions {
				kit: args.kit,
				into: args.into,
				family: args.keys.family(),
				node: args.keys.node(),
				sample: args.sample,
			})?;
			println!("{report}");
			Some(report)
		},
		Cmd::Escrow(cmd) => {
			escrow(cmd)?;
			None
		},
		Cmd::Release(cmd) => {
			release(cmd)?;
			None
		},
	};
	Ok(drilled)
}

fn escrow(cmd: EscrowCmd) -> PoolResult<()> {
	match cmd {
		EscrowCmd::Seal(args) => {
			let pool = args.pool.open()?;
			let mut secrets = Secrets::new();
			for path in named_secrets(&args)? {
				secrets.insert(&path.0, read_secret(&path.1)?)?;
			}
			if secrets.is_empty() {
				return Err(PoolError::NotFound(
					"no key files to escrow \u{2014} name them with --secret".into(),
				));
			}
			let (escrow, passphrase) = escrow_seal_with(&secrets, &Kdf::sealing(), args.words)?;
			let head = pool.escrow_put(&escrow)?;
			if let Some(out) = &args.out {
				escrow.write(out)?;
			}

			println!("{escrow}");
			println!("  head    {} seq {}", head.head.dataset, head.head.seq);
			if let Some(out) = &args.out {
				println!("  written {out:?}");
			}
			println!(
				"\n\
				 Your recovery passphrase, printed once and stored nowhere:\n\n\
				 \x20   {passphrase}\n\n\
				 {:.0} bits, generated \u{2014} it was never invented and never typed by a\n\
				 human before this moment. Write it on paper, twice, and keep the\n\
				 paper somewhere the sealed export is not. Everything else in the\n\
				 kit is useless without it, and it is useless without them.\n\n\
				 Next: `export --out family.tale`, then `verify`, then the ceremony\n\
				 in docs/talebox_recovery.md.",
				passphrase.entropy_bits()
			);
		},
		EscrowCmd::Open(args) => {
			let escrow = Escrow::read(&escrow_path(&args.kit))?;
			println!("{escrow}\n");
			// Before the passphrase is even asked for: a doctored envelope can
			// claim a cost that stalls or OOMs this box.
			escrow.kdf.check_cost()?;
			let passphrase = read_passphrase(args.passphrase_file.as_deref())?;
			eprintln!("Opening the kit. This is meant to take about a second.");
			let secrets = escrow.open(&passphrase)?;
			let written = if args.force {
				secrets.overwrite_into(&args.out)?
			} else {
				secrets.write_into(&args.out)?
			};
			for path in written {
				println!("  restored {path:?}");
			}
			println!(
				"\n{} secret(s) back in {:?} — only you can read them.\n\
				 Your box can boot on them; `import` will bring the kit's data back.",
				secrets.len(),
				args.out
			);
		},
		EscrowCmd::Show(args) => {
			let escrow = Escrow::read(&escrow_path(&args.kit))?;
			println!("{escrow}");
			escrow.kdf.check_cost()?;
		},
	}
	Ok(())
}

fn release(cmd: ReleaseCmd) -> PoolResult<()> {
	match cmd {
		ReleaseCmd::Publish(args) => {
			let pool = args.pool.open()?;
			let key = args.root.load_or_mint()?;
			let channel = Channel::open(&pool, key.public(), &args.channel)?;
			let report = channel.publish(&key, &PublishOptions {
				version: args.version,
				artifacts: args
					.artifacts
					.iter()
					.map(|spec| NewArtifact::parse(spec))
					.collect::<PoolResult<Vec<_>>>()?,
				notes: args.notes,
				rollback: args.rollback,
				pool_format: args.pool_format,
				gate: None,
			})?;
			println!("{report}");
			println!(
				"  root     {}\n  Escrow {:?} if you haven't — without it the family \
				 can run\n  what they have and never ship themselves a new one.",
				hex::encode(key.public()),
				args.root.secret()
			);
		},
		ReleaseCmd::Seed(args) => {
			let artifacts = args
				.artifacts
				.iter()
				.map(|spec| NewArtifact::parse(spec))
				.collect::<PoolResult<Vec<_>>>()?;
			// Before a key is minted or a pool opened: a node here is a
			// mistake, not something to seal.
			seed::check_no_node(&artifacts)?;
			if args.out.is_none() && args.append_to.is_none() {
				return Err(PoolError::Format(
					"`release seed` needs --out, --append-to, or both".into(),
				));
			}
			let pool = args.pool.open()?;
			let key = args.root.load_or_mint()?;
			let container = seed::build(
				&pool,
				&key,
				&args.channel,
				&args.version,
				&artifacts,
				&args.notes,
			)?;
			if let Some(out) = &args.out {
				fs::write(out, &container).map_err(|e| PoolError::Io(format!("{out:?}: {e}")))?;
			}
			if let Some(binary) = &args.append_to {
				seed::append_to(binary, &container)?;
			}
			let places: Vec<String> = [
				args.out.as_ref().map(|p| format!("{p:?}")),
				args.append_to.as_ref().map(|p| format!("{p:?} (appended)")),
			]
			.into_iter()
			.flatten()
			.collect();
			println!(
				"Seeded '{}' {} \u{2014} {} artifact(s), {} \u{2014} {}; no head was \
				 written (publish lands one).",
				args.channel,
				args.version,
				artifacts.len(),
				human_bytes(container.len() as u64),
				places.join(", ")
			);
		},
		ReleaseCmd::Show(args) => {
			let pool = args.pool.open()?;
			let channel =
				Channel::open(&pool, root_public(&args.root.public())?, &args.channel)?;
			match channel.latest()? {
				None => println!("'{}' has never been published to.", args.channel),
				Some(signed) => {
					println!("{}", signed.release);
					println!("  root     {}", hex::encode(signed.root));
					let mut history = channel.all()?;
					history.pop();
					for past in history.iter().rev() {
						println!(
							"  was      {} at seq {}{}",
							past.release.version,
							past.release.seq,
							if past.release.rollback {
								" (rollback)"
							} else {
								""
							}
						);
					}
				},
			}
		},
		ReleaseCmd::Gate(args) => {
			let pool = args.pool.open()?;
			let channel =
				Channel::open(&pool, root_public(&args.root.public())?, &args.channel)?;
			match channel.latest()? {
				// The same refusal `publish` gives, in the same words — just
				// earlier. `release::not_newer` is the one place it is spelled.
				Some(cur)
					if version_cmp(&args.version, &cur.release.version)
						!= std::cmp::Ordering::Greater =>
				{
					return Err(not_newer(
						&args.channel,
						&cur.release.version,
						&args.version,
					));
				},
				Some(cur) => println!(
					"'{}' ships {} — {} is clear to publish.",
					args.channel, cur.release.version, args.version
				),
				None => println!(
					"'{}' has never been published to — {} goes first.",
					args.channel, args.version
				),
			}
		},
		ReleaseCmd::Check(args) => {
			let pool = args.pool.open()?;
			let channel =
				Channel::open(&pool, root_public(&args.root.public())?, &args.channel)?;
			let boots = args
				.into
				.as_ref()
				.map(|dir| Updater::at(dir, &args.binary).read_boots())
				.transpose()?;
			println!("{}", channel.check(&args.running, boots.as_ref()));
		},
		ReleaseCmd::Stage(args) => {
			let pool = args.pool.open()?;
			let channel =
				Channel::open(&pool, root_public(&args.root.public())?, &args.channel)?;
			let report = channel.stage(&Updater::at(&args.into, &args.binary), &Want {
				kind: args.kind.parse::<Kind>()?,
				target: args.target,
				force: args.force,
			})?;
			println!("{report}");
		},
		ReleaseCmd::Promote(args) => {
			let report = Updater::at(&args.into, &args.binary).promote(&args.version)?;
			println!("{report}");
		},
		ReleaseCmd::Rollback(args) => {
			let pool = args.pool.open()?;
			let key = args.root.load_or_mint()?;
			let channel = Channel::open(&pool, key.public(), &args.channel)?;
			let report = channel.roll_the_head_back(&key)?;
			println!("{report}");
			println!(
				"\nEvery node on '{}' will take this at its next check. A node \
				 that already\nrolled itself back is on it now.",
				args.channel
			);
		},
		ReleaseCmd::Fetch(args) => {
			let pool = args.pool.open()?;
			let channel =
				Channel::open(&pool, root_public(&args.root.public())?, &args.channel)?;
			let release = channel
				.latest()?
				.ok_or_else(|| {
					PoolError::Refused(format!("'{}' has never been published to", args.channel))
				})?
				.release;
			let kind = args.kind.parse::<Kind>()?;
			let target = args.target.clone().unwrap_or_else(host_target);
			let artifact = release.pick(&kind, &target).ok_or_else(|| {
				PoolError::Refused(format!(
					"{} {} carries no {kind} artifact for {target}",
					args.channel, release.version
				))
			})?;
			let bytes = channel.artifact_bytes(artifact)?;
			if args.out == Path::new("-") {
				std::io::Write::write_all(&mut std::io::stdout(), &bytes)
					.map_err(|e| PoolError::Io(format!("stdout: {e}")))?;
			} else {
				fs::write(&args.out, &bytes)
					.map_err(|e| PoolError::Io(format!("{:?}: {e}", args.out)))?;
				println!(
					"{} {} {} \u{2192} {:?}\n  {}, content-type {}\n  b3 {} \u{2014} \
					 checked against the head, which no key was needed for",
					release.version,
					artifact.kind,
					artifact.target,
					args.out,
					human_bytes(artifact.bytes),
					artifact.kind.content_type(),
					hex::encode(artifact.digest)
				);
			}
		},
		ReleaseCmd::Boot(args) => {
			let updater = Updater::at(&args.into, &args.binary);
			// A supervisor hook runs this from the *previous* binary, because
			// the one in front is the one that will not start. So its own
			// `VERSION` is the wrong answer, and quietly so: `mark_started`
			// reads an unfamiliar version as a clean slate, which relabels
			// the ledger on the first mark. The count then climbs happily
			// under the wrong name and the rollback still fires — blaming,
			// and poisoning, the one build known to run here, while the one
			// that cannot run is never named. The ledger already records
			// what was promoted; that is the version failing.
			let version = match args.version.clone() {
				Some(version) => version,
				None => {
					let in_front = updater.read_boots()?.version;
					if in_front.is_empty() {
						return Err(PoolError::NotFound(format!(
							"{:?} was never promoted through here, so there is no version to \
							 record a start against. Pass --version.",
							updater.current()
						)));
					}
					in_front
				},
			};
			let boots = updater.mark_started(&version)?;
			match updater.should_roll_back() {
				None => println!(
					"{version} starting; {} start(s) on record inside the window.",
					boots.recent(updater.policy().grace_secs, crate::now_secs())
				),
				Some(looping) => {
					println!("{looping}");
					if args.dry_run {
						println!("  --dry-run: nothing was moved.");
					} else if !looping.can_roll_back {
						return Err(PoolError::NotFound(format!(
							"{:?} \u{2014} nothing was kept to roll back to",
							updater.previous()
						)));
					} else {
						let record = updater.roll_back()?;
						println!("{record}");
						// The one record the plan requires; `pool` can't write it
						println!("  vreji  release_rollback {:?}", record.vreji());
						println!(
							"  {:?} is what a supervisor should exec now.",
							updater.current()
						);
					}
				},
			}
		},
	}
	Ok(())
}

/// An archive directory, or the envelope itself.
fn escrow_path(kit: &Path) -> PathBuf {
	if kit.is_dir() {
		kit.join(ESCROW_FILE)
	} else {
		kit.to_path_buf()
	}
}

/// `NAME=PATH`, `PATH`, or — with neither — the family's standard keyring
/// ([`crate::default_keyring`]), taking the files that exist. The
/// `--k-family`/`--k-node` overrides feed straight into it.
fn named_secrets(args: &EscrowSealArgs) -> PoolResult<Vec<(String, PathBuf)>> {
	if !args.secrets.is_empty() {
		return args
			.secrets
			.iter()
			.map(|spec| {
				let (name, path) = match spec.split_once('=') {
					Some((name, path)) => (name.to_string(), PathBuf::from(path)),
					None => (
						Path::new(spec)
							.file_name()
							.and_then(|n| n.to_str())
							.ok_or_else(|| {
								PoolError::Format(format!("'{spec}' has no usable filename"))
							})?
							.to_string(),
						PathBuf::from(spec),
					),
				};
				Ok((name, path))
			})
			.collect();
	}

	let keys = &args.pool.keys;
	let mut out = vec![];
	for (name, path) in crate::default_keyring(&keys.family(), &keys.node()) {
		if path.is_file() {
			out.push((name, path));
		} else {
			warn!("No {path:?} to escrow; skipping it.");
		}
	}
	Ok(out)
}

fn read_secret(path: &Path) -> PoolResult<Vec<u8>> {
	fs::read(path).map_err(|e| PoolError::Io(format!("{path:?}: {e}")))
}

/// From a file, or typed — and nothing typed is echoed ([`crate::prompt`]).
///
/// The ten words are read off a card in a room, which is exactly the room
/// somebody else can be standing in; and the estate is what they open. Use
/// `--passphrase-file` to keep a script out of the conversation entirely.
fn read_passphrase(from: Option<&Path>) -> PoolResult<String> {
	let text = match from {
		Some(path) => {
			fs::read_to_string(path).map_err(|e| PoolError::Io(format!("{path:?}: {e}")))?
		},
		// One line, so a human who types the ten words and presses enter is
		// done — not left wondering why nothing happened until Ctrl-D.
		None => crate::prompt::hidden("Recovery passphrase: ")
			.ok_or_else(|| PoolError::Format("No passphrase given".into()))?,
	};
	if text.trim().is_empty() {
		return Err(PoolError::Format("No passphrase given".into()));
	}
	Ok(text)
}
