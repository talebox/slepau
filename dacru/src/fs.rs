//! The fuser glue: syscalls in, a room answers out.
//!
//! Every inode belongs to exactly one room — the attic ([`HostsRoom`],
//! `hosts/`), the canonical tree ([`TreeRoom`], the mount root itself),
//! lanli's renderings ([`FacetRooms`], under `kurji/`), the dock
//! ([`KurjiRoom`], `kurji/`) and the chunk world's own notes, behind
//! `chunks/` ([`CHUNKS_INO`]). [`route`] is the one place that says
//! which, [`DacruFs::room`] is the one place a room lock is taken, and
//! [`Room`] is the one surface a syscall speaks: what a read-only room
//! refuses comes from the trait's own defaults, not from a match arm
//! repeated per verb (D4).
//!
//! Since seam 4 (docs/kurji.md "The mount contract") the root is exactly
//! four doors — `.by-id/`, `hosts/`, `chunks/`, `kurji/` — and nothing
//! else of ours: the `tree/` name retired, and what it named mounts at
//! the root itself, behind a blocklist of those four names
//! ([`is_door_name`]).
//!
//! Deliberately thin — every decision (names, clashes, hard links,
//! grace, scratch, quota, the crawler rule) already happened in the room
//! or in [`World`], which is what keeps the macOS/Windows doors (File
//! Provider, Cloud Filter) possible later. Writes leave as [`Action`]s
//! through the [`Outbox`] — on disk before the syscall answers. Nothing
//! on this thread touches the wire (D9): the sync side and its courier
//! do, and a room that needs something not yet local waits on them,
//! bounded — see [`dacru::courier`], whose chain every syscall opens
//! below (P15: one deadline for the whole call, not one per room it
//! stacks through).

use std::{
	collections::HashMap,
	ffi::OsStr,
	sync::{Arc, Mutex},
	time::{Duration, SystemTime, UNIX_EPOCH},
};

use dacru::{
	canon::{self, TreeRoom},
	courier,
	facets::FacetRooms,
	hosts::{self, HostsRoom},
	kurji::{self, KurjiRoom},
	outbox::Outbox,
	room::{self, Badges, Bit, Meta, Room},
	world::{Action, BY_ID_INO, BY_ID_NAME, ROOT_INO, World},
};
use fuser::{
	BsdFileFlags, Errno, FileAttr, FileHandle, FileType, Filesystem, FopenFlags,
	Generation, INodeNo, LockOwner, OpenFlags, RenameFlags, ReplyAttr, ReplyCreate,
	ReplyData, ReplyDirectory, ReplyEmpty, ReplyEntry, ReplyOpen, ReplyWrite, ReplyXattr,
	Request, TimeOrNow, WriteFlags,
};

/// The chunk room's door at the mount root. The notes were the whole
/// root once; now they live under `chunks/`, one of the four doors
/// beside `.by-id/`, `hosts/` and `kurji/` — everything else at the root
/// is the user's own tree. One inode of its own ([`room::CHUNKS_BIT`]),
/// translated in [`route`] and nowhere else — the world keeps calling
/// its own root [`ROOT_INO`].
pub const CHUNKS_INO: u64 = room::CHUNKS_BIT | 1;
pub const CHUNKS_NAME: &str = "chunks";

/// The mount contract's four doors, in the order `docs/kurji.md` lists
/// them. Nothing else may win one of these names at the root, ever — a
/// person who wants a fifth makes a symlink, their own verb.
fn root_doors() -> [&'static str; 4] {
	[
		BY_ID_NAME,
		hosts::HOSTS_NAME,
		CHUNKS_NAME,
		kurji::KURJI_NAME,
	]
}

/// Is `name` one of the four doors?
fn is_door_name(name: &str) -> bool { root_doors().contains(&name) }

/// A door's name at the mount root, which is never a file's, a folder's
/// or a rename's to take.
fn takes_a_door(parent: u64, name: &str) -> bool {
	parent == ROOT_INO && is_door_name(name)
}

/// A door's bare name, already claimed by a folder from the user's own
/// tree (a real case: `hosts/` predates the doors, and people ingest
/// home directories). The door still wins the name at the root — never a
/// silent shadow — so the folder keeps its place under its own name with
/// its id folded in, honestly reachable under a name nothing else can
/// mint. `id` is `None` for a folder this device made that the node
/// hasn't acked yet; it turns into the real suffix on the next listing
/// once it lands (docs/dacru.md §Rooms).
fn shadow_root_name(door: &str, id: Option<&str>) -> String {
	match id {
		Some(id) => format!("{door}_{id}"),
		None => format!("{door}_pending"),
	}
}

/// Reverses [`shadow_root_name`]: does `name` look like a door's name
/// shadowed off by a same-named folder, and if so, which door.
fn unshadow_root_name(name: &str) -> Option<&'static str> {
	root_doors().into_iter().find(|door| {
		name
			.strip_prefix(door)
			.and_then(|rest| rest.strip_prefix('_'))
			.is_some_and(|rest| !rest.is_empty())
	})
}

/// Kernel cache TTL: short, because a resource ping can rename anything
const TTL: Duration = Duration::from_secs(1);

/// The xattr badges: the same three names for every room
const XATTR_ID: &str = "user.talebox.id";
const XATTR_PENDING: &str = "user.talebox.pending";
const XATTR_PLACEHOLDER: &str = "user.talebox.placeholder";
/// On the root only: the seconds since which the node hasn't known us.
/// Absent while signed in — the honest bit a script can `getfattr`.
const XATTR_SIGNED_OUT: &str = "user.talebox.signed_out";

// ── the dispatcher ───────────────────────────────────────────────────

/// Which room answers for an inode.
///
/// **The rule this shape exists to keep: one room lock per dispatch,
/// taken in [`DacruFs::room`], and never a second one while the first is
/// alive.** `std::sync::Mutex` is not reentrant and fuser dispatches
/// every syscall on one thread, so a room that locks a room is not one
/// process hanging — it is the mount dead for everything until it is
/// remounted. That shipped once: `readdir(kurji/)` named the facet
/// rooms, the kernel looked each one up, every one missed the flat room,
/// and the miss arm re-locked the dock. A source-scanning lint test
/// guarded the shape until this dispatcher made it structural: an arm
/// gets a `&mut dyn Room` and answers with it, and nothing inside a
/// [`DacruFs::room`] closure locks anything at all. Where an arm
/// genuinely needs two rooms (the dock's root, which merges lanli's
/// renderings and the views tier in), it takes them **one at a time, in
/// sequence** — collect, release, collect — never nested.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Route {
	/// The mount root: the four doors, and past them the tree room, which
	/// calls this inode [`canon::TREE_ROOT_INO`].
	Root,
	/// A room's own inode, under the room's own name for it.
	Room(Bit, u64),
	/// The chunk world — a note, or (behind `chunks/`) its root.
	World(u64),
}

impl Route {
	/// The room a **write** at this inode belongs to. The mount root's
	/// writes are the tree room's: that is what `tree/` retiring into the
	/// root means (docs/kurji.md seam 4), so `mv ~/tale/a ~/tale/b` is
	/// exactly what `mv ~/tale/tree/a ~/tale/tree/b` used to be.
	fn room(self) -> Option<(Bit, u64)> {
		match self {
			Route::Root => Some((Bit::Tree, canon::TREE_ROOT_INO)),
			Route::Room(bit, at) => Some((bit, at)),
			Route::World(_) => None,
		}
	}
}

/// The registry: an inode, the room that answers for it, and what that
/// room calls it. Written once — five hand-maintained bit masks and a
/// `CHUNKS_INO` literal used to say this, once per room per syscall.
fn route(ino: u64) -> Route {
	if ino == ROOT_INO {
		return Route::Root;
	}
	match room::route_bit(ino) {
		// The door *is* the world's root, under another name
		Some(Bit::Chunks) => Route::World(ROOT_INO),
		Some(Bit::World) | None => Route::World(ino),
		Some(bit) => Route::Room(bit, ino),
	}
}

/// What a room's entries wear, as the kernel sees them: `(dirs, files)`.
/// `DefaultPermissions` is on, so these are enforced before a syscall
/// ever reaches us — which is why a room's rules are stated here once
/// instead of as a refusal repeated per verb.
const fn perms(bit: Bit) -> (u16, u16) {
	match bit {
		// The attic and lanli's renderings sell no writing at all
		Bit::Hosts | Bit::Facets => (0o555, 0o444),
		// The tree is the room you organize
		Bit::Tree => (0o755, 0o644),
		// The dock takes new files; a record's bytes never change
		Bit::Kurji => (0o755, 0o444),
		// The chunk world: notes are text you edit
		Bit::Chunks | Bit::World => (0o755, 0o644),
	}
}

/// A room that sells no writing at all — its own perms say so: nothing
/// is ever created in a 0555 directory. `EROFS` ("not here") is the
/// honest answer from these, where a writable room that merely doesn't
/// sell *this* gesture answers `EPERM` from its own [`Room`] impl.
const fn read_only(bit: Bit) -> bool { perms(bit).0 & 0o222 == 0 }

/// The rooms where a rename means what `mv` means: a metadata move,
/// instant and byte-free. Everywhere else it is refused — in the room's
/// own words, whichever end of the `mv` touches it (the attic and the
/// renderings sell no writing at all; the dock sells no `mv`, because a
/// record's name is the counter's).
const fn moves(bit: Bit) -> bool { matches!(bit, Bit::Tree | Bit::World | Bit::Chunks) }

/// One more reference the kernel is holding to `ino`.
fn held(looked: &mut HashMap<u64, u64>, ino: u64) {
	*looked.entry(ino).or_default() += 1;
}

/// `nlookup` of those references, dropped. `true` when that was the last
/// of them — the only moment a room may be told to let the inode go.
///
/// An inode nobody counted is never gone: the kernel can hold a reference
/// this file never answered a `lookup` for, and "we don't know" has to
/// read as "somebody might", or a `forget` becomes a way to lose an entry
/// a program still has open.
fn dropped(looked: &mut HashMap<u64, u64>, ino: u64, nlookup: u64) -> bool {
	let Some(held) = looked.get_mut(&ino) else {
		return false;
	};
	*held = held.saturating_sub(nlookup);
	let gone = *held == 0;
	if gone {
		looked.remove(&ino);
	}
	gone
}

/// Inodes nobody may prune, whoever forgets them: the mount root, the
/// four doors and every room's own root. The kernel does send `forget`
/// for these — at unmount, or when a door falls out of its cache — and a
/// room that dropped its own root would answer `ENOENT` for everything
/// inside it afterwards.
fn is_door(ino: u64) -> bool {
	ino == ROOT_INO
		|| ino == BY_ID_INO
		|| ino == CHUNKS_INO
		|| ino == hosts::HOSTS_ROOT_INO
		|| ino == kurji::KURJI_ROOT_INO
		|| ino == canon::TREE_ROOT_INO
}

// ── one stat, one pager ──────────────────────────────────────────────

/// Everything a `stat` answer needs. Six copies of the fourteen
/// [`FileAttr`] fields lived here, each the same stat with a different
/// permission bit and a different spelling of the time (D4).
struct Stat {
	ino: u64,
	is_dir: bool,
	size: u64,
	/// Nanoseconds since epoch, as the source machine reported it.
	mtime_ns: u64,
	crtime_ns: u64,
	perm: u16,
	nlink: u32,
}

impl Stat {
	/// A room's entry, wearing what its door sells ([`perms`]).
	fn of(meta: Meta, bit: Bit) -> Self {
		let (dir, file) = perms(bit);
		Self {
			ino: meta.ino,
			is_dir: meta.is_dir,
			size: meta.size,
			mtime_ns: meta.mtime_ns,
			crtime_ns: meta.mtime_ns,
			perm: if meta.is_dir { dir } else { file },
			nlink: 1,
		}
	}
}

fn t(ns: u64) -> SystemTime { UNIX_EPOCH + Duration::from_nanos(ns) }

/// The world keeps seconds; everything else keeps nanoseconds.
fn ns(secs: u64) -> u64 { secs.saturating_mul(1_000_000_000) }

/// Where a page's rows go. [`ReplyDirectory`] is the real one; the tests
/// have their own, because fuser hands out no `ReplyDirectory` outside a
/// live kernel mount.
trait Rows {
	/// `true` when the kernel's buffer is full — the row was *not* taken.
	fn add(&mut self, ino: u64, at: u64, kind: FileType, name: &str) -> bool;
}

impl Rows for ReplyDirectory {
	fn add(&mut self, ino: u64, at: u64, kind: FileType, name: &str) -> bool {
		ReplyDirectory::add(self, INodeNo(ino), at, kind, name)
	}
}

/// `.` and `..`: the two rows at the head of every listing, ours and not
/// any room's.
const HEAD: u64 = 2;

/// One `readdir` answer, numbered.
///
/// FUSE numbers a listing's rows 1.. and re-calls `readdir` with the last
/// row it took, so a big directory is read in pages — which used to mean
/// every room re-cloned its whole listing per page and this file
/// enumerated it from zero with `.skip(offset)`, making one `ls` of a
/// large folder quadratic in its length (P3). Now a source is asked only
/// for the rows the kernel doesn't have ([`Self::from_after`]), the rows
/// before them are counted and never built ([`Self::skipped`]), and the
/// numbering still comes out the same.
struct Page<R: Rows> {
	rows: R,
	/// The row just offered.
	at: u64,
	/// Rows up to and including this one the kernel already has.
	from: u64,
	full: bool,
}

impl<R: Rows> Page<R> {
	fn new(rows: R, offset: u64) -> Self {
		Self {
			rows,
			at: 0,
			from: offset,
			full: false,
		}
	}

	/// What to ask a source for, given the `ours` rows this listing puts
	/// in front of it — the `.`/`..` always, and at the mount root the
	/// four doors too. This is why a room's `from` is not the kernel's
	/// offset.
	fn from_after(&self, ours: u64) -> i64 { self.from.saturating_sub(ours) as i64 }

	/// Rows a source skipped on our behalf: never built, but they still
	/// hold their places in the numbering.
	fn skipped(&mut self, rows: i64) {
		self.at = self.at.saturating_add(rows.max(0) as u64);
	}

	/// `.` and `..`, rows 1 and 2.
	fn head(&mut self, here: u64, up: u64) {
		self.row(here, true, ".");
		self.row(up, true, "..");
	}

	/// One row, at its place. `false` once the kernel's buffer is full —
	/// stop, and it will ask again from where it stopped.
	fn row(&mut self, ino: u64, is_dir: bool, name: &str) -> bool {
		if self.full {
			return false;
		}
		self.at += 1;
		if self.at <= self.from {
			return true; // the kernel already has this one
		}
		let kind = if is_dir {
			FileType::Directory
		} else {
			FileType::RegularFile
		};
		self.full = self.rows.add(ino, self.at, kind, name);
		!self.full
	}

	/// A source's page, in order, until the buffer is full.
	fn page(&mut self, entries: impl IntoIterator<Item = room::Entry>) {
		for entry in entries {
			if !self.row(entry.ino, entry.is_dir, &entry.name) {
				return;
			}
		}
	}
}

impl Page<ReplyDirectory> {
	fn ok(self) { self.rows.ok() }

	fn error(self, errno: i32) { self.rows.error(Errno::from_i32(errno)) }
}

/// Answers an xattr read the way the protocol wants: size probe first,
/// then the bytes, `ERANGE` when the caller's buffer lied.
fn xattr_reply(reply: ReplyXattr, size: u32, bytes: &[u8]) {
	if size == 0 {
		reply.size(bytes.len() as u32);
	} else if bytes.len() as u32 <= size {
		reply.data(bytes);
	} else {
		reply.error(Errno::ERANGE);
	}
}

/// One badge, asked for by name.
fn badge_of<'a>(badges: &'a Badges, name: Option<&str>) -> Option<&'a str> {
	match name {
		Some(XATTR_ID) => badges.id.as_deref(),
		Some(XATTR_PENDING) if badges.pending => Some("1"),
		Some(XATTR_PLACEHOLDER) if badges.placeholder => Some("1"),
		_ => None,
	}
}

/// Every badge an entry wears, in the `\0`-separated shape `listxattr`
/// answers with. Five near-identical room blocks used to spell this out,
/// differing only in which badges that room can wear (D4) — now the room
/// says, in [`Room::badges`].
fn badge_names(badges: &Badges) -> String {
	let mut names = String::new();
	for (name, worn) in [
		(XATTR_ID, badges.id.is_some()),
		(XATTR_PENDING, badges.pending),
		(XATTR_PLACEHOLDER, badges.placeholder),
	] {
		if worn {
			names.push_str(name);
			names.push('\0');
		}
	}
	names
}

// ── the mount ────────────────────────────────────────────────────────

pub struct DacruFs {
	world: Arc<Mutex<World>>,
	hosts: Arc<Mutex<HostsRoom>>,
	tree: Arc<Mutex<TreeRoom>>,
	facets: Arc<Mutex<FacetRooms>>,
	kurji: Arc<Mutex<KurjiRoom>>,
	outbox: Outbox,
	/// What the kernel is still holding: one reference per `lookup` (and
	/// per `create`), `nlookup` of them back per `forget`. A room may drop
	/// an inode only once this is empty of it — see [`Self::forget`].
	looked: Mutex<HashMap<u64, u64>>,
	uid: u32,
	gid: u32,
}

impl DacruFs {
	pub fn new(
		world: Arc<Mutex<World>>,
		hosts: Arc<Mutex<HostsRoom>>,
		tree: Arc<Mutex<TreeRoom>>,
		facets: Arc<Mutex<FacetRooms>>,
		kurji: Arc<Mutex<KurjiRoom>>,
		outbox: Outbox,
	) -> Self {
		Self {
			world,
			hosts,
			tree,
			facets,
			kurji,
			outbox,
			looked: Mutex::new(HashMap::new()),
			// SAFETY: no arguments, no failure modes — the process's own ids
			uid: unsafe { libc::getuid() },
			gid: unsafe { libc::getgid() },
		}
	}

	/// **The one place a room lock is taken.** `f` gets the room and
	/// answers with it; nothing inside `f` may lock anything — see
	/// [`Route`] for why that rule is the mount's life.
	fn room<T>(&self, bit: Bit, f: impl FnOnce(&mut dyn Room) -> T) -> T {
		match bit {
			Bit::Hosts => f(&mut *self.hosts.lock().unwrap()),
			Bit::Tree => f(&mut *self.tree.lock().unwrap()),
			Bit::Facets => f(&mut *self.facets.lock().unwrap()),
			Bit::Kurji => f(&mut *self.kurji.lock().unwrap()),
			// Not rooms: the chunk world answers for itself, below
			Bit::Chunks | Bit::World => {
				unreachable!("the chunk world is not a Room — route() never says it is")
			},
		}
	}

	/// The ack: what the world decided is on disk before the syscall
	/// answers, and a save nobody will carry is an error, not a success.
	fn act(&self, actions: &[Action]) -> Result<(), i32> { self.outbox.push(actions) }

	/// [`Self::act`], answered.
	fn acted(&self, actions: &[Action], reply: ReplyEmpty) {
		match self.act(actions) {
			Ok(()) => reply.ok(),
			Err(errno) => reply.error(Errno::from_i32(errno)),
		}
	}

	/// The world decides and the outbox takes the decision down, under
	/// **one** hold of the world's lock ([`Outbox::take`]) — so a decision
	/// the queue refuses leaves no mark behind it, and nothing reads a
	/// `dirty` the queue hasn't got yet.
	fn decided(
		&self,
		decide: impl FnOnce(&mut World) -> Result<Vec<Action>, i32>,
		reply: ReplyEmpty,
	) {
		match self.outbox.take(&self.world, decide) {
			Ok(()) => reply.ok(),
			Err(errno) => reply.error(Errno::from_i32(errno)),
		}
	}

	/// The one `FileAttr` builder.
	fn attr(&self, stat: Stat) -> FileAttr {
		FileAttr {
			ino: INodeNo(stat.ino),
			size: stat.size,
			blocks: stat.size.div_ceil(512),
			atime: t(stat.mtime_ns),
			mtime: t(stat.mtime_ns),
			ctime: t(stat.mtime_ns),
			crtime: t(stat.crtime_ns),
			kind: if stat.is_dir {
				FileType::Directory
			} else {
				FileType::RegularFile
			},
			perm: stat.perm,
			nlink: stat.nlink,
			uid: self.uid,
			gid: self.gid,
			rdev: 0,
			blksize: 4096,
			flags: 0,
		}
	}

	/// A note's (or a derived dir's) stat, out of the world.
	fn world_stat(&self, world: &World, ino: u64) -> Option<Stat> {
		let (dir, file) = perms(Bit::World);
		if world.is_dir(ino) {
			let (created, modified) = world
				.note_of_dir(ino)
				.map(|n| (n.created, n.modified))
				.unwrap_or((0, 0));
			return Some(Stat {
				ino,
				is_dir: true,
				size: 0,
				mtime_ns: ns(modified),
				crtime_ns: ns(created),
				// `.by-id/` takes no births; everywhere else, files make files
				perm: if ino == BY_ID_INO { 0o555 } else { dir },
				nlink: 2,
			});
		}
		let (size, created, modified) = world.file_meta(ino)?;
		Some(Stat {
			ino,
			is_dir: false,
			size,
			mtime_ns: ns(modified),
			crtime_ns: ns(created),
			perm: file,
			nlink: world.nlink_of(ino),
		})
	}

	/// [`Self::world_stat`] under the inode the kernel asked about — the
	/// chunk door wears [`CHUNKS_INO`] outside and [`ROOT_INO`] inside.
	fn world_attr(&self, world: &World, ino: u64, at: u64) -> Option<FileAttr> {
		let mut stat = self.world_stat(world, at)?;
		stat.ino = ino;
		Some(self.attr(stat))
	}

	/// The proquint behind an inode, file or derived dir
	fn id_of(world: &World, ino: u64) -> Option<String> {
		world
			.note_of_file(ino)
			.or_else(|| world.note_of_dir(ino))
			.map(|n| n.id.clone())
	}

	/// What a note wears: its id, and the grey check while a save of ours
	/// is still on its way home.
	fn world_badges(&self, world: &World, ino: u64) -> Badges {
		let id = Self::id_of(world, ino);
		Badges {
			pending: id.as_ref().is_some_and(|id| world.pending.contains(id)),
			id,
			// The world's bytes are always here: it is the only room that
			// holds every note's text itself
			placeholder: false,
		}
	}

	/// The kernel took a reference to this inode — one per `lookup` or
	/// `create` answer, which is what makes [`Self::forget`] able to say
	/// when nobody is holding it any more.
	fn looked_up(&self, ino: u64) {
		if is_door(ino) {
			return; // never pruned, never worth counting
		}
		held(&mut self.looked.lock().unwrap(), ino);
	}

	/// A `lookup` answer, counted.
	fn found(&self, reply: ReplyEntry, attr: &FileAttr) {
		self.looked_up(attr.ino.0);
		reply.entry(&TTL, attr, Generation(0));
	}

	/// A `create` answer, counted.
	fn born(&self, reply: ReplyCreate, attr: &FileAttr) {
		self.looked_up(attr.ino.0);
		reply.created(
			&TTL,
			attr,
			Generation(0),
			FileHandle(0),
			FopenFlags::empty(),
		);
	}
}

/// A write open: anything but read-only, and `O_TRUNC`/`O_APPEND` count
/// even when the mode doesn't say so.
fn opening(flags: OpenFlags) -> (bool, bool) {
	let f = flags.0;
	let write =
		(f & libc::O_ACCMODE) != libc::O_RDONLY || f & (libc::O_TRUNC | libc::O_APPEND) != 0;
	(write, f & libc::O_TRUNC != 0)
}

impl Filesystem for DacruFs {
	fn lookup(&self, _req: &Request, parent: INodeNo, name: &OsStr, reply: ReplyEntry) {
		let _chain = courier::one_syscall(courier::PATIENCE);
		let Some(name) = name.to_str() else {
			reply.error(Errno::ENOENT);
			return;
		};
		// The mount root is exactly the four doors, then the user's own
		// tree — a note titled "hosts" lives behind `chunks/`, never beside
		// it, and the tree room mounts here directly now that `tree/`
		// retired (docs/kurji.md "The mount contract").
		if parent.0 == ROOT_INO {
			if name == BY_ID_NAME || name == CHUNKS_NAME {
				let (ino, at) = if name == BY_ID_NAME {
					(BY_ID_INO, BY_ID_INO)
				} else {
					(CHUNKS_INO, ROOT_INO)
				};
				let attr = {
					let world = self.world.lock().unwrap();
					self.world_attr(&world, ino, at)
				};
				return match attr {
					Some(attr) => self.found(reply, &attr),
					None => reply.error(Errno::ENOENT),
				};
			}
			if let Some(bit) = match name {
				hosts::HOSTS_NAME => Some(Bit::Hosts),
				kurji::KURJI_NAME => Some(Bit::Kurji),
				_ => None,
			} {
				let at = if bit == Bit::Hosts {
					hosts::HOSTS_ROOT_INO
				} else {
					kurji::KURJI_ROOT_INO
				};
				return match self.room(bit, |room| room.attr(at)) {
					Ok(meta) => self.found(reply, &self.attr(Stat::of(meta, bit))),
					Err(errno) => reply.error(Errno::from_i32(errno)),
				};
			}
			// Everything else at the root is the user's own tree — under its
			// own name, or (a rare case: `hosts/` predates the doors) under
			// the shadowed one the door left it (docs/dacru.md §Rooms). One
			// lock answers both: the room, then the badge that names it.
			let found = self.room(Bit::Tree, |room| {
				match room.lookup(canon::TREE_ROOT_INO, name) {
					Err(libc::ENOENT) => {
						let door = unshadow_root_name(name)?;
						let meta = room.lookup(canon::TREE_ROOT_INO, door).ok()?;
						let id = room.badges(meta.ino).id;
						(shadow_root_name(door, id.as_deref()) == name).then_some(Ok(meta))
					},
					answer => Some(answer),
				}
			});
			return match found {
				Some(Ok(meta)) => self.found(reply, &self.attr(Stat::of(meta, Bit::Tree))),
				Some(Err(errno)) => reply.error(Errno::from_i32(errno)),
				None => reply.error(Errno::ENOENT),
			};
		}
		if let Route::Room(bit, at) = route(parent.0) {
			let found = self.room(bit, |room| room.lookup(at, name));
			// `kurji/`'s own top level also carries the facet rooms
			// (`by-date/`, `by-kind/`, …) and, past those, the asker's own
			// views (docs/kurji.md seam 4) — the fallback chain: a real
			// record's own name wins over a same-named facet room, which
			// wins over a same-named view. Each rung takes its lock **after**
			// the one before it has been released, never inside it.
			if found == Err(libc::ENOENT) && at == kurji::KURJI_ROOT_INO {
				if let Some(meta) = self.facets.lock().unwrap().lookup_room(name) {
					return self.found(reply, &self.attr(Stat::of(meta, Bit::Facets)));
				}
				let view = self.kurji.lock().unwrap().root_view_lookup(name);
				return match view {
					Ok(meta) => self.found(reply, &self.attr(Stat::of(meta, Bit::Kurji))),
					Err(errno) => reply.error(Errno::from_i32(errno)),
				};
			}
			return match found {
				Ok(meta) => self.found(reply, &self.attr(Stat::of(meta, bit))),
				Err(errno) => reply.error(Errno::from_i32(errno)),
			};
		}
		let Route::World(at) = route(parent.0) else {
			reply.error(Errno::ENOENT);
			return;
		};
		let found = {
			let world = self.world.lock().unwrap();
			world
				.lookup(at, name)
				.and_then(|entry| self.world_attr(&world, entry.ino, entry.ino))
		};
		match found {
			Some(attr) => self.found(reply, &attr),
			None => reply.error(Errno::ENOENT),
		}
	}

	/// The kernel has dropped `nlookup` of its references to this inode.
	///
	/// Until this existed, every map a room keys by inode grew for the
	/// life of the mount and nothing ever shrank it (P14) — fine for a
	/// week at household scale, not a thing to leave written down as
	/// deliberate. What it must never do is drop an inode somebody still
	/// holds, so the count is kept here (one per answered `lookup`, the
	/// kernel's own `nlookup` back per forget) and the *room* decides what
	/// is safe to let go of once it reaches zero — a room that keeps
	/// everything simply keeps everything ([`Room::forget`]'s default).
	fn forget(&self, _req: &Request, ino: INodeNo, nlookup: u64) {
		if is_door(ino.0) {
			return;
		}
		if !dropped(&mut self.looked.lock().unwrap(), ino.0, nlookup) {
			return;
		}
		if let Route::Room(bit, at) = route(ino.0) {
			self.room(bit, |room| room.forget(at));
		}
	}

	fn getattr(
		&self,
		_req: &Request,
		ino: INodeNo,
		_fh: Option<FileHandle>,
		reply: ReplyAttr,
	) {
		let _chain = courier::one_syscall(courier::PATIENCE);
		if let Route::Room(bit, at) = route(ino.0) {
			return match self.room(bit, |room| room.attr(at)) {
				Ok(meta) => reply.attr(&TTL, &self.attr(Stat::of(meta, bit))),
				Err(errno) => reply.error(Errno::from_i32(errno)),
			};
		}
		let at = match route(ino.0) {
			Route::World(at) => at,
			_ => ROOT_INO,
		};
		let world = self.world.lock().unwrap();
		match self.world_attr(&world, ino.0, at) {
			Some(attr) => reply.attr(&TTL, &attr),
			None => reply.error(Errno::ENOENT),
		}
	}

	fn setattr(
		&self,
		_req: &Request,
		ino: INodeNo,
		_mode: Option<u32>,
		_uid: Option<u32>,
		_gid: Option<u32>,
		size: Option<u64>,
		_atime: Option<TimeOrNow>,
		_mtime: Option<TimeOrNow>,
		_ctime: Option<SystemTime>,
		_fh: Option<FileHandle>,
		_crtime: Option<SystemTime>,
		_chgtime: Option<SystemTime>,
		_bkuptime: Option<SystemTime>,
		_flags: Option<BsdFileFlags>,
		reply: ReplyAttr,
	) {
		let _chain = courier::one_syscall(courier::PATIENCE);
		// Everything but the size (chmod, chown, utimens) is accepted and
		// ignored: the mode is the mount's, and time is the entry's own.
		// A truncate belongs to an open write buffer, which is the room's.
		if let Route::Room(bit, at) = route(ino.0) {
			if read_only(bit) {
				reply.error(Errno::EROFS);
				return;
			}
			return match self.room(bit, |room| {
				if let Some(size) = size {
					room.truncate(at, size)?;
				}
				room.attr(at)
			}) {
				Ok(meta) => reply.attr(&TTL, &self.attr(Stat::of(meta, bit))),
				Err(errno) => reply.error(Errno::from_i32(errno)),
			};
		}
		let at = match route(ino.0) {
			Route::World(at) => at,
			_ => ROOT_INO,
		};
		let mut world = self.world.lock().unwrap();
		if let Some(size) = size
			&& let Err(errno) = world.truncate(at, size)
		{
			reply.error(Errno::from_i32(errno));
			return;
		}
		match self.world_attr(&world, ino.0, at) {
			Some(attr) => reply.attr(&TTL, &attr),
			None => reply.error(Errno::ENOENT),
		}
	}

	fn mknod(
		&self,
		_req: &Request,
		parent: INodeNo,
		name: &OsStr,
		mode: u32,
		_umask: u32,
		_rdev: u32,
		reply: ReplyEntry,
	) {
		let _chain = courier::one_syscall(courier::PATIENCE);
		// No room here makes sockets, fifos or devices — a birth is a file
		if mode & libc::S_IFMT != libc::S_IFREG {
			reply.error(Errno::EPERM);
			return;
		}
		let Some(name) = name.to_str() else {
			reply.error(Errno::EINVAL);
			return;
		};
		if takes_a_door(parent.0, name) {
			reply.error(Errno::EEXIST);
			return;
		}
		// A birth, same as create — it commits on the last close
		if let Some((bit, at)) = route(parent.0).room() {
			return match self.room(bit, |room| room.create(at, name)) {
				Ok(meta) => self.found(reply, &self.attr(Stat::of(meta, bit))),
				Err(errno) => reply.error(Errno::from_i32(errno)),
			};
		}
		let Route::World(at) = route(parent.0) else {
			reply.error(Errno::ENOENT);
			return;
		};
		let born = {
			let mut world = self.world.lock().unwrap();
			match world.create(at, name, false) {
				Ok(ino) => self.world_attr(&world, ino, ino).ok_or(libc::EIO),
				Err(errno) => Err(errno),
			}
		};
		match born {
			Ok(attr) => self.found(reply, &attr),
			Err(errno) => reply.error(Errno::from_i32(errno)),
		}
	}

	fn mkdir(
		&self,
		_req: &Request,
		parent: INodeNo,
		name: &OsStr,
		_mode: u32,
		_umask: u32,
		reply: ReplyEntry,
	) {
		let _chain = courier::one_syscall(courier::PATIENCE);
		let Some(name) = name.to_str() else {
			reply.error(Errno::EINVAL);
			return;
		};
		if takes_a_door(parent.0, name) {
			reply.error(Errno::EEXIST);
			return;
		}
		// The tree room is the one place mkdir means mkdir — including at
		// the root itself now that `tree/` retired into it. Flat means flat
		// in the dock, and the read-only rooms say `EROFS`: both refusals
		// are the room's own ([`Room`]'s defaults and overrides).
		if let Some((bit, at)) = route(parent.0).room() {
			return match self.room(bit, |room| room.mkdir(at, name)) {
				Ok(meta) => self.found(reply, &self.attr(Stat::of(meta, bit))),
				Err(errno) => reply.error(Errno::from_i32(errno)),
			};
		}
		// Children are made by making files; the dir is derived
		reply.error(Errno::EPERM);
	}

	fn unlink(&self, _req: &Request, parent: INodeNo, name: &OsStr, reply: ReplyEmpty) {
		let _chain = courier::one_syscall(courier::PATIENCE);
		let Some(name) = name.to_str() else {
			reply.error(Errno::ENOENT);
			return;
		};
		// A door isn't a real tree entry to unlink. `unshadow_root_name` is
		// `lookup`'s reverse-resolution only, this wave — a rare folder
		// shadowed off a door's bare name (docs/dacru.md §Rooms) reads and
		// opens fine under its shadowed name, but isn't unlinkable by it
		// yet: `name` here must be its real one.
		if takes_a_door(parent.0, name) {
			reply.error(Errno::EPERM);
			return;
		}
		if let Some((bit, at)) = route(parent.0).room() {
			return match self.room(bit, |room| room.unlink(at, name)) {
				Ok(()) => reply.ok(),
				Err(errno) => reply.error(Errno::from_i32(errno)),
			};
		}
		let Route::World(at) = route(parent.0) else {
			reply.error(Errno::ENOENT);
			return;
		};
		self.decided(|world| world.unlink(at, name), reply)
	}

	fn rmdir(&self, _req: &Request, parent: INodeNo, name: &OsStr, reply: ReplyEmpty) {
		let _chain = courier::one_syscall(courier::PATIENCE);
		let Some(name) = name.to_str() else {
			reply.error(Errno::ENOENT);
			return;
		};
		if takes_a_door(parent.0, name) {
			reply.error(Errno::EPERM);
			return;
		}
		if let Some((bit, at)) = route(parent.0).room() {
			return match self.room(bit, |room| room.rmdir(at, name)) {
				Ok(()) => reply.ok(),
				Err(errno) => reply.error(Errno::from_i32(errno)),
			};
		}
		let Route::World(at) = route(parent.0) else {
			reply.error(Errno::ENOENT);
			return;
		};
		match self.world.lock().unwrap().rmdir(at, name) {
			Ok(()) => reply.ok(),
			Err(errno) => reply.error(Errno::from_i32(errno)),
		}
	}

	fn rename(
		&self,
		_req: &Request,
		parent: INodeNo,
		name: &OsStr,
		newparent: INodeNo,
		newname: &OsStr,
		flags: RenameFlags,
		reply: ReplyEmpty,
	) {
		let _chain = courier::one_syscall(courier::PATIENCE);
		if flags.contains(RenameFlags::RENAME_EXCHANGE) {
			reply.error(Errno::EINVAL);
			return;
		}
		let (Some(name), Some(newname)) = (name.to_str(), newname.to_str()) else {
			reply.error(Errno::ENOENT);
			return;
		};
		// A door is never a source (nothing to move) or a destination (the
		// name's taken) for a plain rename
		if takes_a_door(parent.0, name) {
			reply.error(Errno::EPERM);
			return;
		}
		if takes_a_door(newparent.0, newname) {
			reply.error(Errno::EEXIST);
			return;
		}
		let (from, to) = (route(parent.0).room(), route(newparent.0).room());
		// Inside one room a rename is that room's own gesture.
		if let (Some((bit, at)), Some((to_bit, to_at))) = (from, to)
			&& bit == to_bit
		{
			return match self.room(bit, |room| room.rename(at, name, to_at, newname)) {
				Ok(()) => reply.ok(),
				Err(errno) => reply.error(Errno::from_i32(errno)),
			};
		}
		// Across a boundary: whichever end doesn't sell a rename refuses in
		// its own words first. Asking it costs nothing — a room that never
		// moves anything moves nothing here either — and it keeps the
		// `EROFS`/`EPERM` a person can act on, where a bare `EXDEV` would
		// send `mv` off to copy a whole tree into a room that then refuses
		// every byte of it.
		for (bit, at) in [from, to].into_iter().flatten() {
			if !moves(bit) {
				return match self.room(bit, |room| room.rename(at, name, at, newname)) {
					Ok(()) => reply.ok(),
					Err(errno) => reply.error(Errno::from_i32(errno)),
				};
			}
		}
		// Two rooms that both move things, but not the same one: not
		// expressible. `EXDEV`, and `mv` falls back to copy+delete — which
		// is a birth, and correct.
		let (Route::World(at), Route::World(to_at)) = (route(parent.0), route(newparent.0))
		else {
			reply.error(Errno::EXDEV);
			return;
		};
		self.decided(
			|world| {
				if flags.contains(RenameFlags::RENAME_NOREPLACE)
					&& world.lookup(to_at, newname).is_some()
				{
					return Err(libc::EEXIST);
				}
				world.rename(at, name, to_at, newname)
			},
			reply,
		)
	}

	fn create(
		&self,
		_req: &Request,
		parent: INodeNo,
		name: &OsStr,
		_mode: u32,
		_umask: u32,
		flags: i32,
		reply: ReplyCreate,
	) {
		let _chain = courier::one_syscall(courier::PATIENCE);
		let Some(name) = name.to_str() else {
			reply.error(Errno::EINVAL);
			return;
		};
		if takes_a_door(parent.0, name) {
			reply.error(Errno::EEXIST);
			return;
		}
		// Dropping a file into a room that takes them is a birth: buffered
		// now, spooled + journaled on the last close — the dock posts it to
		// the gallery's upload door, the tree room links it into the tree.
		if let Some((bit, at)) = route(parent.0).room() {
			return match self.room(bit, |room| room.create(at, name)) {
				Ok(meta) => self.born(reply, &self.attr(Stat::of(meta, bit))),
				Err(errno) => reply.error(Errno::from_i32(errno)),
			};
		}
		let Route::World(at) = route(parent.0) else {
			reply.error(Errno::ENOENT);
			return;
		};
		let born = {
			let mut world = self.world.lock().unwrap();
			match world.create(at, name, flags & libc::O_TRUNC != 0) {
				Ok(ino) => {
					world.open_file(ino);
					self.world_attr(&world, ino, ino).ok_or(libc::EIO)
				},
				Err(errno) => Err(errno),
			}
		};
		match born {
			Ok(attr) => self.born(reply, &attr),
			Err(errno) => reply.error(Errno::from_i32(errno)),
		}
	}

	fn open(&self, _req: &Request, ino: INodeNo, flags: OpenFlags, reply: ReplyOpen) {
		let _chain = courier::one_syscall(courier::PATIENCE);
		let (write, trunc) = opening(flags);
		// The gesture that moves bytes: the room faults its payload in (or
		// hits the cache), then we hand out a plain handle
		if let Route::Room(bit, at) = route(ino.0) {
			return match self.room(bit, |room| room.open(at, write, trunc)) {
				Ok(()) => reply.opened(FileHandle(0), FopenFlags::empty()),
				Err(errno) => reply.error(Errno::from_i32(errno)),
			};
		}
		let Route::World(at) = route(ino.0) else {
			reply.error(Errno::ENOENT);
			return;
		};
		let mut world = self.world.lock().unwrap();
		if !world.is_file(at) {
			reply.error(Errno::ENOENT);
			return;
		}
		if trunc && let Err(errno) = world.truncate(at, 0) {
			reply.error(Errno::from_i32(errno));
			return;
		}
		world.open_file(at);
		reply.opened(FileHandle(0), FopenFlags::empty());
	}

	fn read(
		&self,
		_req: &Request,
		ino: INodeNo,
		_fh: FileHandle,
		offset: u64,
		size: u32,
		_flags: OpenFlags,
		_lock_owner: Option<LockOwner>,
		reply: ReplyData,
	) {
		let _chain = courier::one_syscall(courier::PATIENCE);
		if let Route::Room(bit, at) = route(ino.0) {
			return match self.room(bit, |room| room.read(at, offset, size)) {
				Ok(bytes) => reply.data(&bytes),
				Err(errno) => reply.error(Errno::from_i32(errno)),
			};
		}
		let Route::World(at) = route(ino.0) else {
			reply.error(Errno::ENOENT);
			return;
		};
		let world = self.world.lock().unwrap();
		match world.read_bytes(at) {
			Some(bytes) => reply.data(&room::slice(bytes, offset, size)),
			None => reply.error(Errno::ENOENT),
		}
	}

	fn write(
		&self,
		_req: &Request,
		ino: INodeNo,
		_fh: FileHandle,
		offset: u64,
		data: &[u8],
		_write_flags: WriteFlags,
		_flags: OpenFlags,
		_lock_owner: Option<LockOwner>,
		reply: ReplyWrite,
	) {
		let _chain = courier::one_syscall(courier::PATIENCE);
		if let Route::Room(bit, at) = route(ino.0) {
			return match self.room(bit, |room| room.write(at, offset, data)) {
				Ok(n) => reply.written(n),
				Err(errno) => reply.error(Errno::from_i32(errno)),
			};
		}
		let Route::World(at) = route(ino.0) else {
			reply.error(Errno::ENOENT);
			return;
		};
		match self.world.lock().unwrap().write(at, offset, data) {
			Ok(n) => reply.written(n),
			Err(errno) => reply.error(Errno::from_i32(errno)),
		}
	}

	fn flush(
		&self,
		_req: &Request,
		_ino: INodeNo,
		_fh: FileHandle,
		_lock_owner: LockOwner,
		reply: ReplyEmpty,
	) {
		// Deliberately not a commit: flush fires on *every* close of a
		// dup'd fd — a shell redirect's O_TRUNC would publish the empty
		// in-between state as a real version. The saves are fsync (the
		// durability gesture) and release (the last close).
		reply.ok();
	}

	fn fsync(
		&self,
		_req: &Request,
		ino: INodeNo,
		_fh: FileHandle,
		_datasync: bool,
		reply: ReplyEmpty,
	) {
		let _chain = courier::one_syscall(courier::PATIENCE);
		// Nothing of a room's is dirty in a way an fsync could hurry: the
		// read-only rooms hold nothing of ours, and a birth's buffer is
		// already on its way to the spool at release.
		if let Route::Room(..) = route(ino.0) {
			reply.ok();
			return;
		}
		let at = match route(ino.0) {
			Route::World(at) => at,
			_ => ROOT_INO,
		};
		self.decided(|world| Ok(world.commit(at)), reply)
	}

	fn release(
		&self,
		_req: &Request,
		ino: INodeNo,
		_fh: FileHandle,
		_flags: OpenFlags,
		_lock_owner: Option<LockOwner>,
		_flush: bool,
		reply: ReplyEmpty,
	) {
		let _chain = courier::one_syscall(courier::PATIENCE);
		// The last close is the commit: spool, journal, drain
		if let Route::Room(bit, at) = route(ino.0) {
			return match self.room(bit, |room| room.release(at)) {
				// Every room here answers `None`: a birth in the tree or on
				// the dock rides its own queue, not this close. The arm
				// exists because the world's release doesn't, and the day
				// the world is a `Room` this is the line that carries it.
				Ok(None) => reply.ok(),
				Ok(Some(action)) => self.acted(&[action], reply),
				Err(errno) => reply.error(Errno::from_i32(errno)),
			};
		}
		let at = match route(ino.0) {
			Route::World(at) => at,
			_ => ROOT_INO,
		};
		self.decided(|world| Ok(world.release(at)), reply)
	}

	fn readdir(
		&self,
		_req: &Request,
		ino: INodeNo,
		_fh: FileHandle,
		offset: u64,
		reply: ReplyDirectory,
	) {
		let _chain = courier::one_syscall(courier::PATIENCE);
		let mut page = Page::new(reply, offset);
		if let Route::Room(bit, at) = route(ino.0) {
			// `kurji/`'s own top level also carries the facet rooms
			// (`by-date/`, `by-kind/`, …) — the old facets, now living where
			// views live (docs/kurji.md) — and, past those, the asker's own
			// views. A record's own name always wins a same-named facet room
			// or view, so the merge asks the dock about each one by name
			// instead of rebuilding a set of every name it holds per page.
			// They ride *in front of* the records, which is what makes their
			// row numbers the same on every page of a listing that is being
			// read while it changes — behind fifty thousand records their
			// places would move with the count.
			let extra = if at == kurji::KURJI_ROOT_INO {
				self.kurji_root_extras()
			} else {
				Vec::new()
			};
			let from = page.from_after(HEAD + extra.len() as u64);
			let rows = self.room(bit, |room| room.readdir(at, from));
			let rows = match rows {
				Ok(rows) => rows,
				Err(errno) => return page.error(errno),
			};
			page.head(ino.0, ROOT_INO);
			page.page(extra);
			page.skipped(from);
			page.page(rows);
			return page.ok();
		}
		// The mount root lists the four doors, then the user's own tree —
		// the notes list behind `chunks/`, whose inside is the world's root
		if ino.0 == ROOT_INO {
			let doors = [
				(BY_ID_INO, BY_ID_NAME),
				(hosts::HOSTS_ROOT_INO, hosts::HOSTS_NAME),
				(CHUNKS_INO, CHUNKS_NAME),
				(kurji::KURJI_ROOT_INO, kurji::KURJI_NAME),
			];
			// …and, past them, the user's own tree: whatever a person
			// organized rides here under its own names, unless one collides
			// with a door's, which the door wins honestly
			// ([`shadow_root_name`]). One tree lock answers the page and every
			// shadowed name in it — and no world lock at all, which is what
			// retires the mount's one nested pair.
			let from = page.from_after(HEAD + doors.len() as u64);
			let rows = self.room(Bit::Tree, |room| {
				room
					.readdir(canon::TREE_ROOT_INO, from)
					// Never a frozen root: a tree still on its way (or offline)
					// shows just the four doors, refreshed behind the answer
					.unwrap_or_default()
					.into_iter()
					.map(|mut e| {
						if is_door_name(&e.name) {
							e.name = shadow_root_name(&e.name, room.badges(e.ino).id.as_deref());
						}
						e
					})
					.collect::<Vec<_>>()
			});
			page.head(ROOT_INO, ROOT_INO);
			for (door, name) in doors {
				if !page.row(door, true, name) {
					return page.ok();
				}
			}
			page.skipped(from);
			page.page(rows);
			return page.ok();
		}
		let Route::World(at) = route(ino.0) else {
			return page.error(libc::ENOENT);
		};
		// `..` points at the chunk door: a multi-parent note has no single
		// parent, and the kernel resolves `..` itself on real path walks
		// anyway. The door's own `..` is the mount root.
		let up = if at == ROOT_INO { ROOT_INO } else { CHUNKS_INO };
		let from = page.from_after(HEAD).max(0) as usize;
		let world = self.world.lock().unwrap();
		match world.entries(at) {
			Some(entries) => {
				page.head(ino.0, up);
				page.skipped(from as i64);
				for entry in entries.iter().skip(from) {
					if !page.row(entry.ino, entry.is_dir, &entry.name) {
						break;
					}
				}
			},
			// A grace dir readdir tells only the truth: itself and up
			None if world.is_dir(at) => page.head(ino.0, up),
			None => return page.error(libc::ENOENT),
		}
		page.ok();
	}

	fn getxattr(
		&self,
		_req: &Request,
		ino: INodeNo,
		name: &OsStr,
		size: u32,
		reply: ReplyXattr,
	) {
		let _chain = courier::one_syscall(courier::PATIENCE);
		let badges = match route(ino.0) {
			Route::Room(bit, at) => self.room(bit, |room| room.badges(at)),
			Route::Root | Route::World(_) => {
				let world = self.world.lock().unwrap();
				if ino.0 == ROOT_INO {
					// The one badge that isn't an entry's: how long the node
					// hasn't known us. Absent while signed in.
					return match (name.to_str(), world.signed_out) {
						(Some(XATTR_SIGNED_OUT), Some(since)) => {
							xattr_reply(reply, size, since.to_string().as_bytes())
						},
						_ => reply.error(Errno::NO_XATTR),
					};
				}
				let at = match route(ino.0) {
					Route::World(at) => at,
					_ => ROOT_INO,
				};
				self.world_badges(&world, at)
			},
		};
		match badge_of(&badges, name.to_str()) {
			Some(value) => xattr_reply(reply, size, value.as_bytes()),
			None => reply.error(Errno::NO_XATTR),
		}
	}

	fn listxattr(&self, _req: &Request, ino: INodeNo, size: u32, reply: ReplyXattr) {
		let _chain = courier::one_syscall(courier::PATIENCE);
		let badges = match route(ino.0) {
			Route::Room(bit, at) => self.room(bit, |room| room.badges(at)),
			Route::Root | Route::World(_) => {
				let world = self.world.lock().unwrap();
				if ino.0 == ROOT_INO {
					let names = if world.signed_out.is_some() {
						format!("{XATTR_SIGNED_OUT}\0")
					} else {
						String::new()
					};
					return xattr_reply(reply, size, names.as_bytes());
				}
				let at = match route(ino.0) {
					Route::World(at) => at,
					_ => ROOT_INO,
				};
				self.world_badges(&world, at)
			},
		};
		xattr_reply(reply, size, badge_names(&badges).as_bytes());
	}
}

impl DacruFs {
	/// What the dock's own top level carries besides its records: lanli's
	/// renderings, then the asker's views — each one dropped if the dock
	/// holds a record by that name (a record's name wins), and a view
	/// dropped if a rendering already wears it.
	///
	/// Two locks, one at a time, never nested — and the dock is asked by
	/// name (a map hit) instead of for its whole listing, which is what
	/// used to rebuild a set of every record's name on every page (P3).
	fn kurji_root_extras(&self) -> Vec<room::Entry> {
		let rooms = self.facets.lock().unwrap().rooms();
		let mut kurji = self.kurji.lock().unwrap();
		let views = kurji.root_view_rows().unwrap_or_else(|errno| {
			log::debug!(
				"dock: the views tier didn't answer this readdir ({errno}); the rest of the \
				 mount still does."
			);
			Vec::new()
		});
		let mut extra: Vec<room::Entry> = Vec::with_capacity(rooms.len() + views.len());
		for row in rooms.into_iter().chain(views) {
			if extra.iter().any(|had| had.name == row.name) {
				continue; // a rendering already wears this name
			}
			if Room::lookup(&mut *kurji, kurji::KURJI_ROOT_INO, &row.name).is_ok() {
				continue; // a record of the dock's own wins its name
			}
			extra.push(row);
		}
		extra
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	/// **Seam 4's gate** (docs/kurji.md): "a fresh mount lists exactly four
	/// doors" — the part provable with no kernel. The syscall wiring around
	/// this (`lookup`/`readdir` at `ROOT_INO`) can't run without a real
	/// mount, but the set they consult, and the blocklist that keeps a
	/// user's own tree from losing one of these names silently, are pure.
	#[test]
	fn the_root_lists_four_doors_and_everything_else_is_yours() {
		let doors = root_doors();
		assert_eq!(doors, [".by-id", "hosts", "chunks", "kurji"]);
		for door in doors {
			assert!(is_door_name(door), "{door} is a door");
			assert!(takes_a_door(ROOT_INO, door), "at the root it's the door's");
			assert!(!takes_a_door(CHUNKS_INO, door), "deeper in, it's a name");
		}
		// A person's own folder is never one of these, whatever it's named
		assert!(!is_door_name("photos"));
		assert!(!is_door_name("quantum"));
		assert!(!is_door_name(""));
	}

	/// A folder the user's tree already held under a door's bare name (the
	/// real case: `hosts/` predates the doors) is never silently hidden —
	/// the door wins the name, the folder keeps its place under a name
	/// nothing else can mint, and the transform is exactly reversible so
	/// `lookup` can walk back to it.
	#[test]
	fn a_same_named_folder_is_shadowed_never_hidden() {
		assert_eq!(
			shadow_root_name("hosts", Some("babab_dabab")),
			"hosts_babab_dabab"
		);
		assert_eq!(shadow_root_name("hosts", None), "hosts_pending");
		assert_eq!(unshadow_root_name("hosts_babab_dabab"), Some("hosts"));
		assert_eq!(unshadow_root_name("hosts_pending"), Some("hosts"));
		assert_eq!(unshadow_root_name("kurji_x"), Some("kurji"));
		assert_eq!(unshadow_root_name(".by-id_x"), Some(".by-id"));
		// A bare door name, or a name that merely starts with one, is not
		// a collision — nothing to reverse
		assert_eq!(
			unshadow_root_name("chunks"),
			None,
			"the bare name isn't shadowed"
		);
		assert_eq!(unshadow_root_name("hostsomething"), None);
		assert_eq!(unshadow_root_name("photos"), None);
	}

	/// The registry, from this side of the seam: every inode reaches
	/// exactly one room, the mount root is the tree room's root under the
	/// kernel's name for it, and the chunk door is the world's root under
	/// its own. This is what the five hand-maintained bit masks and the
	/// `CHUNKS_INO` literal used to say, once per room per syscall (D1).
	#[test]
	fn every_inode_routes_to_one_room_and_writes_know_where_they_go() {
		assert_eq!(route(ROOT_INO), Route::Root);
		assert_eq!(
			route(ROOT_INO).room(),
			Some((Bit::Tree, canon::TREE_ROOT_INO)),
			"a write at the mount root is the tree room's"
		);
		assert_eq!(
			route(CHUNKS_INO),
			Route::World(ROOT_INO),
			"the door is the world's root, translated here and nowhere else"
		);
		assert_eq!(route(CHUNKS_INO).room(), None, "the world is not a Room");
		for (ino, bit) in [
			(hosts::HOSTS_ROOT_INO, Bit::Hosts),
			(canon::TREE_ROOT_INO, Bit::Tree),
			(kurji::KURJI_ROOT_INO, Bit::Kurji),
			(room::FACET_BIT | 3, Bit::Facets),
		] {
			assert_eq!(route(ino), Route::Room(bit, ino));
			assert_eq!(route(ino).room(), Some((bit, ino)));
		}
		// The world's own notes count upward from 1 and wear no bit
		assert_eq!(route(7), Route::World(7));
		assert_eq!(route(BY_ID_INO), Route::World(BY_ID_INO));
	}

	/// What each door sells, said once: the attic and the renderings sell
	/// no writing (so a `mv` into them is `EROFS`, not a copy the room
	/// would refuse a byte at a time), the tree is the room you organize,
	/// and the dock takes new files but never a rewrite of a record.
	#[test]
	fn a_rooms_perms_say_what_it_sells() {
		assert_eq!(perms(Bit::Hosts), (0o555, 0o444));
		assert_eq!(perms(Bit::Facets), (0o555, 0o444));
		assert_eq!(perms(Bit::Tree), (0o755, 0o644));
		assert_eq!(perms(Bit::Kurji), (0o755, 0o444));
		assert!(read_only(Bit::Hosts) && read_only(Bit::Facets));
		assert!(!read_only(Bit::Tree) && !read_only(Bit::Kurji));
		assert!(!read_only(Bit::World), "notes are text you edit");
	}

	/// One stat, four rooms: the same fourteen fields, and the only thing
	/// a room changes is the permission its door sells (D4 — there were
	/// six of these builders, and `hosts_attr` was the one the other three
	/// patched a field of afterwards).
	#[test]
	fn a_rooms_stat_is_one_shape_wearing_that_rooms_perms() {
		let file = Meta {
			ino: room::KURJI_BIT | 4,
			is_dir: false,
			size: 1234,
			mtime_ns: 42_000_000_000,
		};
		let dir = Meta {
			is_dir: true,
			size: 0,
			..file
		};
		for (bit, want_dir, want_file) in [
			(Bit::Hosts, 0o555, 0o444),
			(Bit::Facets, 0o555, 0o444),
			(Bit::Tree, 0o755, 0o644),
			(Bit::Kurji, 0o755, 0o444),
		] {
			assert_eq!(Stat::of(file, bit).perm, want_file, "{bit:?} files");
			assert_eq!(Stat::of(dir, bit).perm, want_dir, "{bit:?} dirs");
		}
		let stat = Stat::of(file, Bit::Tree);
		assert_eq!((stat.ino, stat.size, stat.nlink), (file.ino, 1234, 1));
		assert_eq!(
			(stat.mtime_ns, stat.crtime_ns),
			(42_000_000_000, 42_000_000_000),
			"a room stamps one time, and it is the entry's own"
		);
		// The world keeps seconds, and nothing else does
		assert_eq!(ns(42), 42_000_000_000);
		assert_eq!(ns(u64::MAX), u64::MAX, "no overflow, however wrong a clock");
	}

	/// One badge table, five rooms. The delta between them was never the
	/// code — it was which badges that room's entries can wear, which is
	/// [`Room::badges`]'s to say (D4).
	#[test]
	fn the_badges_an_entry_wears_are_the_rooms_to_name() {
		let none = Badges::default();
		assert_eq!(badge_of(&none, Some(XATTR_ID)), None);
		assert_eq!(badge_of(&none, Some(XATTR_PLACEHOLDER)), None);
		assert_eq!(badge_names(&none), "");

		let anchored = Badges {
			id: Some("babab_dabab".into()),
			pending: false,
			placeholder: false,
		};
		assert_eq!(badge_of(&anchored, Some(XATTR_ID)), Some("babab_dabab"));
		assert_eq!(badge_of(&anchored, Some(XATTR_PENDING)), None);
		assert_eq!(badge_names(&anchored), "user.talebox.id\0");

		// A birth the node hasn't taken yet: bytes here, no id yet — the
		// dock's badge, and (deliberately, this wave) the tree room's too
		let born = Badges {
			id: None,
			pending: true,
			placeholder: false,
		};
		assert_eq!(badge_of(&born, Some(XATTR_PENDING)), Some("1"));
		assert_eq!(badge_names(&born), "user.talebox.pending\0");

		// A file whose bytes are still on the node
		let away = Badges {
			id: Some("lakes".into()),
			pending: false,
			placeholder: true,
		};
		assert_eq!(badge_of(&away, Some(XATTR_PLACEHOLDER)), Some("1"));
		assert_eq!(
			badge_names(&away),
			"user.talebox.id\0user.talebox.placeholder\0"
		);
		assert_eq!(badge_of(&away, Some("user.talebox.nonesuch")), None);
		assert_eq!(badge_of(&away, None), None, "a name we can't read is none");
	}

	/// **The shadowing trap, pinned.** Every room still carries an
	/// inherent `readdir(ino)` that answers a *whole* listing — the shape
	/// this file called before the trait existed, and the one the talebox
	/// `it` suite drives. Rust resolves method-call syntax to an inherent
	/// method before a trait's, so `room.readdir(ino)` on a concrete room
	/// would keep the quadratic listing and nothing would say so (P3).
	/// Dispatching through `&mut dyn Room` makes that impossible: a trait
	/// object has only the trait's methods, so the paged one is the only
	/// `readdir` there is to reach.
	#[test]
	fn the_dispatcher_reaches_the_paged_readdir_not_the_inherent_one() {
		#[derive(Default)]
		struct Twin {
			whole: usize,
			pages: Vec<i64>,
		}

		impl Twin {
			/// The inherent twin: the whole listing, every time.
			fn readdir(&mut self, _ino: u64) -> Result<Vec<room::Entry>, i32> {
				self.whole += 1;
				Ok(Vec::new())
			}
		}

		impl Room for Twin {
			fn attr(&mut self, _ino: u64) -> Result<Meta, i32> { Err(libc::ENOENT) }

			fn lookup(&mut self, _parent: u64, _name: &str) -> Result<Meta, i32> {
				Err(libc::ENOENT)
			}

			fn readdir(&mut self, _ino: u64, from: i64) -> Result<Vec<room::Entry>, i32> {
				self.pages.push(from);
				Ok(Vec::new())
			}

			fn open(&mut self, _ino: u64, _write: bool, _trunc: bool) -> Result<(), i32> {
				Ok(())
			}

			fn read(&mut self, _ino: u64, _offset: u64, _size: u32) -> Result<Vec<u8>, i32> {
				Err(libc::EIO)
			}

			fn release(&mut self, _ino: u64) -> Result<Option<Action>, i32> { Ok(None) }

			fn badges(&self, _ino: u64) -> Badges { Badges::default() }
		}

		let mut twin = Twin::default();
		// What `DacruFs::room` hands every arm
		let dispatched: &mut dyn Room = &mut twin;
		dispatched.readdir(1, 7).expect("a page");
		assert_eq!(twin.pages, [7], "the trait's paged readdir ran");
		assert_eq!(twin.whole, 0, "…and the whole-listing twin never did");
		// And the trap itself: on the concrete room, the inherent one still
		// wins — which is exactly why the dispatcher never holds one
		twin.readdir(1).expect("the inherent twin");
		assert_eq!((twin.whole, twin.pages.len()), (1, 1));
	}

	/// A `ReplyDirectory` the tests can hold: fuser hands one out only
	/// inside a live mount. `cap` is the kernel's buffer, in rows.
	struct Taken {
		rows: Vec<(u64, u64, String)>,
		cap: usize,
	}

	impl Rows for Taken {
		fn add(&mut self, ino: u64, at: u64, _kind: FileType, name: &str) -> bool {
			if self.rows.len() == self.cap {
				return true; // full — this row wasn't taken
			}
			self.rows.push((ino, at, name.into()));
			false
		}
	}

	fn entries(names: &[&str]) -> Vec<room::Entry> {
		names
			.iter()
			.enumerate()
			.map(|(n, name)| room::Entry {
				name: (*name).into(),
				ino: 100 + n as u64,
				is_dir: false,
			})
			.collect()
	}

	/// One listing, page by page, the way the kernel reads one: `.`, `..`,
	/// then the room's rows — every row exactly once, in order, however
	/// small the buffer, and nothing before the offset is ever built (P3:
	/// `from` is what the room is asked for, and it is never 0 twice).
	#[test]
	fn a_listing_pages_by_offset_and_names_every_row_once() {
		let all = entries(&["a", "b", "c", "d", "e"]);
		let mut asked: Vec<i64> = Vec::new();
		let mut seen: Vec<String> = Vec::new();
		let mut offset = 0u64;
		// Two rows per page: enough to make `.`/`..` a page of their own
		for _ in 0..10 {
			let mut page = Page::new(
				Taken {
					rows: Vec::new(),
					cap: 2,
				},
				offset,
			);
			let from = page.from_after(HEAD);
			asked.push(from);
			page.head(1, 1);
			page.skipped(from);
			page.page(all.iter().skip(from.max(0) as usize).cloned());
			let taken = page.rows.rows;
			if taken.is_empty() {
				break;
			}
			offset = taken.last().unwrap().1;
			seen.extend(taken.into_iter().map(|(_, _, name)| name));
		}
		assert_eq!(seen, [".", "..", "a", "b", "c", "d", "e"]);
		// What the room was asked for, page by page. The first two pages
		// carried `.` and `..`, which are none of the room's rows, so it is
		// still asked from 0; after that each page asks past exactly the
		// rows the kernel took — never from 0 again, which is P3.
		assert_eq!(asked, [0, 0, 2, 4, 5]);
		assert!(
			asked.windows(2).all(|w| w[0] <= w[1]),
			"a listing never asks a room to go back"
		);
	}

	/// The offsets a kernel can hand back: the start, mid-listing, the
	/// last row, and past the end — each one answers the tail from there,
	/// once, and past-the-end answers nothing at all (never a panic).
	#[test]
	fn any_offset_answers_the_rest_of_the_listing_and_no_more() {
		let all = entries(&["a", "b", "c"]);
		for (offset, want) in [
			(0u64, vec![".", "..", "a", "b", "c"]),
			(1, vec!["..", "a", "b", "c"]),
			(2, vec!["a", "b", "c"]),
			(3, vec!["b", "c"]),
			(5, vec![]),
			(99, vec![]),
		] {
			let mut page = Page::new(
				Taken {
					rows: Vec::new(),
					cap: 99,
				},
				offset,
			);
			let from = page.from_after(HEAD);
			page.head(1, 1);
			page.skipped(from);
			page.page(all.iter().skip(from.max(0) as usize).cloned());
			let names: Vec<String> = page.rows.rows.into_iter().map(|r| r.2).collect();
			assert_eq!(names, want, "from offset {offset}");
		}
	}

	/// The dock's root and the mount root put rows of their own in front
	/// of a room's — the doors, the renderings — so what the room is asked
	/// for is the kernel's offset **less those**. Getting this wrong reads
	/// as a listing that repeats or skips rows halfway down.
	#[test]
	fn rows_of_our_own_shift_what_the_room_is_asked_for() {
		let doors = 4u64;
		let all = entries(&["x", "y"]);
		let mut seen: Vec<String> = Vec::new();
		let mut offset = 0u64;
		for _ in 0..10 {
			let mut page = Page::new(
				Taken {
					rows: Vec::new(),
					cap: 3,
				},
				offset,
			);
			let from = page.from_after(HEAD + doors);
			page.head(1, 1);
			let mut full = false;
			for door in 0..doors {
				if !page.row(10 + door, true, &format!("door{door}")) {
					full = true;
					break;
				}
			}
			if !full {
				page.skipped(from);
				page.page(all.iter().skip(from.max(0) as usize).cloned());
			}
			let taken = page.rows.rows;
			if taken.is_empty() {
				break;
			}
			offset = taken.last().unwrap().1;
			seen.extend(taken.into_iter().map(|(_, _, name)| name));
		}
		assert_eq!(seen, [
			".", "..", "door0", "door1", "door2", "door3", "x", "y"
		]);
	}

	/// **A forget must never take an inode a room still needs** (P14). The
	/// kernel holds one reference per answered `lookup` and gives back
	/// however many it likes per `forget`, so only the last one may reach
	/// the room — and an inode this file never counted stays, because "we
	/// never saw it looked up" is not "nobody is holding it".
	#[test]
	fn only_the_last_reference_lets_a_room_forget_an_inode() {
		let mut looked = HashMap::new();
		let ino = room::TREE_BIT | 5;
		held(&mut looked, ino);
		held(&mut looked, ino);
		assert!(
			!dropped(&mut looked, ino, 1),
			"one of two references back: somebody still has it open"
		);
		assert!(dropped(&mut looked, ino, 1), "the last one");
		assert!(looked.is_empty(), "and the count goes with it");

		// A forget for something nobody counted changes nothing
		assert!(!dropped(&mut looked, room::HOSTS_BIT | 9, 1));

		// The kernel may hand back more than it took (it batches); that is
		// the last reference, not an underflow
		held(&mut looked, ino);
		assert!(dropped(&mut looked, ino, 99));
		assert!(looked.is_empty());
	}

	/// The doors are nobody's to forget: the kernel does send `forget` for
	/// them (at unmount, or when one falls out of its cache), and a room
	/// that dropped its own root would answer `ENOENT` for everything
	/// inside it afterwards.
	#[test]
	fn the_doors_are_never_pruned() {
		for ino in [
			ROOT_INO,
			BY_ID_INO,
			CHUNKS_INO,
			hosts::HOSTS_ROOT_INO,
			kurji::KURJI_ROOT_INO,
			canon::TREE_ROOT_INO,
		] {
			assert!(is_door(ino), "{ino:#x} is a door");
		}
		assert!(!is_door(room::KURJI_BIT | 9));
		assert!(!is_door(7));
	}
}
