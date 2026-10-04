//! **`talebox doc`** — read the record, sign the next one, hand it
//! to the peers.
//!
//! ```text
//! talebox doc show [--body]    what this box believes, and whether it verifies
//! talebox doc init             the first doc, for a box that has a pool and none
//! talebox doc sign [--file F]  epoch+1, root key required
//! talebox doc push             hand it to the peers over `/fed/stream`
//! talebox doc publish          PUT it at the directories `TALEBOX_DIRECTORY_PUBLISH` names
//! talebox doc checkout D --to N   move a dataset's pen, or refuse to
//! ```
//!
//! `talebox checkout D --to N` is the same command under the spelling the
//! plan uses — `main.rs` mounts [`CheckoutArgs`] a second time and
//! delegates to [`run`], so there is one implementation and one wording for
//! every refusal.
//!
//! The mechanism is all in [`common::federation`]; this is the human end of
//! it, and it is deliberately synchronous. A doc is a file, a signature and
//! a fence: none of the three want a runtime, and `main.rs` builds tokio for
//! the serve path only.
//!
//! [`push`] and [`checkout`] are the two exceptions, because delivery is a
//! socket: they build a current-thread runtime, dial through
//! [`crate::fed::deliver`] — the very transport the node's own connections
//! use — and drop it. See [`deliver`] for why this is a short-lived
//! connection per peer and not the running node's `WireHandle`.
//!
//! ## Ownership flips are ceremonies, never reactions
//!
//! Nothing in this module moves a pen because something looked down. Scrub
//! moves bytes; humans move pens. [`checkout`] is the human end of that, and
//! the order of its steps *is* the ceremony: it works out the move, mints
//! epoch+1, **delivers the new doc to the node losing the pen**, and only
//! then writes anything down. A flip signed during a partition manufactures
//! the very split brain epochs exist to prevent, so a fence it cannot
//! confirm is a fence it refuses — [`Undeliverable`] is that refusal, and it
//! is the load-bearing behaviour of the whole subcommand. The one override
//! is `--dead`, a human attesting death, because flipping away from a corpse
//! can't split a brain that isn't there.
//!
//! Every report prints through a `Display`, the way [`pool::cli`] does, so a
//! refusal's wording lives beside the thing that refuses instead of being
//! retyped at each call site.

use std::{
	collections::BTreeSet,
	fmt, fs,
	path::{Path, PathBuf},
};

use clap::{Args, Subcommand};
use client::record::family_name;
use common::{
	federation::{
		BoxEntry, DOC_FILE, DOC_FORMAT, DatasetPolicy, Doc, EPOCH_FILE, Fed, SignedDoc, Tier,
		Write,
	},
	wire::WireKey,
};
use pool::{
	K_FAMILY, K_NODE, K_ROOT, K_ROOT_PUB, POOL_FOLDER, POOL_HOUSEHOLD, Pool, PoolError,
	PoolResult, Width, head::Heads, release::RootKey, seal::read_key32,
};

#[derive(Subcommand, Clone, Debug)]
pub enum DocCmd {
	/// Print the record in force: the family, the policies, the epoch,
	/// and whether the signature holds.
	Show(ShowArgs),
	/// Write the first record — epoch 1, this box, root tier. First boot
	/// does this for a new household; this is the same thing for a box that
	/// was set up by hand.
	Init(InitArgs),
	/// Epoch+1 and sign. The root key is required, which is the point.
	Sign(SignArgs),
	/// Hand the record in force to the peers.
	Push(PushArgs),
	/// PUT the record in force at every directory
	/// `TALEBOX_DIRECTORY_PUBLISH` names — the same call the publisher task
	/// makes, by hand.
	Publish(PushArgs),
	/// Move a dataset's pen to another box. The prevent posture, elected
	/// knowingly for a long relocation.
	Checkout(CheckoutArgs),
}

/// Where this box keeps the things a doc command needs.
///
/// The same four files every other subcommand reads, with the same
/// environment names — see [`resolve`] for why the flags are only the first
/// of four answers.
#[derive(Args, Clone, Debug, Default)]
pub struct DocArgs {
	/// Where blobs, heads and `fed/` live (default: $POOL_FOLDER).
	#[arg(long, value_name = "DIR")]
	pub pool: Option<PathBuf>,
	/// The symmetric sealing key (default: $K_FAMILY).
	#[arg(long = "k-family", value_name = "FILE")]
	pub family: Option<PathBuf>,
	/// This box's Ed25519 signing key (default: $K_NODE). Its public half
	/// is this box's name in the record.
	#[arg(long = "k-node", value_name = "FILE")]
	pub node: Option<PathBuf>,
	/// The family root's secret (default: $K_ROOT). Only the root-tier box
	/// has one, and only it can sign.
	#[arg(long = "k-root", value_name = "FILE")]
	pub root: Option<PathBuf>,
	/// Its public half (default: $K_ROOT_PUB) — what every box checks the
	/// record against.
	#[arg(long = "k-root-pub", value_name = "FILE")]
	pub root_pub: Option<PathBuf>,
}

#[derive(Args, Clone, Debug)]
pub struct ShowArgs {
	#[command(flatten)]
	pub doc: DocArgs,
	/// Print the signed TOML body and nothing else — what you redirect into
	/// a file, edit, and hand back to `doc sign --file`.
	#[arg(long)]
	pub body: bool,
}

#[derive(Args, Clone, Debug)]
pub struct InitArgs {
	#[command(flatten)]
	pub doc: DocArgs,
	/// The household this box is in — the fire `facts` and `blobs` count
	/// (default: $POOL_HOUSEHOLD, else `home`). Two copies in one house are
	/// one fire.
	#[arg(long, value_name = "NAME")]
	pub household: Option<String>,
	/// Where your phones and other boxes can reach this box — the same value
	/// `TALEBOX_ADDR` carries, since a box set up by hand has no first boot
	/// to ask it. A bare `host:port` gets `http://`.
	#[arg(long, value_name = "URL")]
	pub addr: Option<String>,
}

#[derive(Args, Clone, Debug)]
pub struct SignArgs {
	#[command(flatten)]
	pub doc: DocArgs,
	/// A hand-edited TOML body to sign. Without it the record in force is
	/// signed unchanged, which bumps the epoch and fences everyone behind.
	#[arg(long, value_name = "FILE")]
	pub file: Option<PathBuf>,
}

#[derive(Args, Clone, Debug)]
pub struct PushArgs {
	#[command(flatten)]
	pub doc: DocArgs,
}

#[derive(Args, Clone, Debug, Default)]
pub struct CheckoutArgs {
	#[command(flatten)]
	pub doc: DocArgs,
	/// The dataset whose pen moves — a bare name like `chunk`, the way the
	/// clean-install grammar spells one.
	pub dataset: String,
	/// The box taking the pen. It has to be enrolled, and it has to be able
	/// to serve: a blind holder holds ciphertext and can't be a writer.
	#[arg(long, value_name = "BOX")]
	pub to: String,
	/// Attest that the box losing the pen is dead — the one override on a
	/// flip that cannot be fenced. Flipping away from a corpse can't split a
	/// brain that isn't there; flipping away from a box that was merely
	/// asleep costs conflict copies when it returns and demotes.
	#[arg(long)]
	pub dead: bool,
	/// Say what this would do, and sign nothing. Worth the extra command: an
	/// epoch is spent the moment it is minted, and a human about to move the
	/// family's notes deserves to read the refusal first.
	#[arg(long)]
	pub dry_run: bool,
}

impl DocArgs {
	fn pool_dir(&self) -> PathBuf {
		resolve(self.pool.as_deref(), "POOL_FOLDER", "pool", &POOL_FOLDER)
	}
	fn family_key(&self) -> PathBuf {
		resolve(self.family.as_deref(), "K_FAMILY", "family.k", &K_FAMILY)
	}
	fn node_key(&self) -> PathBuf {
		resolve(self.node.as_deref(), "K_NODE", "node.k", &K_NODE)
	}
	fn root_secret(&self) -> PathBuf {
		resolve(self.root.as_deref(), "K_ROOT", "root.k", &K_ROOT)
	}
	fn root_public(&self) -> PathBuf {
		resolve(
			self.root_pub.as_deref(),
			"K_ROOT_PUB",
			"root.pub",
			&K_ROOT_PUB,
		)
	}
	fn open_pool(&self) -> PoolResult<Pool> {
		Pool::open_at(self.pool_dir(), &self.family_key(), &self.node_key())
	}
}

/// Where a file actually is, in the order a box knows it: the flag a human
/// typed, the environment a config file set, the data dir first boot put it
/// in, and only then `pool`'s repo-relative default.
///
/// The data-dir step is not a convenience. First boot moves every secret
/// under `TALEBOX_DATA` and sets the environment *in-process*, so a later
/// `talebox doc show` in a fresh shell would look in `keys/`, find nothing,
/// and report a federated box as unfederated. A wrong answer is worse than
/// an error, and this is the one line that prevents it.
fn resolve(flag: Option<&Path>, env: &str, name: &str, fallback: &str) -> PathBuf {
	if let Some(path) = flag {
		return path.to_path_buf();
	}
	if let Some(set) = std::env::var_os(env) {
		return set.into();
	}
	let data = crate::first_boot::data_dir();
	if data.is_dir() {
		return data.join(name);
	}
	fallback.into()
}

/// Runs one `doc` subcommand, printing its report.
pub fn run(cmd: DocCmd) -> PoolResult<()> {
	match cmd {
		DocCmd::Show(args) => show(args),
		DocCmd::Init(args) => init(args),
		DocCmd::Sign(args) => sign(args),
		DocCmd::Push(args) => push(args),
		DocCmd::Publish(args) => publish(args),
		DocCmd::Checkout(args) => {
			println!("{}", checkout(args)?);
			Ok(())
		},
	}
}

// ── show ───────────────────────────────────────────────────────────────

fn show(args: ShowArgs) -> PoolResult<()> {
	let pool = args.doc.open_pool()?;
	let report = ShowReport::read(&pool, &args.doc.root_public())?;
	if args.body {
		// Asked for bytes: their absence is an error, not a friendly note.
		// `doc show` with no --body is the one that consoles.
		let Some(body) = report.body() else {
			return Err(PoolError::NotFound(format!(
				"There is no record at {:?}, so there is no body to print. Plain \
				 `talebox doc show` says what this box is instead.",
				report.doc_path
			)));
		};
		print!("{body}");
		return Ok(());
	}
	println!("{report}");
	Ok(())
}

/// What `doc show` found, in the three states a box can be in.
// One answer for one command: the reader destructures it once and prints.
// Boxing its fields would put a box in the middle of that destructuring.
#[allow(
	clippy::large_enum_variant,
	reason = "one `doc show` answer, alive for the length of the command — boxing only moves the destructuring"
)]
enum State {
	/// No envelope on disk. A federation of zero.
	Missing,
	/// An envelope that won't even parse — corrupt, or from a newer format.
	Unreadable(String),
	Doc {
		signed: SignedDoc,
		doc: Doc,
		checked: Checked,
	},
}

/// What the signature is worth here.
enum Checked {
	Verified([u8; 32]),
	/// No root public half on this box, so the doc was parsed and not
	/// checked. Reported as such, never as "ok".
	NoRootKey,
	Failed(String),
}

pub struct ShowReport {
	fed_dir: PathBuf,
	doc_path: PathBuf,
	root_pub_path: PathBuf,
	/// This box's node key, which is how it finds itself in the doc.
	me: [u8; 32],
	/// The fence: the highest epoch this box has ever accepted.
	seen: u64,
	state: State,
}

impl ShowReport {
	/// Reads without a [`Fed`], and therefore without needing a root key.
	///
	/// `Fed::open` verifies as it opens, which is right for every path that
	/// will *act* on the doc and wrong for the one whose job is to report
	/// that a doc does not verify. A box holding a stranger's doc must see
	/// the refusal printed, not swallowed into a non-zero exit.
	fn read(pool: &Pool, root_pub_path: &Path) -> PoolResult<Self> {
		let fed_dir = pool.fed_dir();
		let doc_path = fed_dir.join(DOC_FILE);
		let state = match read_envelope(&doc_path) {
			None => State::Missing,
			Some(Err(err)) => State::Unreadable(err.to_string()),
			Some(Ok(signed)) => {
				let checked = match read_key32(root_pub_path)? {
					None => Checked::NoRootKey,
					Some(root) => match signed.verify(&root) {
						Ok(_) => Checked::Verified(root),
						Err(err) => Checked::Failed(err.to_string()),
					},
				};
				match signed.parse() {
					Ok(doc) => State::Doc {
						signed,
						doc,
						checked,
					},
					Err(err) => State::Unreadable(err.to_string()),
				}
			},
		};
		let filed = filed_epoch(&fed_dir);
		let in_doc = match &state {
			State::Doc { doc, .. } => doc.epoch,
			_ => 0,
		};
		Ok(Self {
			fed_dir,
			doc_path,
			root_pub_path: root_pub_path.to_path_buf(),
			me: pool.node_public(),
			seen: filed.max(in_doc),
			state,
		})
	}

	fn body(&self) -> Option<&str> {
		match &self.state {
			State::Doc { signed, .. } => Some(signed.doc.as_str()),
			_ => None,
		}
	}
}

impl fmt::Display for ShowReport {
	fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
		let (signed, doc, checked) = match &self.state {
			State::Missing => {
				return write!(f, "{}", Unfederated(&self.doc_path));
			},
			State::Unreadable(why) => {
				return write!(
					f,
					"There is a record at {:?} and it cannot be read.\n  \
					 {why}\n\n\
					 Nothing on this box acts on a record it can't parse, so the node \
					 is\nrunning local-only. Take the record again from the root box \
					 (`talebox doc\npush` there), or delete the file to go back to a \
					 federation of zero.",
					self.doc_path
				);
			},
			State::Doc {
				signed,
				doc,
				checked,
			} => (signed, doc, checked),
		};

		writeln!(f, "record       {:?}", self.fed_dir)?;
		writeln!(
			f,
			"  epoch      {}   (highest this box has accepted: {})",
			doc.epoch, self.seen
		)?;
		match checked {
			Checked::Verified(root) => {
				writeln!(f, "  root       {}", hex::encode(root))?;
				writeln!(f, "  signature  verifies  ({:?})", self.root_pub_path)?;
			},
			Checked::NoRootKey => {
				writeln!(
					f,
					"  root       none on this box ({:?})",
					self.root_pub_path
				)?;
				writeln!(
					f,
					"  signature  unchecked \u{2014} this is a parse, not a check. A box \
					 with no\n             root public half can't tell its family's \
					 record from a stranger's."
				)?;
			},
			Checked::Failed(why) => {
				writeln!(f, "  root       {}", hex::encode(signed.root))?;
				writeln!(f, "  signature  DOES NOT VERIFY \u{2014} {why}")?;
				writeln!(
					f,
					"             Do not act on this. Take the record again from the \
					 root box."
				)?;
			},
		}
		// The spoken name is display-only (`client::record::family_name`'s
		// bytes, never re-derived here); the listing line is the opt-in a
		// directory's index reads.
		if doc.root == [0u8; 32] {
			writeln!(
				f,
				"  family     unnamed \u{2014} the body carries no root key yet"
			)?;
		} else {
			writeln!(
				f,
				"  family     {}  \u{2014} the spoken name; the key is the family",
				family_name(&doc.root)
			)?;
		}
		writeln!(
			f,
			"  listing    {}",
			if doc.listing {
				"on \u{2014} directories may index this family"
			} else {
				"off \u{2014} not indexed; the key is the capability"
			}
		)?;
		match doc.node_by_key(&self.me) {
			Some((name, entry)) => writeln!(
				f,
				"  this box   {name} \u{2014} {}: {}",
				entry.tier().as_str(),
				tier_means(entry.tier())
			)?,
			None => writeln!(
				f,
				"  this box   not in this record \u{2014} box {}\n             it holds \
				 and verifies, and no dataset's write names it",
				hex::encode(self.me)
			)?,
		}

		// The family: one line a box, its address under it. This half is
		// what a person reads with their eyes, so it stays one screen even
		// when the record doesn't.
		writeln!(f, "\n  boxes      {}", doc.boxes.len())?;
		let total: u32 = doc.placement_nodes().iter().map(|n| n.share).sum();
		for (name, entry) in &doc.boxes {
			writeln!(
				f,
				"    {name:<8} {:<7} {:<9} share {:<4} {}{}{}",
				entry.tier().as_str(),
				entry.household,
				entry.share,
				placement_of(entry, total),
				if entry.pin.is_empty() {
					String::new()
				} else {
					format!("  pin {}", entry.pin.join(", "))
				},
				if entry.key == self.me {
					"  \u{2190} this box"
				} else {
					""
				}
			)?;
			match entry.at.is_empty() {
				true => writeln!(
					f,
					"             no address \u{2014} nobody dials it; it dials out"
				)?,
				false => writeln!(f, "             at {}", entry.at.join(", "))?,
			}
		}

		// Effective policy: the defaults line is the floor, and each dataset
		// line is that dataset's overrides already merged over it.
		writeln!(
			f,
			"\n  datasets   named bare; write names the box that holds the history"
		)?;
		if doc.datasets.is_empty() {
			writeln!(
				f,
				"             no overrides \u{2014} every dataset follows the defaults."
			)?;
		}
		for dataset in doc.datasets.keys() {
			writeln!(
				f,
				"    {dataset:<12} {}",
				policy_line(&doc.policy_for(dataset))
			)?;
		}
		writeln!(f, "  defaults   {}", policy_line(&doc.dataset_defaults))?;

		write!(f, "\n  epoch {}", doc.epoch)
	}
}

/// The friendly answer. A box with no doc is not broken and must not read
/// as though it were: single-node is the shape every family starts in, and
/// most stay in.
struct Unfederated<'a>(&'a Path);

impl fmt::Display for Unfederated<'_> {
	fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
		writeln!(
			f,
			"This box isn't federated yet \u{2014} no record at {:?}.",
			self.0
		)?;
		writeln!(
			f,
			"\nThat is a federation of zero, and everything is local: ids are \
			 minted\nhere, blobs stay here, nothing routes anywhere else. It is \
			 exactly how\na single box has always worked."
		)?;
		write!(
			f,
			"\nA record arrives one of three ways: first boot writes an epoch-1 one \
			 for a\nnew household, `talebox doc init` writes one for a box that \
			 already has a\npool, and the join ceremony delivers the family's."
		)
	}
}

// ── init ───────────────────────────────────────────────────────────────

fn init(args: InitArgs) -> PoolResult<()> {
	let pool = args.doc.open_pool()?;
	let household = args
		.household
		.clone()
		.unwrap_or_else(|| POOL_HOUSEHOLD.clone());
	// A box set up by hand has no first boot to ask it, so `--addr` is where
	// it says where it can be reached: the same value into the same place
	// `TALEBOX_ADDR` puts it, so the record has one reader
	// (`first_boot::my_addrs`) however the door was named.
	if let Some(addr) = args.addr.as_deref() {
		unsafe { std::env::set_var("TALEBOX_ADDR", addr) };
	}
	match bootstrap(
		&pool,
		&household,
		&args.doc.root_secret(),
		&args.doc.root_public(),
		crate::first_boot::my_addrs(),
	)? {
		Bootstrapped::Already { node, epoch } => Err(PoolError::Refused(format!(
			"This box already has a record at epoch {epoch}{}. `doc init` \
			 writes the first one and refuses to overwrite a federation \u{2014} \
			 overwriting one is how a node forgets its peers.\n\
			 To change the doc, edit it and sign it:\n  \
			 talebox doc show --body > doc.toml\n  \
			 (edit)\n  \
			 talebox doc sign --file doc.toml",
			match node {
				Some(name) => format!(", in which this box is '{name}'"),
				None => String::new(),
			}
		))),
		Bootstrapped::Written(report) => {
			println!("{report}");
			Ok(())
		},
	}
}

/// The result of asking a box to write its first doc.
pub enum Bootstrapped {
	/// A doc is already in force and nothing was written. Not an error
	/// here: first boot runs every boot and must be quiet on the second.
	Already {
		node: Option<String>,
		epoch: u64,
	},
	Written(Bootstrap),
}

/// The epoch-1 doc, and the family root key that signed it.
pub struct Bootstrap {
	/// One quint, derived from the node key — and the prefix of every ID
	/// this box will ever mint.
	pub node: String,
	pub household: String,
	pub epoch: u64,
	pub root_pk: [u8; 32],
	pub root_secret: PathBuf,
	pub root_public: PathBuf,
	/// Was the root key minted just now? A `false` here on first boot means
	/// the box already held the pen.
	pub minted: bool,
	/// Where a peer dials this box — what its own entry lists
	/// (`first_boot::my_addrs`). Never empty: [`bootstrap`] refuses a box that
	/// knows no door, because the record's own check refuses one nobody can
	/// dial (a family of one no client reaches).
	pub addrs: Vec<String>,
	/// The TOML body, exactly as signed.
	pub body: String,
}

/// Writes "a federation of one" — in fact rather than in spirit.
///
/// Shared by first boot and `doc init` so there is one implementation of
/// what a founding box does: mint the root key if it has none, name itself
/// from its node key, and sign epoch 1. Idempotent by refusal, not by
/// overwrite — a box that already holds a doc gets [`Bootstrapped::Already`]
/// and keeps every peer it knows about.
pub fn bootstrap(
	pool: &Pool,
	household: &str,
	root_secret: &Path,
	root_public: &Path,
	addrs: Vec<String>,
) -> PoolResult<Bootstrapped> {
	let minted = !root_secret.is_file();
	let key = RootKey::load_or_mint(root_secret, root_public)?;
	let fed = Fed::open(pool.root(), key.public())?;
	if let Some(doc) = fed.doc() {
		return Ok(Bootstrapped::Already {
			node: doc
				.node_by_key(&pool.node_public())
				.map(|(name, _)| name.to_string()),
			epoch: doc.epoch,
		});
	}
	if addrs.is_empty() {
		// `Doc::check` says the same thing in the record's words. A person at
		// a terminal needs the knob that fixes it, not the rule it broke.
		return Err(no_address());
	}
	let node = Doc::node_name(&pool.node_public());
	let doc = Doc::bootstrap_at(&node, pool.node_public(), household, addrs.clone());
	// `Fed::sign` sets the epoch to `seen + 1`, so a box whose fence
	// survived a wiped doc comes back above it rather than at 1.
	let signed = fed.sign(&key, &doc)?;
	Ok(Bootstrapped::Written(Bootstrap {
		node,
		household: household.to_string(),
		epoch: signed.parse()?.epoch,
		root_pk: key.public(),
		root_secret: root_secret.to_path_buf(),
		root_public: root_public.to_path_buf(),
		minted,
		addrs,
		body: signed.doc,
	}))
}

/// The refusal a box with no address meets on the founding path.
///
/// `Doc::check` says the same thing in the record's words, and
/// [`bootstrap`] would raise it after minting the root key. First boot wants
/// it *before* it asks a human anything and before it mints a single key, so
/// the sentence lives here once and both callers say it identically. It says
/// what an address is *for* first — the record is what your phone and any
/// other box dial to find this box — and the knob that fixes it second.
pub(crate) fn no_address() -> PoolError {
	PoolError::Refused(
		"This box doesn't know its own address yet, and the record it has to \
		 sign needs one box anyone can dial \u{2014} where your phones and other boxes \
		 reach it. Set TALEBOX_ADDR to that front door (or bind this box's own \
		 door to a host, not a wildcard), then run this again."
			.into(),
	)
}

impl fmt::Display for Bootstrap {
	fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
		writeln!(f, "wrote the first record \u{2014} epoch {}", self.epoch)?;
		writeln!(
			f,
			"  this box   {}, household {}, root tier",
			self.node, self.household
		)?;
		match self.addrs.is_empty() {
			false => writeln!(f, "  address    {}", self.addrs.join(", "))?,
			true => writeln!(
				f,
				"  address    none yet \u{2014} set TALEBOX_ADDR to the front door other boxes \
				 dial, or sign one in"
			)?,
		}
		writeln!(
			f,
			"  root key   {} at {:?}",
			if self.minted { "minted" } else { "found" },
			self.root_secret
		)?;
		writeln!(f, "  root       {}", hex::encode(self.root_pk))?;
		writeln!(f, "  verify with {:?}", self.root_public)?;
		writeln!(f, "\n  the body, as signed:")?;
		for line in self.body.lines() {
			writeln!(f, "    {line}")?;
		}
		write!(f, "\n{ESCROW_THE_ROOT}")
	}
}

/// Said wherever a root key is minted. The kit is only as good as its
/// worst gap, and this is the gap that leaves a family with all its photos
/// and no way to say who is in the family.
const ESCROW_THE_ROOT: &str = "\
	Escrow it: `talebox escrow seal`. A recovery kit that restores the\n\
	estate but not root.k restores everything except the ability to say\n\
	who is in the federation.";

// ── sign ───────────────────────────────────────────────────────────────

fn sign(args: SignArgs) -> PoolResult<()> {
	let pool = args.doc.open_pool()?;
	let secret = args.doc.root_secret();
	let key = RootKey::load(&secret)?
		.ok_or_else(|| not_the_root(&pool.fed_dir().join(DOC_FILE), &secret))?;

	// The public half on disk wins: it is what this box verifies with, so
	// signing against anything else would produce a doc the box itself
	// refuses on the next reload.
	let root_pub_path = args.doc.root_public();
	let root = read_key32(&root_pub_path)?.unwrap_or_else(|| key.public());
	let fed = Fed::open(pool.root(), root)?;
	let old = fed.doc();

	let next = match &args.file {
		// `Doc::from_toml` runs `Doc::check`, so a doc that names a node
		// twice or misspells a cap is refused here — before the signature,
		// before the write, before any peer could ever see it.
		Some(path) => Doc::from_toml(
			&fs::read_to_string(path).map_err(|e| PoolError::Io(format!("{path:?}: {e}")))?,
		)?,
		None => match &old {
			Some(doc) => (**doc).clone(),
			None => {
				return Err(PoolError::NotFound(format!(
					"No record in force at {:?}, so there is nothing to \
					 re-sign. `talebox doc init` writes the first one; `doc sign \
					 --file <doc.toml>` signs one you wrote.",
					fed.dir()
				)));
			},
		},
	};

	let changes = diff(old.as_deref(), &next);
	let signed = fed.sign(&key, &next)?;
	let epoch = signed.parse()?.epoch;
	println!("{}", SignReport {
		doc_path: fed.dir().join(DOC_FILE),
		root,
		root_secret: secret,
		was: old.map(|d| d.epoch),
		epoch,
		boxes: next.boxes.len(),
		changes,
	});
	Ok(())
}

/// Why this box can't sign, and who can.
///
/// A missing root key is not a misconfiguration — it is the federation
/// working. Exactly one box holds the pen, and a refusal that only says
/// "not found" sends a human hunting for a bug instead of walking to the
/// other machine. So the doc on disk is read (unverified: this is a name,
/// not a decision) and the root-tier nodes are named.
fn not_the_root(doc_path: &Path, secret: &Path) -> PoolError {
	let who = match read_envelope(doc_path)
		.and_then(|r| r.ok())
		.map(|s| s.parse())
	{
		Some(Ok(doc)) => {
			let roots: Vec<String> = doc
				.boxes
				.iter()
				.filter(|(_, entry)| entry.tier() == Tier::Root)
				.map(|(name, entry)| match entry.at.is_empty() {
					true => name.to_string(),
					false => format!("{name} ({})", entry.at.join(", ")),
				})
				.collect();
			match roots.is_empty() {
				true => "This doc names no root-tier node at all, which means the \
				         key that signed it is off this federation entirely \u{2014} \
				         in a recovery kit, most likely."
					.to_string(),
				false => format!("Sign it on {}.", roots.join(", ")),
			}
		},
		_ => "This box has no readable doc either, so there is nothing to \
		      re-sign. Whichever box runs `talebox doc init` mints the root key \
		      and becomes the one that signs."
			.to_string(),
	};
	PoolError::Refused(format!(
		"No family root key at {secret:?}, so this box cannot sign a placement \
		 doc.\nThat is the design, not a gap: the doc decides who is in the \
		 federation,\nso exactly one box holds the pen.\n\n{who}\n\n\
		 If this box is meant to be that one, the key comes back out of the \
		 recovery\nkit: `talebox escrow open <family.tale> --out <dir>`."
	))
}

struct SignReport {
	doc_path: PathBuf,
	root: [u8; 32],
	root_secret: PathBuf,
	was: Option<u64>,
	epoch: u64,
	boxes: usize,
	changes: Vec<String>,
}

impl fmt::Display for SignReport {
	fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
		match self.was {
			Some(was) => writeln!(
				f,
				"signed the record \u{2014} epoch {was} \u{2192} {}",
				self.epoch
			)?,
			None => writeln!(f, "signed the record \u{2014} epoch {}", self.epoch)?,
		}
		writeln!(
			f,
			"  root       {}  ({:?})",
			hex::encode(self.root),
			self.root_secret
		)?;
		writeln!(f, "  written    {:?}", self.doc_path)?;
		writeln!(f, "  boxes      {}", self.boxes)?;
		writeln!(f, "\n  what you just signed:")?;
		if self.changes.is_empty() {
			writeln!(
				f,
				"    nothing changed \u{2014} the same doc at a new epoch. That is how \
				 you\n    fence a peer: anything still holding epoch {} is behind now \
				 and\n    will be handed this one.",
				self.epoch.saturating_sub(1)
			)?;
		}
		for change in &self.changes {
			writeln!(f, "    {change}")?;
		}
		write!(f, "\n  The peers don't have it yet: `talebox doc push`.")
	}
}

/// What a human is about to put their name on.
///
/// "Epoch 4" tells you nothing; "kilim is a member now, and `chunk`
/// moved to it" tells you everything. The empty diff is itself an answer —
/// see [`SignReport`].
fn diff(old: Option<&Doc>, new: &Doc) -> Vec<String> {
	let blank = Doc::default();
	let old = old.unwrap_or(&blank);
	let mut out = vec![];

	let names: BTreeSet<&String> = old.boxes.keys().chain(new.boxes.keys()).collect();
	for name in names {
		match (old.boxes.get(name), new.boxes.get(name)) {
			(None, Some(now)) => out.push(format!(
				"+ box {name} ({}, household {}, share {})",
				now.tier().as_str(),
				now.household,
				now.share
			)),
			(Some(was), None) => out.push(format!(
				"- box {name} (was {}, household {})",
				was.tier().as_str(),
				was.household
			)),
			(Some(was), Some(now)) => box_diff(name, was, now, &mut out),
			(None, None) => {},
		}
	}

	let datasets: BTreeSet<&String> =
		old.datasets.keys().chain(new.datasets.keys()).collect();
	for dataset in datasets {
		let was_owner = old.owner_of(dataset).unwrap_or_default();
		let now_owner = new.owner_of(dataset).unwrap_or_default();
		if was_owner != now_owner {
			out.push(match (was_owner.is_empty(), now_owner.is_empty()) {
				(true, _) => format!("+ writer {dataset} \u{2192} {now_owner}"),
				(_, true) => format!("- writer {dataset} was {was_owner}"),
				_ => format!("~ writer {dataset} {was_owner} \u{2192} {now_owner}"),
			});
		}
		let was_policy = old.datasets.get(dataset);
		let now_policy = new.datasets.get(dataset);
		if was_policy != now_policy {
			out.push(format!(
				"~ policy {dataset} {} \u{2192} {}",
				was_policy
					.map(|_| policy_line(&old.policy_for(dataset)))
					.unwrap_or_else(|| "default".into()),
				now_policy
					.map(|_| policy_line(&new.policy_for(dataset)))
					.unwrap_or_else(|| "default".into())
			));
		}
	}

	if old.dataset_defaults != new.dataset_defaults {
		out.push(format!(
			"~ defaults {} \u{2192} {}",
			policy_line(&old.dataset_defaults),
			policy_line(&new.dataset_defaults)
		));
	}
	out
}

fn box_diff(name: &str, was: &BoxEntry, now: &BoxEntry, out: &mut Vec<String>) {
	if was.key != now.key {
		out.push(format!(
			"~ box {name} box key replaced \u{2014} its old heads stop verifying"
		));
	}
	if was.tier() != now.tier() {
		out.push(format!(
			"~ box {name} {} \u{2192} {}",
			was.tier().as_str(),
			now.tier().as_str()
		));
	}
	if was.household != now.household {
		out.push(format!(
			"~ box {name} household {} \u{2192} {}",
			was.household, now.household
		));
	}
	if was.share != now.share {
		out.push(format!(
			"~ box {name} share {} \u{2192} {}{}",
			was.share,
			now.share,
			if now.share == 0 { " (draining)" } else { "" }
		));
	}
	if was.at != now.at {
		out.push(format!(
			"~ box {name} at [{}] \u{2192} [{}]",
			was.at.join(" "),
			now.at.join(" ")
		));
	}
	if was.pin != now.pin {
		out.push(format!(
			"~ box {name} pins {} \u{2192} {}",
			was.pin.len(),
			now.pin.len()
		));
	}
}

// ── publish ────────────────────────────────────────────────────────────

/// `talebox doc publish` — the publisher task's errand, run once, now.
///
/// It reads the same `TALEBOX_DIRECTORY_PUBLISH` and makes the same PUTs, so
/// a human debugging a directory sees exactly what the task would send. A
/// `409` still adopts the held record: watching the box take home a newer
/// epoch is the useful half of running this by hand.
fn publish(args: PushArgs) -> PoolResult<()> {
	let pool = args.doc.open_pool()?;
	let root = Fed::root_public(&args.doc.root_public())?;
	let fed = Fed::open(pool.root(), root)?;
	let Some(signed) = fed.signed()? else {
		return Err(PoolError::NotFound(format!(
			"No record in force at {:?} \u{2014} there is nothing to publish. \
			 `talebox doc show` says what this box is.",
			fed.dir()
		)));
	};
	let bases = crate::directory::publish_bases();
	if bases.is_empty() {
		return Err(PoolError::NotFound(
			"No directories are configured \u{2014} set TALEBOX_DIRECTORY_PUBLISH to a \
			 comma-separated list of base URLs, e.g. https://talebox.dev. Nothing \
			 here hard-codes trust in one."
				.into(),
		));
	}
	println!(
		"Publishing epoch {} to {} director{}:",
		signed.epoch()?,
		bases.len(),
		if bases.len() == 1 { "y" } else { "ies" }
	);
	print!("{}", crate::directory::publish_now(&fed, &signed, &bases)?);
	Ok(())
}

// ── push ───────────────────────────────────────────────────────────────

fn push(args: PushArgs) -> PoolResult<()> {
	let pool = args.doc.open_pool()?;
	// Required, not optional: pushing a doc this box never verified would
	// make it a relay for whatever landed in its fed/ folder.
	let root = Fed::root_public(&args.doc.root_public())?;
	let fed = Fed::open(pool.root(), root)?;
	let (Some(doc), Some(signed)) = (fed.doc(), fed.signed()?) else {
		return Err(PoolError::NotFound(format!(
			"No record in force at {:?} \u{2014} there is nothing to push. \
			 `talebox doc show` says what this box is.",
			fed.dir()
		)));
	};
	let me = doc
		.node_by_key(&pool.node_public())
		.map(|(n, _)| n.to_string());
	let key = WireKey::load(&args.doc.node_key())?;
	println!(
		"{}",
		deliver(
			me.as_deref(),
			&doc,
			&signed,
			&key,
			&fed.dir().join(DOC_FILE)
		)
	);
	Ok(())
}

/// **The wire's seam, cashed in.**
///
/// Dials every peer the doc names and hands it
/// [`common::wire::Wire::Doc`], reporting what each one answered. The dial,
/// the handshake and the encoding are [`crate::fed`]'s — the identical code
/// the node's persistent connections use, so there is one transport and not
/// a second one that only the CLI exercises.
///
/// ## Why this one gets a runtime
///
/// The rest of this module is synchronous on purpose: a doc is a file, a
/// signature and a fence, and none of the three want a runtime spun up
/// under them. Delivery is the exception, because delivery is a socket. The
/// runtime is built here, used, and dropped — `main.rs` still runs `doc`
/// without one.
///
/// A **current-thread** runtime, not the multi-thread one `serve` builds: a
/// handful of short connections is not work to spread across cores, and a
/// CLI that spawns one worker per core to say hello to two peers is a CLI
/// that looks broken in `top`.
///
/// ## Why not the node's `WireHandle`
///
/// `talebox doc push` is its own process. It cannot reach a running node's
/// handle, and inventing an IPC channel so it could would be a second
/// delivery path to keep honest forever. One short-lived connection per
/// peer is also what a human running a ceremony wants: a per-peer answer,
/// now, rather than a fire-and-forget onto a broadcast.
fn deliver(
	me: Option<&str>,
	doc: &Doc,
	signed: &SignedDoc,
	key: &WireKey,
	on_disk: &Path,
) -> PushReport {
	let peers = match dialing(crate::fed::deliver(me, doc, signed, key)) {
		Ok(peers) => peers,
		// A box that cannot build a runtime cannot dial anybody, and saying
		// so per peer beats failing the whole command: the doc is signed and
		// on disk either way, and the fallback below still applies.
		Err(why) => doc
			.boxes
			.keys()
			.filter(|name| Some(name.as_str()) != me)
			.map(|name| (name.clone(), Err(why.clone())))
			.collect(),
	};
	PushReport {
		epoch: doc.epoch,
		sig: signed.sig,
		peers,
		on_disk: on_disk.to_path_buf(),
	}
}

/// Runs one future on a runtime built for it and thrown away again — the
/// one place in this module that has one, and the one place it is explained.
///
/// A **current-thread** runtime, not the multi-thread one `serve` builds: a
/// handful of short connections is not work to spread across cores, and a
/// CLI that spawns one worker per core to say hello to two peers is a CLI
/// that looks broken in `top`.
fn dialing<F: std::future::Future>(future: F) -> Result<F::Output, String> {
	tokio::runtime::Builder::new_current_thread()
		.enable_all()
		.build()
		.map(|runtime| runtime.block_on(future))
		.map_err(|err| format!("no runtime to dial with: {err}"))
}

/// What each peer said, in the doc's order.
struct PushReport {
	epoch: u64,
	sig: [u8; 64],
	/// `Ok` is the peer's own words about where it ended up — its address
	/// and the epoch it confirmed. `Err` is why it didn't take it, which is
	/// the half a human acts on.
	peers: Vec<(String, Result<String, String>)>,
	on_disk: PathBuf,
}

impl fmt::Display for PushReport {
	fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
		writeln!(
			f,
			"push record \u{2014} epoch {}, sig {}\u{2026}",
			self.epoch,
			&hex::encode(self.sig)[..8]
		)?;
		if self.peers.is_empty() {
			return write!(
				f,
				"  peers      none \u{2014} a federation of one has nobody to tell.\n  \
				 Nothing to do, and nothing wrong."
			);
		}
		let took = self.peers.iter().filter(|(_, r)| r.is_ok()).count();
		writeln!(f, "  peers      {} of {}", took, self.peers.len())?;
		for (name, result) in &self.peers {
			match result {
				Ok(what) => writeln!(f, "    {name:<7}  \u{2713} {what}")?,
				Err(why) => writeln!(f, "    {name:<7}  \u{2717} {why}")?,
			}
		}
		if took == self.peers.len() {
			return Ok(());
		}
		// **A peer that didn't answer is not a peer that stays behind.** Say
		// so, or a human re-runs this in a loop waiting for a green line that
		// the beacon is already going to produce without them.
		write!(
			f,
			"\n  The ones that didn't answer aren't stuck: every peer beacons its\n  \
			 doc epoch, and a node behind is handed the doc on sight \u{2014} so they\n  \
			 take it as soon as they are reachable. This push is the fast path,\n  \
			 not the only one.\n\n  \
			 A box that will never dial in takes it as a file: copy {:?} into\n  \
			 the peer's own <pool>/fed/, and it reads and fences on it at boot.",
			self.on_disk
		)
	}
}

// ── checkout ─────────────────────────────────────────────────────

/// The doc a checkout would sign, and the two names it moves the pen
/// between. Worked out before anything is minted, so every refusal a human
/// can hit without a network happens before an epoch is spent.
#[derive(Clone, Debug)]
pub struct Move {
	pub dataset: String,
	/// Who holds the pen now — [`Doc::owner_of`], the one `write` rule.
	pub from: String,
	pub to: String,
	/// The whole next doc, epoch not yet set.
	pub next: Doc,
}

/// **Everything a checkout can refuse before it dials.**
///
/// Separated from [`checkout`] because these are decisions about a document
/// and not about a network, and a decision about a document should be a test
/// rather than a thing discovered on a live federation. In order: is that a
/// dataset name, is `to` enrolled, can `to` actually serve, is there a pen to
/// move, and is it already where it is going.
pub fn plan_move(doc: &Doc, dataset: &str, to: &str) -> PoolResult<Move> {
	Heads::check_name(dataset)?;

	let Some(entry) = doc.node(to) else {
		return Err(PoolError::Refused(format!(
			"'{to}' is not a box in this record, so it cannot hold a pen. Enrol it \
			 first \u{2014} the join ceremony is `talebox join`, or the invite screen in \
			 auth's admin."
		)));
	};
	// Serving means unsealing. A blind holder holds ciphertext and has no
	// family key to turn it back into anything, so an owner it cannot read is
	// a dataset nobody can write and nobody can serve — refused here rather
	// than discovered as a dead dataset after the epoch is signed.
	if !entry.serves() {
		return Err(PoolError::Refused(format!(
			"'{to}' is a {} \u{2014} it holds ciphertext and has no key to unseal it \
			 with, so it cannot be the writer. Writing means serving reads and \
			 accepting writes in plaintext.\nGive it the member tier first, or pick \
			 a box that already has it.",
			entry.tier().as_str()
		)));
	}

	let Some(from) = doc.owner_of(dataset) else {
		return Err(PoolError::Refused(format!(
			"'{dataset}' has no writer in this record, so there is no pen to move. \
			 A dataset no `write` names one box for is local everywhere, which is \
			 chapter 2 and works fine."
		)));
	};
	if from == to {
		return Err(PoolError::Refused(format!(
			"'{to}' already holds '{dataset}'. Nothing to do, and a record signed to \
			 say so would fence every peer for no reason."
		)));
	}

	let mut next = doc.clone();
	next.datasets.entry(dataset.to_owned()).or_default().write =
		Some(Write::Boxes(vec![to.to_owned()]));

	Ok(Move {
		dataset: dataset.to_owned(),
		from: from.to_owned(),
		to: to.to_owned(),
		next,
	})
}

/// **The ceremony.** Mints epoch+1 with the pen in its new hand, delivers it
/// to the hand it came out of, and only then writes anything down.
///
/// The order is the whole thing, and it reads backwards from every other
/// subcommand on purpose. [`Fed::sign`] signs *and accepts*, which is right
/// for `doc sign` — the box fences itself by its own signature — and wrong
/// here: a refused flip must leave no trace at all, or the next `doc push`
/// hands the peers a pen move a human already declined. So the envelope is
/// minted by hand at the planned doc's epoch + 1, carried to the old owner,
/// and handed to [`Fed::accept_from_base`] only once that one has said, in
/// its own beacon, that it read it — *from the base it was planned on*: an
/// approval that took the epoch meanwhile (a click in auth, a `doc sign`
/// beside this) refuses the checkout instead of meeting it at the tiebreak,
/// which either dropped that enrollment or refused this after the old owner
/// had already taken it ([`Raced`] is that refusal).
///
/// `--dead` skips the dial: a corpse has nobody to confirm, and dialing it
/// anyway cost fifteen seconds an address before the human's word was
/// taken. It is not a quieter flip: the report says out loud what was
/// attested and what happens if the attestation was wrong, because a human
/// who types it once and gets silence will type it every time.
pub fn checkout(args: CheckoutArgs) -> PoolResult<CheckoutReport> {
	let pool = args.doc.open_pool()?;
	// Required, not optional: the doc this box is about to amend has to be
	// one it verified, or the ceremony is amending a stranger's federation.
	let root = Fed::root_public(&args.doc.root_public())?;
	let fed = Fed::open(pool.root(), root)?;
	let Some(doc) = fed.doc() else {
		return Err(PoolError::NotFound(format!(
			"No record in force at {:?}, so there is no pen to move. `talebox \
			 doc show` says what this box is.",
			fed.dir()
		)));
	};
	let me = doc
		.node_by_key(&pool.node_public())
		.map(|(n, _)| n.to_string());
	let plan = plan_move(&doc, &args.dataset, &args.to)?;
	let node_key = WireKey::load(&args.doc.node_key())?;
	let on_disk = fed.dir().join(DOC_FILE);

	// A dry run has no signed doc to deliver and must not mint one to find
	// out whether it could, so it asks the weaker question a handshake can
	// answer: is that box up, enrolled, and holding the key the doc names.
	if args.dry_run {
		let fenced = match fenced_here(&plan, me.as_deref()) {
			Some(how) => Ok(how),
			None => {
				dialing(crate::fed::reachable(&plan.from, &doc, &node_key)).unwrap_or_else(Err)
			},
		};
		return Ok(CheckoutReport {
			dataset: plan.dataset,
			from: plan.from,
			to: plan.to,
			// The epoch it *would* mint, from the fence rather than from the
			// doc: a box whose fence outran a wiped doc comes back above it.
			epoch: fed.seen_epoch() + 1,
			dead: args.dead,
			dry_run: true,
			fenced,
			peers: vec![],
			on_disk,
		});
	}

	let secret = args.doc.root_secret();
	let key = RootKey::load(&secret)?.ok_or_else(|| not_the_root(&on_disk, &secret))?;
	if key.public() != root {
		return Err(PoolError::Signature(
			"That root key isn't this federation's root",
		));
	}
	// `Fed::sign`'s prelude, spelled out because this one must not accept
	// what it signs until the fence lands. Two epochs, two jobs: `epoch`
	// is the fence and has nothing to do with a head's `key_epoch`. Planned
	// on the doc in force when this command started — `plan` came off `doc`
	// — and refused before a dial if the fence has moved since.
	let base = doc.epoch;
	let seen = fed.seen_epoch();
	if seen != base {
		return Err(PoolError::Refused(format!(
			"The record moved to epoch {seen} while this checkout was being \
			 planned (it started from epoch {base}). Nothing was signed \u{2014} run it \
			 again from the doc in force."
		)));
	}
	let mut next = plan.next.clone();
	next.format = DOC_FORMAT;
	next.epoch = base + 1;
	let signed = SignedDoc::sign(&key, &next)?;

	let here = fenced_here(&plan, me.as_deref());
	let fenced = match &here {
		// This box: fenced on disk by the accept below — and, first, in the
		// node that is actually acking writes here, if one is running.
		Some(how) => match nudge_node_here(&signed, &next, &args.doc.node_key()) {
			Nudged::Took(epoch) => Ok(format!(
				"{how}; the node running here took it and is on epoch {epoch}"
			)),
			Nudged::Nobody(why) => Ok(format!(
				"{how}; nothing is running here to tell ({why}) \u{2014} the node takes \
				 the doc at boot"
			)),
			Nudged::Refused(why) => Err(format!(
				"the node running on this box didn't take the doc \u{2014} {why}"
			)),
		},
		// A corpse has nobody to confirm: attested dead, the old owner is not
		// dialed at all — not dialed-and-ignored.
		None if args.dead => Err(format!(
			"'{}' is attested dead, so it was not dialed",
			plan.from
		)),
		None => dialing(crate::fed::fence_owner(
			&plan.from, &next, &signed, &node_key,
		))
		.unwrap_or_else(Err),
	};
	if let Err(why) = &fenced
		&& !args.dead
	{
		// Nothing was written and nothing is kept: `signed` goes out of
		// scope here, `fed` was never told about it, and the doc on disk is
		// the one that was in force when this command started.
		return Err(PoolError::Refused(
			Undeliverable {
				dataset: &plan.dataset,
				from: &plan.from,
				to: &plan.to,
				epoch: next.epoch,
				why,
			}
			.to_string(),
		));
	}

	// It takes force here **from the base it was planned on**. An approval
	// that landed while the old owner was confirming signed this same epoch;
	// accepted by epoch alone the two met at the tiebreak, which either
	// dropped that enrollment or refused this after the old owner had taken
	// it. Refused here instead, the approval stands, and the refusal says
	// who is holding a doc that never took force.
	if let Err(err) = fed.accept_from_base(&signed, base) {
		return Err(match err {
			PoolError::Refused(why) => PoolError::Refused(
				Raced {
					dataset: &plan.dataset,
					from: &plan.from,
					to: &plan.to,
					epoch: next.epoch,
					told: here.is_none() && fenced.is_ok(),
					why: &why,
				}
				.to_string(),
			),
			other => other,
		});
	}
	// The old owner already has it, or was attested dead; everybody else is
	// an ordinary push, and the ones that don't answer are handed it by
	// `fence_by_delivery` on their next beacon.
	let peers = match dialing(crate::fed::deliver_except(
		me.as_deref(),
		&[plan.from.as_str()],
		&next,
		&signed,
		&node_key,
	)) {
		Ok(peers) => peers,
		Err(why) => next
			.boxes
			.keys()
			.filter(|name| Some(name.as_str()) != me.as_deref() && **name != plan.from)
			.map(|name| (name.clone(), Err(why.clone())))
			.collect(),
	};

	Ok(CheckoutReport {
		dataset: plan.dataset,
		from: plan.from,
		to: plan.to,
		epoch: next.epoch,
		dead: args.dead,
		dry_run: false,
		fenced,
		peers,
		on_disk,
	})
}

/// **The quiet case: the old owner is this box.**
///
/// Checking your own dataset out to another node before a trip needs no
/// delivery to any *peer* — [`Fed::accept`] fences this process before the
/// command returns, so the pen is put down by the same act that signs it
/// away. It is also the common case, and a ceremony that dialed a peer to
/// tell itself something would refuse the most ordinary checkout there is
/// whenever the household link happened to be down.
///
/// The one thing there *is* to tell is the node running on this box, and
/// [`nudge_node_here`] does that over loopback. `None` means there is a
/// peer to tell, and the answer is a socket's.
fn fenced_here(plan: &Move, me: Option<&str>) -> Option<String> {
	(me == Some(plan.from.as_str())).then(|| {
		format!(
			"'{}' is this box \u{2014} accepting the doc here fences it, with no peer to \
			 deliver to",
			plan.from
		)
	})
}

/// What the node running on this box said to the doc it was handed.
enum Nudged {
	/// It took it, and is on this epoch — the fence is armed in the process
	/// that acks writes.
	Took(u64),
	/// Nothing answered the door: no node is running here, or the one that
	/// is has no wire mounted. The doc on disk is the fence; it is read at
	/// boot.
	Nobody(String),
	/// A node answered and didn't take it, or couldn't be asked. Not a
	/// fence.
	Refused(String),
}

/// How long the node on this box gets to take a doc handed to it over
/// loopback. Its `take_doc` is a verify and two file writes; a door that
/// doesn't answer in this long is a door nobody should wait on.
const NUDGE_SECS: u64 = 15;

/// **The other half of the quiet case: the node on this box, now.**
///
/// [`fenced_here`] fences the *CLI* — `Fed::accept` writes the doc and the
/// fence file, and this process is done. The node running beside it, the
/// one acking writes into the dataset, re-read the doc on its beacon
/// cadence: for up to twenty seconds it kept accepting writes into a
/// dataset the pen had already left, and its re-read ran neither the
/// session close nor the demotion a doc off the wire gets (FED-4a).
///
/// So the doc is handed to it first, through the door it already keeps
/// for a carried doc — the union plane's gossip exchange, where a doc in a
/// pocket goes through `Node::take_doc`: the accept, the session close,
/// the demotion — signed with this box's own node key, which the doc
/// enrolls like any other. Its answer carries the doc it now holds; the
/// epoch on that is the confirmation, exactly as a peer's beacon is for
/// [`crate::fed::fence_owner`]. The wire itself cannot carry this: a
/// handshake refuses a peer proving our own key, by design.
fn nudge_node_here(signed: &SignedDoc, next: &Doc, node_key: &Path) -> Nudged {
	let door = local_door();
	let key = match common::blob::BlobKey::load(node_key) {
		Ok(key) => key,
		Err(err) => return Nudged::Refused(err.to_string()),
	};
	let path = crate::union::gossip_path();
	let bundle = client::pocket::Bundle {
		doc: serde_json::to_value(signed).ok(),
		..Default::default()
	};
	let body = match serde_json::to_vec(&bundle) {
		Ok(body) => body,
		Err(err) => return Nudged::Refused(format!("encoding the doc: {err}")),
	};
	let auth = key.authorize("POST", &path, pool::now_secs()).header();
	let answered = dialing(async {
		tokio::time::timeout(
			std::time::Duration::from_secs(NUDGE_SECS),
			crate::blob::Http::fetch(&door, "POST", &path, Some(auth), body),
		)
		.await
		.unwrap_or_else(|_| Err(format!("didn't answer within {NUDGE_SECS}s")))
	});
	let (status, answer) = match answered {
		Err(why) => return Nudged::Refused(why),
		Ok(Err(why)) => return Nudged::Nobody(format!("{door}: {why}")),
		Ok(Ok(v)) => v,
	};
	if status == axum::http::StatusCode::NOT_FOUND {
		return Nudged::Nobody(format!("{door} has no wire mounted"));
	}
	if status != axum::http::StatusCode::OK {
		return Nudged::Refused(format!(
			"{door} answered {status}: {}",
			String::from_utf8_lossy(&answer).trim()
		));
	}
	let epoch = serde_json::from_slice::<client::pocket::Bundle>(&answer)
		.ok()
		.and_then(|b| b.doc)
		.and_then(|doc| serde_json::from_value::<SignedDoc>(doc).ok())
		.and_then(|signed| signed.epoch().ok());
	match epoch {
		Some(epoch) if epoch >= next.epoch => Nudged::Took(epoch),
		Some(epoch) => Nudged::Refused(format!("it answered, and is still on epoch {epoch}")),
		None => Nudged::Refused("it answered without a doc".into()),
	}
}

/// Where the node on this box answers: `TALEBOX_WEB_SOCKET`'s port, on
/// loopback — the same variable the front door binds and first boot
/// announces, so there is one answer to "which port is the box on".
fn local_door() -> String {
	let socket = std::env::var("TALEBOX_WEB_SOCKET")
		.unwrap_or_else(|_| crate::first_boot::default_ports::WEB_SOCKET.into());
	let port = socket.rsplit(':').next().unwrap_or("80");
	format!("http://127.0.0.1:{port}")
}

/// What a checkout did, or would do.
#[derive(Clone, Debug)]
pub struct CheckoutReport {
	pub dataset: String,
	pub from: String,
	pub to: String,
	/// The epoch minted — or, on a dry run, the one that would be.
	pub epoch: u64,
	pub dead: bool,
	pub dry_run: bool,
	/// What the node losing the pen said. `Ok` on a real run means it
	/// beaconed the new epoch back; on a dry run it means it answered a
	/// handshake, which is a weaker claim and printed as one.
	pub fenced: Result<String, String>,
	/// Everybody else, in the doc's order — same shape as `doc push`.
	pub peers: Vec<(String, Result<String, String>)>,
	pub on_disk: PathBuf,
}

impl fmt::Display for CheckoutReport {
	fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
		if self.dry_run {
			writeln!(
				f,
				"dry run \u{2014} nothing signed, nothing written, no epoch spent"
			)?;
		} else {
			writeln!(f, "moved a pen \u{2014} epoch {}", self.epoch)?;
		}
		writeln!(
			f,
			"  {} \u{2014} {} \u{2192} {}",
			self.dataset, self.from, self.to
		)?;

		match (&self.fenced, self.dry_run) {
			(Ok(how), true) => writeln!(f, "  fence      reachable now \u{2014} {how}")?,
			(Ok(how), false) => writeln!(f, "  fence      {how}")?,
			(Err(why), true) => writeln!(
				f,
				"  fence      NOT reachable \u{2014} {why}\n             As it stands this \
				 flip would be refused. See below."
			)?,
			(Err(why), false) => writeln!(f, "  fence      not delivered \u{2014} {why}")?,
		}

		// `--dead` is never allowed to look like an ordinary success. A human
		// who types it once and gets a green line will type it every time.
		if self.dead && self.fenced.is_err() {
			writeln!(f, "\n{}", Attested {
				from: &self.from,
				signed: !self.dry_run,
			})?;
		} else if self.dead {
			writeln!(
				f,
				"  --dead     not needed \u{2014} the fence landed, so nothing was taken on \
				 your word."
			)?;
		}

		if self.dry_run {
			return write!(
				f,
				"\n  Nothing has happened yet. Run it without --dry-run to mint epoch \
				 {}.\n  A dry run asks whether '{}' answers a handshake; the real one \
				 asks\n  whether it beaconed the new epoch back, which is a stricter \
				 question\n  and the only one a fence is worth anything on.",
				self.epoch, self.from
			);
		}

		if self.peers.is_empty() {
			return write!(
				f,
				"  peers      nobody else to tell.\n\n  \
				 Clients holding '{}' open are dropped as each node reads this doc,\n  \
				 so apps reconnect and land on {}.",
				self.dataset, self.to
			);
		}
		let took = self.peers.iter().filter(|(_, r)| r.is_ok()).count();
		writeln!(f, "  peers      {} of {}", took, self.peers.len())?;
		for (name, result) in &self.peers {
			match result {
				Ok(what) => writeln!(f, "    {name:<7}  \u{2713} {what}")?,
				Err(why) => writeln!(f, "    {name:<7}  \u{2717} {why}")?,
			}
		}
		write!(
			f,
			"\n  Clients holding '{}' open are dropped as each node reads this doc,\n  \
			 so apps reconnect and land on {}. A peer that didn't answer is\n  \
			 handed the doc on its next beacon; a box that will never dial in\n  \
			 takes it as a file, from {:?}.",
			self.dataset, self.to, self.on_disk
		)
	}
}

/// **The refusal this whole subcommand exists for.**
///
/// A flip is safe because the node losing the pen *reads* the doc that takes
/// it: from that moment it serves reads and refuses writes, and there is one
/// pen. A flip signed while that node is unreachable has two nodes accepting
/// writes for the same dataset and no way for either to know — which is the
/// exact failure epochs exist to prevent, arrived at by ceremony instead of
/// by accident.
///
/// So it says the two ways out, and it says what the second one costs.
/// Partition and death look identical from here; only a human can tell them
/// apart, and this refusal exists to stop that judgment from staying
/// implicit.
struct Undeliverable<'a> {
	dataset: &'a str,
	from: &'a str,
	to: &'a str,
	epoch: u64,
	why: &'a str,
}

impl fmt::Display for Undeliverable<'_> {
	fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
		writeln!(
			f,
			"Refused: '{}' cannot be moved to {} while {} can't be told.",
			self.dataset, self.to, self.from
		)?;
		writeln!(f, "  {}", self.why)?;
		writeln!(
			f,
			"\nEpoch {} was signed and thrown away. Nothing was written, and the doc \
			 in\nforce is the one that was in force a moment ago \u{2014} {} still holds \
			 the pen.",
			self.epoch, self.from
		)?;
		writeln!(
			f,
			"\nA flip works by *delivery*: {} stops accepting writes when it reads the \
			 new\ndoc, and not before. Signing one it never reads leaves two boxes \
			 taking writes\nfor '{}', and the two histories only meet later.",
			self.from, self.dataset
		)?;
		writeln!(f, "\nTwo ways on, and they are not the same thing:")?;
		writeln!(
			f,
			"  1. Make {} reachable and run this again. Check that it is powered \
			 on,\n     that the link between the households is up, and that the doc \
			 lists an\n     address you can actually dial (`talebox doc show`). If \
			 this box's own\n     node is running and already wired to {}, a second \
			 connection from\n     the CLI is closed as a duplicate \u{2014} run the flip \
			 from auth's admin\n     screen instead, which signs on the wire that is \
			 already up.",
			self.from, self.from
		)?;
		write!(
			f,
			"  2. Attest that it is dead: re-run with --dead. Flipping away from a \
			 corpse\n     can't split a brain that isn't there. If it was merely \
			 asleep, it will\n     see the higher epoch when it wakes, fence itself, \
			 demote, and replay\n     its divergent tail as conflict copies \u{2014} \
			 nothing is lost silently, but\n     somebody has to sort it out by hand. \
			 Partition and death look the same\n     from here; only you can tell them \
			 apart."
		)
	}
}

/// **The refusal of a checkout the doc moved under.** Epoch+1 was minted
/// from the doc in force when the command started; by the time the old
/// owner had confirmed, something else — a click in auth, a `doc sign`
/// beside this — had signed that epoch. Nothing here is a tiebreak: the
/// other signature stands, this one is thrown away, and the one box that
/// may be holding it is named, because a box on a doc that never took force
/// stays there until a newer one reaches it.
struct Raced<'a> {
	dataset: &'a str,
	from: &'a str,
	to: &'a str,
	epoch: u64,
	/// The old owner confirmed the thrown-away doc — a peer, dialed. `false`
	/// when it is this box (nothing to hold) or was attested dead (not
	/// dialed).
	told: bool,
	why: &'a str,
}

impl fmt::Display for Raced<'_> {
	fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
		writeln!(
			f,
			"Refused: '{}' was not moved to {} \u{2014} the record moved under \
			 this checkout.",
			self.dataset, self.to
		)?;
		writeln!(f, "  {}", self.why)?;
		writeln!(
			f,
			"\nEpoch {} was signed and thrown away. Nothing was written here; the doc \
			 in\nforce is the one that landed meanwhile, and {} still holds the pen.",
			self.epoch, self.from
		)?;
		if self.told {
			writeln!(
				f,
				"{} confirmed a doc that never took force here \u{2014} it holds epoch {} \
				 until a\nnewer one reaches it.",
				self.from, self.epoch
			)?;
		}
		write!(
			f,
			"\nRun this again from the doc in force: the next epoch replaces the one \
			 thrown\naway, everywhere."
		)
	}
}

/// What `--dead` actually bought, said out loud.
struct Attested<'a> {
	from: &'a str,
	signed: bool,
}

impl fmt::Display for Attested<'_> {
	fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
		writeln!(
			f,
			"  --dead     you attested that {} is not coming back, and {}",
			self.from,
			match self.signed {
				true => "the pen moved on that word alone.",
				false => "it would have moved on that word alone.",
			}
		)?;
		write!(
			f,
			"             If it was merely asleep, it fences itself on the higher \
			 epoch\n             when it returns, demotes, and replays its divergent \
			 tail as\n             conflict copies. Nothing is lost silently; somebody \
			 sorts it out."
		)
	}
}

// ── odds and ends ─────────────────────────────────────────────────

/// The envelope on disk, unverified. `None` is "no doc", `Some(Err)` is
/// "a doc that isn't one" — two different answers a caller must not
/// collapse into a single failure.
fn read_envelope(path: &Path) -> Option<PoolResult<SignedDoc>> {
	let text = fs::read_to_string(path).ok()?;
	Some(
		serde_json::from_str(&text).map_err(|e| PoolError::Format(format!("{path:?}: {e}"))),
	)
}

/// The fence as it sits in its own file. [`Fed::seen_epoch`] is the real
/// answer (it maxes this against the doc); this reads the raw number so
/// `show` can report the file and the doc apart when a crash landed
/// between the two writes.
fn filed_epoch(fed_dir: &Path) -> u64 {
	fs::read_to_string(fed_dir.join(EPOCH_FILE))
		.ok()
		.and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
		.and_then(|value| value.get("epoch").and_then(serde_json::Value::as_u64))
		.unwrap_or(0)
}

/// What a tier lets a box do, in one clause. The table in
/// [`common::federation`] is the long form.
fn tier_means(tier: Tier) -> &'static str {
	match tier {
		Tier::Root => "mints ids, serves reads, signs the record",
		Tier::Member => "holds the family key, serves reads",
		Tier::Blind => "holds ciphertext, serves nothing plaintext",
	}
}

/// What placement would do with one box, in words rather than a share.
fn placement_of(entry: &BoxEntry, total: u32) -> String {
	if entry.is_mobile() {
		return "mobile: pins hold, never counts".into();
	}
	if entry.share == 0 {
		return "draining: keeps what it has, takes nothing new".into();
	}
	if total == 0 {
		return "no share: every box here is drained".into();
	}
	format!("~{}% of new blobs", entry.share as u64 * 100 / total as u64)
}

fn width_line(width: Width) -> String {
	match width {
		Width::Everywhere => "everywhere".into(),
		Width::Writer => "writer".into(),
		Width::Count(n) => n.to_string(),
	}
}

fn write_line(write: &Write) -> String {
	match write {
		Write::Member => "member".into(),
		Write::Root => "root".into(),
		Write::Boxes(names) => names.join(", "),
	}
}

fn policy_line(policy: &DatasetPolicy) -> String {
	format!(
		"facts {}, blobs {}, write {}, history {}",
		width_line(policy.facts),
		width_line(policy.blobs),
		write_line(&policy.write),
		policy.history
	)
}

#[cfg(test)]
mod tests {
	//! **The ceremony, and every way it refuses.**
	//!
	//! Two shapes of test, because the ceremony has two halves. [`plan_move`]
	//! is a decision about a document and is exercised on a document in
	//! memory. [`checkout`] is the whole thing — pool, root key, signature,
	//! delivery, fence — and is exercised on two boxes' worth of real files
	//! under `.tmp/`, because "nothing was written" is an assertion about a
	//! disk and nothing else can make it.
	//!
	//! The unreachable peer is a real address with nothing behind it, so the
	//! partition under test is the one a dropped household link produces
	//! rather than a mocked-out `Err`.
	//!
	//! **Ownership is the record's `write` and nothing else.** A bare dataset
	//! no `[datasets.*]` line gives one box has no owner at all, so every cell
	//! that wants a pen seeds the line that names one.

	use common::federation::DatasetEntry;

	use super::*;

	/// A scratch box that takes itself away again, unless the test failed —
	/// in which case the pool and the doc at the moment of the assertion are
	/// exactly what a human needs. On the repo's `.tmp/` because these hold
	/// whole boxes — a leftover should cost disk, not RAM. The guard is the
	/// workspace's one (`common::test_env::TmpDir`, docs/dedup_2026-08-30.md
	/// 2.16); this shim only keeps the module's one-argument call shape.
	struct TmpDir(common::test_env::TmpDir);

	impl TmpDir {
		fn new(what: &str) -> Self {
			Self(common::test_env::TmpDir::new_disk("test_talebox_doc", what))
		}
	}

	fn node(key: [u8; 32], household: &str, tier: Tier, addr: Option<&str>) -> BoxEntry {
		BoxEntry {
			key,
			household: household.into(),
			share: 1,
			at: addr.map(|a| vec![a.to_string()]).unwrap_or_default(),
			root: tier == Tier::Root,
			blind: tier == Tier::Blind,
			mobile: false,
			pin: vec![],
		}
	}

	/// A doc with a root box, a member peer and a blind holder — the three
	/// tiers a flip has to tell apart, on paper — and one `write` naming this
	/// box for `chunk`, the one dataset a flip here has a pen for.
	fn paper_doc() -> (Doc, String, String, String) {
		let (me, peer, blind) = (
			Doc::node_name(&[1u8; 32]),
			Doc::node_name(&[2u8; 32]),
			Doc::node_name(&[3u8; 32]),
		);
		let mut doc = Doc::bootstrap(&me, [1u8; 32], "north");
		doc
			.boxes
			.insert(peer.clone(), node([2u8; 32], "south", Tier::Member, None));
		doc
			.boxes
			.insert(blind.clone(), node([3u8; 32], "east", Tier::Blind, None));
		doc.datasets.insert("chunk".into(), DatasetEntry {
			write: Some(Write::Boxes(vec![me.clone()])),
			..Default::default()
		});
		(doc, me, peer, blind)
	}

	/// An address nothing is listening on: a port taken and given straight
	/// back, so the dial is refused now rather than hanging in a backlog.
	fn dead_address() -> String {
		let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
		let addr = listener.local_addr().unwrap();
		drop(listener);
		format!("http://{addr}")
	}

	/// A peer that is *there*: a door that accepts, counts, and hangs up —
	/// so "was it dialed" is a number rather than a guess.
	fn counting_door() -> (String, std::sync::Arc<std::sync::atomic::AtomicUsize>) {
		let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
		let addr = listener.local_addr().unwrap();
		let hits = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
		let seen = hits.clone();
		std::thread::spawn(move || {
			for conn in listener.incoming() {
				seen.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
				drop(conn);
			}
		});
		(format!("http://{addr}"), hits)
	}

	/// One box on disk: a pool, a node key, the family root key, and a doc at
	/// epoch 1 naming it and one unreachable peer in another household.
	struct Founded {
		_tmp: TmpDir,
		args: DocArgs,
		me: String,
		peer: String,
	}

	impl Founded {
		fn new(what: &str) -> Self { Self::at_peer(what, &dead_address()) }

		/// [`Founded::new`], with the peer at an address of the test's
		/// choosing.
		fn at_peer(what: &str, peer_addr: &str) -> Self {
			let tmp = TmpDir::new(what);
			let dir = tmp.0.to_path_buf();
			let args = DocArgs {
				pool: Some(dir.join("pool")),
				family: Some(dir.join("family.k")),
				node: Some(dir.join("node.k")),
				root: Some(dir.join("root.k")),
				root_pub: Some(dir.join("root.pub")),
			};
			let pool = args.open_pool().unwrap();
			let key = RootKey::load_or_mint(&args.root_secret(), &args.root_public()).unwrap();
			let me = Doc::node_name(&pool.node_public());
			let peer = Doc::node_name(&[9u8; 32]);

			let mut doc = Doc::bootstrap(&me, pool.node_public(), "north");
			doc.boxes.insert(
				peer.clone(),
				node([9u8; 32], "south", Tier::Member, Some(peer_addr)),
			);
			// Four lines already in force, so "leaves every other dataset
			// alone" is a thing this fixture can actually be wrong about: two
			// pens here, and two on the peer — one the partition cells move,
			// one they leave behind.
			for (dataset, writer) in [
				("auth", &me),
				("chunk", &me),
				("notes", &peer),
				("media", &peer),
			] {
				doc.datasets.insert(dataset.into(), DatasetEntry {
					write: Some(Write::Boxes(vec![writer.clone()])),
					..Default::default()
				});
			}
			Fed::open(pool.root(), key.public())
				.unwrap()
				.sign(&key, &doc)
				.unwrap();

			Self {
				_tmp: tmp,
				args,
				me,
				peer,
			}
		}

		fn checkout(
			&self,
			dataset: &str,
			to: &str,
			dead: bool,
		) -> PoolResult<CheckoutReport> {
			super::checkout(CheckoutArgs {
				doc: self.args.clone(),
				dataset: dataset.into(),
				to: to.into(),
				dead,
				dry_run: false,
			})
		}

		fn dry_run(&self, dataset: &str, to: &str) -> PoolResult<CheckoutReport> {
			super::checkout(CheckoutArgs {
				doc: self.args.clone(),
				dataset: dataset.into(),
				to: to.into(),
				dead: false,
				dry_run: true,
			})
		}

		/// The doc on disk, re-verified against the root key — not the one the
		/// ceremony was holding in memory. "Nothing was written" is only an
		/// assertion if it is read back off the disk.
		fn on_disk(&self) -> std::sync::Arc<Doc> {
			let root = Fed::root_public(&self.args.root_public()).unwrap();
			Fed::open(self.args.open_pool().unwrap().root(), root)
				.unwrap()
				.doc()
				.unwrap()
		}
	}

	// ── what a checkout refuses before it dials ────────────────────────

	/// **A blind holder cannot hold a pen.** It holds ciphertext and has no
	/// key to unseal it with, so owning would mean serving what it cannot
	/// read — refused on paper, before an epoch is spent finding out.
	#[test]
	fn a_flip_to_a_blind_holder_is_refused() {
		let (doc, _, _, blind) = paper_doc();
		let err = plan_move(&doc, "chunk", &blind).unwrap_err();
		let why = err.to_string();
		assert!(why.contains("blind"), "{why}");
		assert!(
			why.contains("member tier"),
			"and says what would fix it: {why}"
		);
	}

	/// The doc is the only roster there is. A name it doesn't carry is not a
	/// node, however plausible it looks.
	#[test]
	fn a_flip_to_an_unenrolled_node_is_refused() {
		let (doc, _, _, _) = paper_doc();
		let why = plan_move(&doc, "chunk", "lusab").unwrap_err().to_string();
		assert!(why.contains("not a box"), "{why}");
		assert!(why.contains("join ceremony"), "{why}");
	}

	#[test]
	fn a_flip_needs_a_pen_that_exists_and_somewhere_new_to_put_it() {
		let (doc, me, peer, _) = paper_doc();
		// No `[datasets.*]` line names a writer for `nothing`, so nothing
		// owns it and there is no pen.
		let why = plan_move(&doc, "nothing", &peer).unwrap_err().to_string();
		assert!(why.contains("no writer"), "{why}");

		// …and moving a pen to the hand already holding it fences every peer
		// for nothing.
		let why = plan_move(&doc, "chunk", &me).unwrap_err().to_string();
		assert!(why.contains("already holds"), "{why}");
	}

	/// **A flip writes one line and leaves every other alone**, in both
	/// directions: a checkout hands `chunk` over and a return hands it back,
	/// and neither touches any other dataset.
	#[test]
	fn a_move_writes_one_line_and_a_return_deletes_it() {
		let (mut doc, me, peer, _) = paper_doc();
		doc.datasets.insert("auth".into(), DatasetEntry {
			write: Some(Write::Boxes(vec![me.clone()])),
			..Default::default()
		});
		doc.datasets.insert("media".into(), DatasetEntry {
			write: Some(Write::Boxes(vec![peer.clone()])),
			..Default::default()
		});
		let dataset = "chunk";

		let out = plan_move(&doc, dataset, &peer).unwrap();
		assert_eq!(out.from.as_str(), me.as_str());
		assert_eq!(out.next.owner_of(dataset), Some(peer.as_str()));
		assert_eq!(
			out.next.owner_of("auth"),
			Some(me.as_str()),
			"a flip moves one pen and no others"
		);
		assert_eq!(
			out.next.owner_of("media"),
			Some(peer.as_str()),
			"and leaves the other line alone everywhere else"
		);

		// Back again: the `write` names the first box once more.
		let back = plan_move(&out.next, dataset, &me).unwrap();
		assert_eq!(back.next.owner_of(dataset), Some(me.as_str()));
	}

	// ── the ceremony, on disk ───────────────────────────────────────

	/// **A checkout during a partition is refused without `--dead`.**
	///
	/// The one the plan names by hand. The peer losing the pen is a real
	/// address with nothing behind it — a household link that dropped — and
	/// the whole point of the assertion is the second half: not only does the
	/// command fail, it leaves **nothing** behind. A refused flip that had
	/// written its doc would be handed to the peers by the next `doc push`,
	/// which is the split brain arrived at by paperwork.
	#[test]
	fn a_checkout_during_a_partition_is_refused_without_dead() {
		let box_ = Founded::new("partition");
		let dataset = "notes";

		let why = box_
			.checkout(dataset, &box_.me, false)
			.unwrap_err()
			.to_string();
		assert!(why.contains("Refused"), "{why}");
		assert!(
			why.contains("--dead"),
			"the refusal has to name the one way past it: {why}"
		);
		assert!(
			why.contains("conflict copies"),
			"…and what that way costs: {why}"
		);

		let doc = box_.on_disk();
		assert_eq!(doc.epoch, 1, "a refused flip spends no epoch");
		assert_eq!(
			doc.owner_of(dataset),
			Some(box_.peer.as_str()),
			"and moves no pen"
		);
		assert_eq!(
			doc.datasets.get(dataset).and_then(|e| e.write.as_ref()),
			Some(&Write::Boxes(vec![box_.peer.clone()])),
			"and leaves the line it would have rewritten untouched"
		);
	}

	/// **`--dead` succeeds where the plain flip refused, and says so.**
	///
	/// A human attesting death is the only override, and it must never read
	/// as an ordinary success: the report has to say what was taken on
	/// somebody's word and what happens if the word was wrong.
	#[test]
	fn dead_moves_the_pen_and_says_what_that_cost() {
		let box_ = Founded::new("dead");
		let dataset = "notes";
		assert!(box_.checkout(dataset, &box_.me, false).is_err());

		let report = box_.checkout(dataset, &box_.me, true).unwrap();
		assert_eq!(report.epoch, 2, "epoch+1, and exactly one");
		assert!(report.fenced.is_err(), "nobody was told");

		let said = report.to_string();
		assert!(said.contains("--dead"), "{said}");
		assert!(said.contains("not coming back"), "{said}");
		assert!(
			said.contains("conflict copies"),
			"a silent success is how an override becomes a habit: {said}"
		);

		let doc = box_.on_disk();
		assert_eq!(doc.epoch, 2);
		assert_eq!(doc.owner_of(dataset), Some(box_.me.as_str()));
		assert_eq!(
			doc.owner_of("auth"),
			Some(box_.me.as_str()),
			"and every other dataset is where it was"
		);
		assert_eq!(
			doc.owner_of("media"),
			Some(box_.peer.as_str()),
			"including the peer's other line"
		);
	}

	/// **`--dead` dials nobody.** The ledger said `--dead` skips the fence;
	/// it skipped the *refusal* — the old owner was still dialed, fifteen
	/// seconds an address, before the human's word was taken. A corpse has
	/// nobody to confirm, so the dial is skipped outright and the report
	/// says so.
	#[test]
	fn dead_dials_nobody() {
		let (door, hits) = counting_door();
		let box_ = Founded::at_peer("dead_no_dial", &door);
		let dataset = "notes";

		let report = box_.checkout(dataset, &box_.me, true).unwrap();
		assert_eq!(
			hits.load(std::sync::atomic::Ordering::SeqCst),
			0,
			"a checkout attested dead dialed the old owner anyway"
		);
		assert!(
			report.fenced.as_ref().unwrap_err().contains("not dialed"),
			"and the report says it was not dialed, not that it failed to answer: {:?}",
			report.fenced
		);
		assert!(report.to_string().contains("not coming back"));
		assert_eq!(box_.on_disk().owner_of(dataset), Some(box_.me.as_str()));
	}

	/// Checking your own dataset out needs nobody's permission and no
	/// socket: accepting the doc here *is* the fence, which is the ordinary
	/// case — the cabin trip, decided in advance.
	#[test]
	fn checking_out_this_boxs_own_dataset_needs_no_delivery() {
		let box_ = Founded::new("own");
		let dataset = "chunk";

		let report = box_.checkout(dataset, &box_.peer, false).unwrap();
		assert_eq!(report.epoch, 2);
		assert!(
			report.fenced.as_ref().unwrap().contains("is this box"),
			"{:?}",
			report.fenced
		);
		assert_eq!(box_.on_disk().owner_of(dataset), Some(box_.peer.as_str()));
	}

	/// A dry run answers the verdict and spends nothing — which is the whole
	/// reason it exists: an epoch is gone the moment it is minted, and a
	/// human about to move the family's notes should read the refusal first.
	#[test]
	fn a_dry_run_prints_the_verdict_and_signs_nothing() {
		let box_ = Founded::new("dry");
		let dataset = "notes";

		let report = box_.dry_run(dataset, &box_.me).unwrap();
		assert!(report.dry_run && report.fenced.is_err());
		assert_eq!(report.epoch, 2, "the epoch it *would* mint");
		let said = report.to_string();
		assert!(said.contains("dry run"), "{said}");
		assert!(said.contains("would be refused"), "{said}");

		assert_eq!(box_.on_disk().epoch, 1, "and nothing was signed");
	}

	// ── the refusal's own wording ───────────────────────────────────

	/// The refusal is the feature. A human who reads it must come away with
	/// three facts: nothing happened, why not, and the two different things
	/// they can do about it.
	#[test]
	fn the_refusal_says_what_to_do_next() {
		let said = Undeliverable {
			dataset: "chunk",
			from: "lusab",
			to: "ridif",
			epoch: 7,
			why: "nobody answered",
		}
		.to_string();

		assert!(said.contains("Refused"), "{said}");
		assert!(said.contains("nobody answered"), "the cause: {said}");
		assert!(
			said.contains("Nothing was written"),
			"the state it left behind: {said}"
		);
		assert!(
			said.contains("lusab still holds the pen"),
			"said as a fact about the world, not about a file: {said}"
		);
		assert!(said.contains("--dead"), "the override: {said}");
		assert!(
			said.contains("conflict copies"),
			"and what the override costs when the corpse was asleep: {said}"
		);
	}
}
