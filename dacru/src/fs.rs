//! The fuser glue: syscalls in, [`World`] answers out — and, since M2,
//! the [`HostsRoom`] beside it: every inode with [`hosts::HOSTS_BIT`] set
//! belongs to the attic, which is read-only (`EROFS` on every mutation)
//! and answers its own reads. Since M3's dock the [`MediaRoom`] is there
//! too ([`media::MEDIA_BIT`]): the counter as files — flat, mostly
//! reads, and a dropped file is a birth. The notes themselves sit behind
//! one more door, `chunks/` ([`CHUNKS_INO`]).
//!
//! Since seam 4 (docs/kurji.md "The mount contract") the root is exactly
//! four doors — `.by-id/`, `hosts/`, `chunks/`, `kurji/` — and nothing
//! else of ours: the `tree/` name retired, and what it named, the
//! [`TreeRoom`] ([`canon::TREE_BIT`], the canonical, writable,
//! human-organized tree whose mutations journal locally and drain to the
//! node's tree doors), mounts at the root itself, behind a blocklist of
//! those four names ([`is_door_name`]). The [`FacetRooms`]
//! ([`facets::FACET_BIT`]) — lanli's derived views, read-only, appearing
//! only when lanli answers — render under `kurji/` now, not beside the
//! doors.
//!
//! Deliberately thin — every decision (names, clashes, hard links,
//! grace, scratch, quota, the crawler rule) already happened in [`World`]
//! or the room, which is what keeps the macOS/Windows doors (File
//! Provider, Cloud Filter) possible later. Writes leave as [`Action`]s
//! through the [`Outbox`] — on disk before the syscall answers. Nothing
//! on this thread touches the wire (D9): the sync side and its courier
//! do, and a room that needs something not yet local waits on them,
//! bounded — see `dacru::courier`.

use std::{
	collections::HashSet,
	ffi::OsStr,
	sync::{Arc, Mutex},
	time::{Duration, SystemTime, UNIX_EPOCH},
};

use dacru::{
	canon::{self, TreeRoom},
	facets::{self, FacetRooms},
	hosts::{self, HostsRoom},
	media::{self, MediaRoom},
};
use fuser::{
	BsdFileFlags, Errno, FileAttr, FileHandle, FileType, Filesystem, FopenFlags,
	Generation, INodeNo, LockOwner, OpenFlags, RenameFlags, ReplyAttr, ReplyCreate,
	ReplyData, ReplyDirectory, ReplyEmpty, ReplyEntry, ReplyOpen, ReplyWrite, ReplyXattr,
	Request, TimeOrNow, WriteFlags,
};

use crate::{
	outbox::Outbox,
	world::{Action, BY_ID_INO, BY_ID_NAME, Entry, ROOT_INO, World},
};

/// The chunk room's door at the mount root. The notes were the whole
/// root once; now they live under `chunks/`, one of the four doors
/// beside `.by-id/`, `hosts/` and `kurji/` — everything else at the root
/// is the user's own tree. One inode outside every allocation range (bit
/// 60; the rooms hold 61–63), translated at this seam and nowhere else —
/// the world keeps calling its own root [`ROOT_INO`].
pub const CHUNKS_BIT: u64 = 1 << 60;
pub const CHUNKS_INO: u64 = CHUNKS_BIT | 1;
pub const CHUNKS_NAME: &str = "chunks";

/// The world's inode behind a FUSE one: the door is the world's root.
fn to_world(ino: u64) -> u64 { if ino == CHUNKS_INO { ROOT_INO } else { ino } }

/// The mount contract's four doors, in the order `docs/kurji.md` lists
/// them. Nothing else may win one of these names at the root, ever — a
/// person who wants a fifth makes a symlink, their own verb.
fn root_doors() -> [&'static str; 4] {
	[
		BY_ID_NAME,
		hosts::HOSTS_NAME,
		CHUNKS_NAME,
		media::MEDIA_NAME,
	]
}

/// Is `name` one of the four doors?
fn is_door_name(name: &str) -> bool { root_doors().contains(&name) }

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

pub struct DacruFs {
	world: Arc<Mutex<World>>,
	hosts: Arc<Mutex<HostsRoom>>,
	tree: Arc<Mutex<TreeRoom>>,
	facets: Arc<Mutex<FacetRooms>>,
	media: Arc<Mutex<MediaRoom>>,
	outbox: Outbox,
	uid: u32,
	gid: u32,
}

impl DacruFs {
	pub fn new(
		world: Arc<Mutex<World>>,
		hosts: Arc<Mutex<HostsRoom>>,
		tree: Arc<Mutex<TreeRoom>>,
		facets: Arc<Mutex<FacetRooms>>,
		media: Arc<Mutex<MediaRoom>>,
		outbox: Outbox,
	) -> Self {
		Self {
			world,
			hosts,
			tree,
			facets,
			media,
			outbox,
			// SAFETY: no arguments, no failure modes — the process's own ids
			uid: unsafe { libc::getuid() },
			gid: unsafe { libc::getgid() },
		}
	}

	/// The ack: what the world decided is on disk before the syscall
	/// answers, and a save nobody will carry is an error, not a success.
	fn act(&self, actions: Vec<Action>) -> Result<(), i32> { self.outbox.push(actions) }

	/// [`Self::act`], answered.
	fn acted(&self, actions: Vec<Action>, reply: ReplyEmpty) {
		match self.act(actions) {
			Ok(()) => reply.ok(),
			Err(errno) => reply.error(Errno::from_i32(errno)),
		}
	}

	fn attr(&self, world: &World, ino: u64) -> Option<FileAttr> {
		if world.is_dir(ino) {
			let (created, modified) = world
				.note_of_dir(ino)
				.map(|n| (n.created, n.modified))
				.unwrap_or((0, 0));
			return Some(self.dir_attr(ino, created, modified));
		}
		let (size, created, modified) = world.file_meta(ino)?;
		Some(FileAttr {
			ino: INodeNo(ino),
			size,
			blocks: size.div_ceil(512),
			atime: t(modified),
			mtime: t(modified),
			ctime: t(modified),
			crtime: t(created),
			kind: FileType::RegularFile,
			perm: 0o644,
			nlink: world.nlink_of(ino),
			uid: self.uid,
			gid: self.gid,
			rdev: 0,
			blksize: 4096,
			flags: 0,
		})
	}

	/// [`Self::attr`] through the door: the chunk room's root wears
	/// [`CHUNKS_INO`] outside and [`ROOT_INO`] inside.
	fn world_attr(&self, world: &World, ino: u64) -> Option<FileAttr> {
		let mut attr = self.attr(world, to_world(ino))?;
		if ino == CHUNKS_INO {
			attr.ino = INodeNo(CHUNKS_INO);
		}
		Some(attr)
	}

	fn dir_attr(&self, ino: u64, created: u64, modified: u64) -> FileAttr {
		FileAttr {
			ino: INodeNo(ino),
			size: 0,
			blocks: 0,
			atime: t(modified),
			mtime: t(modified),
			ctime: t(modified),
			crtime: t(created),
			kind: FileType::Directory,
			// `.by-id/` takes no births; everywhere else, files make files
			perm: if ino == BY_ID_INO { 0o555 } else { 0o755 },
			nlink: 2,
			uid: self.uid,
			gid: self.gid,
			rdev: 0,
			blksize: 4096,
			flags: 0,
		}
	}

	/// The proquint behind an inode, file or derived dir
	fn id_of(world: &World, ino: u64) -> Option<String> {
		world
			.note_of_file(ino)
			.or_else(|| world.note_of_dir(ino))
			.map(|n| n.id.clone())
	}

	/// An attic entry's attributes. The perms say what the room enforces:
	/// read-only, so `DefaultPermissions` has the kernel refusing most
	/// writes before we even see them.
	fn hosts_attr(&self, meta: hosts::Meta) -> FileAttr {
		let mtime = UNIX_EPOCH + Duration::from_nanos(meta.mtime_ns);
		FileAttr {
			ino: INodeNo(meta.ino),
			size: meta.size,
			blocks: meta.size.div_ceil(512),
			atime: mtime,
			mtime,
			ctime: mtime,
			crtime: mtime,
			kind: if meta.is_dir {
				FileType::Directory
			} else {
				FileType::RegularFile
			},
			perm: if meta.is_dir { 0o555 } else { 0o444 },
			nlink: 1,
			uid: self.uid,
			gid: self.gid,
			rdev: 0,
			blksize: 4096,
			flags: 0,
		}
	}

	/// A tree entry's attributes — same shape, writable perms: this is the
	/// room you organize.
	fn tree_attr(&self, meta: hosts::Meta) -> FileAttr {
		let mut attr = self.hosts_attr(meta);
		attr.perm = if meta.is_dir { 0o755 } else { 0o644 };
		attr
	}

	/// A dock entry's attributes. The perms say what the room enforces:
	/// the room takes new files (0755), a record's bytes never change
	/// (0444) — the kernel refuses a rewrite before we even see it.
	fn media_attr(&self, meta: hosts::Meta) -> FileAttr {
		let mut attr = self.hosts_attr(meta);
		attr.perm = if meta.is_dir { 0o755 } else { 0o444 };
		attr
	}
}

fn t(secs: u64) -> SystemTime { UNIX_EPOCH + Duration::from_secs(secs) }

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

impl Filesystem for DacruFs {
	fn lookup(&self, _req: &Request, parent: INodeNo, name: &OsStr, reply: ReplyEntry) {
		let Some(name) = name.to_str() else {
			reply.error(Errno::ENOENT);
			return;
		};
		// The mount root is exactly the four doors, then the user's own
		// tree — a note titled "hosts" lives behind `chunks/`, never beside
		// it, and the tree room mounts here directly now that `tree/`
		// retired (docs/kurji.md "The mount contract").
		if parent.0 == ROOT_INO && name == BY_ID_NAME {
			let world = self.world.lock().unwrap();
			match self.world_attr(&world, BY_ID_INO) {
				Some(attr) => reply.entry(&TTL, &attr, Generation(0)),
				None => reply.error(Errno::ENOENT),
			}
			return;
		}
		if parent.0 == ROOT_INO && name == hosts::HOSTS_NAME {
			let meta = self.hosts.lock().unwrap().attr(hosts::HOSTS_ROOT_INO);
			match meta {
				Ok(meta) => reply.entry(&TTL, &self.hosts_attr(meta), Generation(0)),
				Err(errno) => reply.error(Errno::from_i32(errno)),
			}
			return;
		}
		if parent.0 == ROOT_INO && name == CHUNKS_NAME {
			let world = self.world.lock().unwrap();
			match self.world_attr(&world, CHUNKS_INO) {
				Some(attr) => reply.entry(&TTL, &attr, Generation(0)),
				None => reply.error(Errno::ENOENT),
			}
			return;
		}
		if parent.0 == ROOT_INO && name == media::MEDIA_NAME {
			let meta = self.media.lock().unwrap().attr(media::MEDIA_ROOT_INO);
			match meta {
				Ok(meta) => reply.entry(&TTL, &self.media_attr(meta), Generation(0)),
				Err(errno) => reply.error(Errno::from_i32(errno)),
			}
			return;
		}
		if parent.0 == ROOT_INO {
			// Everything else at the root is the user's own tree.
			match self.tree.lock().unwrap().lookup(canon::TREE_ROOT_INO, name) {
				Ok(meta) => {
					reply.entry(&TTL, &self.tree_attr(meta), Generation(0));
					return;
				},
				Err(libc::ENOENT) => {},
				Err(errno) => {
					reply.error(Errno::from_i32(errno));
					return;
				},
			}
			// Not a bare tree name — maybe it's a folder the tree already
			// held under a door's name, shadowed so the door could win it
			// without hiding the folder (docs/dacru.md §Rooms)
			if let Some(door) = unshadow_root_name(name) {
				let real = self.tree.lock().unwrap().lookup(canon::TREE_ROOT_INO, door);
				if let Ok(meta) = real {
					let id = self.tree.lock().unwrap().id_of(meta.ino);
					if shadow_root_name(door, id.as_deref()) == name {
						reply.entry(&TTL, &self.tree_attr(meta), Generation(0));
						return;
					}
				}
			}
			reply.error(Errno::ENOENT);
			return;
		}
		if facets::in_room(parent.0) {
			match self.facets.lock().unwrap().lookup(parent.0, name) {
				Ok(meta) => reply.entry(&TTL, &self.hosts_attr(meta), Generation(0)),
				Err(errno) => reply.error(Errno::from_i32(errno)),
			}
			return;
		}
		if media::in_room(parent.0) {
			// `kurji/`'s own top level also carries the facet rooms
			// (`by-date/`, `by-kind/`, …) and, past those, the asker's own
			// views (docs/kurji.md seam 4) — the fallback chain: a real
			// record's own name wins over a same-named facet room, which
			// wins over a same-named view.
			// Each rung is *bound* before it is matched on. A guard taken in
			// a `match` scrutinee lives as long as the whole `match`, so
			// `match self.media.lock()… { … self.media.lock() … }` is a
			// thread deadlocking against itself on a mutex that is not
			// reentrant — and fuser dispatches on one thread, so it takes
			// the whole mount with it, for every process, until it is
			// remounted. `ls -l kurji/` did exactly that: readdir names the
			// facet rooms, then the kernel looks each one up, and every one
			// of them misses the flat room and falls to this arm. The same
			// footgun is dodged the same way at the tree room's readdir.
			let found = self.media.lock().unwrap().lookup(parent.0, name);
			match found {
				Ok(meta) => reply.entry(&TTL, &self.media_attr(meta), Generation(0)),
				Err(libc::ENOENT) if parent.0 == media::MEDIA_ROOT_INO => {
					let room = self.facets.lock().unwrap().lookup_room(name);
					match room {
						Some(meta) => reply.entry(&TTL, &self.hosts_attr(meta), Generation(0)),
						None => {
							let view = self.media.lock().unwrap().root_view_lookup(name);
							match view {
								Ok(meta) => reply.entry(&TTL, &self.media_attr(meta), Generation(0)),
								Err(errno) => reply.error(Errno::from_i32(errno)),
							}
						},
					}
				},
				Err(errno) => reply.error(Errno::from_i32(errno)),
			}
			return;
		}
		if hosts::in_room(parent.0) {
			match self.hosts.lock().unwrap().lookup(parent.0, name) {
				Ok(meta) => reply.entry(&TTL, &self.hosts_attr(meta), Generation(0)),
				Err(errno) => reply.error(Errno::from_i32(errno)),
			}
			return;
		}
		if canon::in_room(parent.0) {
			match self.tree.lock().unwrap().lookup(parent.0, name) {
				Ok(meta) => reply.entry(&TTL, &self.tree_attr(meta), Generation(0)),
				Err(errno) => reply.error(Errno::from_i32(errno)),
			}
			return;
		}
		let world = self.world.lock().unwrap();
		match world.lookup(to_world(parent.0), name) {
			Some(entry) => match self.attr(&world, entry.ino) {
				Some(attr) => reply.entry(&TTL, &attr, Generation(0)),
				None => reply.error(Errno::ENOENT),
			},
			None => reply.error(Errno::ENOENT),
		}
	}

	fn getattr(
		&self,
		_req: &Request,
		ino: INodeNo,
		_fh: Option<FileHandle>,
		reply: ReplyAttr,
	) {
		if hosts::in_room(ino.0) {
			match self.hosts.lock().unwrap().attr(ino.0) {
				Ok(meta) => reply.attr(&TTL, &self.hosts_attr(meta)),
				Err(errno) => reply.error(Errno::from_i32(errno)),
			}
			return;
		}
		if canon::in_room(ino.0) {
			match self.tree.lock().unwrap().attr(ino.0) {
				Ok(meta) => reply.attr(&TTL, &self.tree_attr(meta)),
				Err(errno) => reply.error(Errno::from_i32(errno)),
			}
			return;
		}
		if facets::in_room(ino.0) {
			match self.facets.lock().unwrap().attr(ino.0) {
				Ok(meta) => reply.attr(&TTL, &self.hosts_attr(meta)),
				Err(errno) => reply.error(Errno::from_i32(errno)),
			}
			return;
		}
		if media::in_room(ino.0) {
			match self.media.lock().unwrap().attr(ino.0) {
				Ok(meta) => reply.attr(&TTL, &self.media_attr(meta)),
				Err(errno) => reply.error(Errno::from_i32(errno)),
			}
			return;
		}
		let world = self.world.lock().unwrap();
		match self.world_attr(&world, ino.0) {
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
		// The attic is read-only, and so are the derived rooms: nothing
		// about them is anyone's to set
		if hosts::in_room(ino.0) || facets::in_room(ino.0) {
			reply.error(Errno::EROFS);
			return;
		}
		if canon::in_room(ino.0) {
			// chmod/chown/utimens accepted and ignored, like the chunk room;
			// a truncate belongs to an open write buffer
			let mut room = self.tree.lock().unwrap();
			if let Some(size) = size
				&& let Err(errno) = room.truncate(ino.0, size)
			{
				reply.error(Errno::from_i32(errno));
				return;
			}
			match room.attr(ino.0) {
				Ok(meta) => reply.attr(&TTL, &self.tree_attr(meta)),
				Err(errno) => reply.error(Errno::from_i32(errno)),
			}
			return;
		}
		if media::in_room(ino.0) {
			// Same rule as the tree room's, one notch stricter: a truncate
			// belongs to a birth's open buffer, and a record's bytes are
			// nobody's to resize
			let mut room = self.media.lock().unwrap();
			if let Some(size) = size
				&& let Err(errno) = room.truncate(ino.0, size)
			{
				reply.error(Errno::from_i32(errno));
				return;
			}
			match room.attr(ino.0) {
				Ok(meta) => reply.attr(&TTL, &self.media_attr(meta)),
				Err(errno) => reply.error(Errno::from_i32(errno)),
			}
			return;
		}
		let mut world = self.world.lock().unwrap();
		if let Some(size) = size {
			if let Err(errno) = world.truncate(ino.0, size) {
				reply.error(Errno::from_i32(errno));
				return;
			}
		}
		// Everything else (chmod, chown, utimens) is accepted and ignored:
		// the mode is the mount's, and time is the note's `modified`
		match self.attr(&world, ino.0) {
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
		if hosts::in_room(parent.0) || facets::in_room(parent.0) {
			reply.error(Errno::EROFS);
			return;
		}
		if mode & libc::S_IFMT != libc::S_IFREG {
			reply.error(Errno::EPERM);
			return;
		}
		let Some(name) = name.to_str() else {
			reply.error(Errno::EINVAL);
			return;
		};
		if media::in_room(parent.0) {
			// A birth, same as create — it commits on the last close
			match self.media.lock().unwrap().create(parent.0, name) {
				Ok(meta) => reply.entry(&TTL, &self.media_attr(meta), Generation(0)),
				Err(errno) => reply.error(Errno::from_i32(errno)),
			}
			return;
		}
		if canon::in_room(parent.0) {
			// A birth, same as create — it commits on the last close
			match self.tree.lock().unwrap().create(parent.0, name) {
				Ok(meta) => reply.entry(&TTL, &self.tree_attr(meta), Generation(0)),
				Err(errno) => reply.error(Errno::from_i32(errno)),
			}
			return;
		}
		if parent.0 == ROOT_INO {
			// A door's name is never a file's to take — the door already
			// owns it. Everything else is the user's own tree.
			if is_door_name(name) {
				reply.error(Errno::EEXIST);
				return;
			}
			match self.tree.lock().unwrap().create(canon::TREE_ROOT_INO, name) {
				Ok(meta) => reply.entry(&TTL, &self.tree_attr(meta), Generation(0)),
				Err(errno) => reply.error(Errno::from_i32(errno)),
			}
			return;
		}
		let mut world = self.world.lock().unwrap();
		match world.create(to_world(parent.0), name, false) {
			Ok(ino) => match self.attr(&world, ino) {
				Some(attr) => reply.entry(&TTL, &attr, Generation(0)),
				None => reply.error(Errno::EIO),
			},
			Err(errno) => reply.error(Errno::from_i32(errno)),
		}
	}

	fn mkdir(
		&self,
		_req: &Request,
		_parent: INodeNo,
		_name: &OsStr,
		_mode: u32,
		_umask: u32,
		reply: ReplyEntry,
	) {
		if hosts::in_room(_parent.0) || facets::in_room(_parent.0) {
			reply.error(Errno::EROFS);
			return;
		}
		// Flat means flat: the counter refuses folders and so does the dock
		if media::in_room(_parent.0) {
			reply.error(Errno::EPERM);
			return;
		}
		// The tree room is the one place mkdir means mkdir — including at
		// the root itself now that `tree/` retired into it
		if canon::in_room(_parent.0) || _parent.0 == ROOT_INO {
			let Some(name) = _name.to_str() else {
				reply.error(Errno::EINVAL);
				return;
			};
			if _parent.0 == ROOT_INO && is_door_name(name) {
				// A door's name is never a folder's to take
				reply.error(Errno::EEXIST);
				return;
			}
			let tree_parent = if _parent.0 == ROOT_INO {
				canon::TREE_ROOT_INO
			} else {
				_parent.0
			};
			match self.tree.lock().unwrap().mkdir(tree_parent, name) {
				Ok(meta) => reply.entry(&TTL, &self.tree_attr(meta), Generation(0)),
				Err(errno) => reply.error(Errno::from_i32(errno)),
			}
			return;
		}
		// Children are made by making files; the dir is derived
		reply.error(Errno::EPERM);
	}

	fn unlink(&self, _req: &Request, parent: INodeNo, name: &OsStr, reply: ReplyEmpty) {
		if hosts::in_room(parent.0) || facets::in_room(parent.0) {
			reply.error(Errno::EROFS);
			return;
		}
		let Some(name) = name.to_str() else {
			reply.error(Errno::ENOENT);
			return;
		};
		if media::in_room(parent.0) {
			// Taking a photo off the counter is the gallery's own gesture,
			// not the dock's — the dock only ever adds
			match self.media.lock().unwrap().unlink(parent.0, name) {
				Ok(()) => reply.ok(),
				Err(errno) => reply.error(Errno::from_i32(errno)),
			}
			return;
		}
		if canon::in_room(parent.0) {
			match self.tree.lock().unwrap().unlink(parent.0, name) {
				Ok(()) => reply.ok(),
				Err(errno) => reply.error(Errno::from_i32(errno)),
			}
			return;
		}
		if parent.0 == ROOT_INO {
			// A door isn't a real tree entry to unlink. `unshadow_root_name`
			// is `lookup`'s reverse-resolution only, this wave — a rare
			// folder shadowed off a door's bare name (docs/dacru.md §Rooms)
			// reads and opens fine under its shadowed name, but isn't
			// unlinkable by it yet: `name` here must be its real one.
			if is_door_name(name) {
				reply.error(Errno::EPERM);
				return;
			}
			match self.tree.lock().unwrap().unlink(canon::TREE_ROOT_INO, name) {
				Ok(()) => reply.ok(),
				Err(errno) => reply.error(Errno::from_i32(errno)),
			}
			return;
		}
		let actions = {
			let mut world = self.world.lock().unwrap();
			world.unlink(to_world(parent.0), name)
		};
		match actions {
			Ok(actions) => self.acted(actions, reply),
			Err(errno) => reply.error(Errno::from_i32(errno)),
		}
	}

	fn rmdir(&self, _req: &Request, parent: INodeNo, name: &OsStr, reply: ReplyEmpty) {
		if hosts::in_room(parent.0) || facets::in_room(parent.0) {
			reply.error(Errno::EROFS);
			return;
		}
		let Some(name) = name.to_str() else {
			reply.error(Errno::ENOENT);
			return;
		};
		if media::in_room(parent.0) {
			reply.error(Errno::EPERM); // there are no dirs in a flat room
			return;
		}
		if canon::in_room(parent.0) {
			match self.tree.lock().unwrap().rmdir(parent.0, name) {
				Ok(()) => reply.ok(),
				Err(errno) => reply.error(Errno::from_i32(errno)),
			}
			return;
		}
		if parent.0 == ROOT_INO {
			if is_door_name(name) {
				reply.error(Errno::EPERM);
				return;
			}
			match self.tree.lock().unwrap().rmdir(canon::TREE_ROOT_INO, name) {
				Ok(()) => reply.ok(),
				Err(errno) => reply.error(Errno::from_i32(errno)),
			}
			return;
		}
		let mut world = self.world.lock().unwrap();
		match world.rmdir(to_world(parent.0), name) {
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
		// Nothing moves into, out of, or inside the attic — or the derived
		// rooms, which aren't even directories, just views wearing them
		if hosts::in_room(parent.0)
			|| hosts::in_room(newparent.0)
			|| facets::in_room(parent.0)
			|| facets::in_room(newparent.0)
		{
			reply.error(Errno::EROFS);
			return;
		}
		// A record's name is the counter's, and renaming it here would be a
		// mutation the counter doesn't sell. Rename it in the gallery. A
		// view dir is the same refusal for a different reason: a view
		// renders a query, it doesn't take a drop-in by `mv` — that's the
		// fence's own verb (`docs/kurji.md`), not wired to this room yet.
		if media::in_room(parent.0) || media::in_room(newparent.0) {
			let media = self.media.lock().unwrap();
			if media.is_view_dir(parent.0) || media.is_view_dir(newparent.0) {
				log::info!(
					"dock: a view renders a query — it doesn't take a drop-in by `mv` yet. \
					 Move the file in your own tree; the view picks it up if it matches."
				);
			}
			drop(media);
			reply.error(Errno::EPERM);
			return;
		}
		if flags.contains(RenameFlags::RENAME_EXCHANGE) {
			reply.error(Errno::EINVAL);
			return;
		}
		let (Some(name), Some(newname)) = (name.to_str(), newname.to_str()) else {
			reply.error(Errno::ENOENT);
			return;
		};
		// Inside the tree room a rename is a metadata op — instant, no
		// bytes. Across a room boundary it isn't expressible: EXDEV, and
		// `mv` falls back to copy+delete, which is a birth (correct). The
		// mount root counts as the tree room's own now that `tree/`
		// retired into it — `mv ~/tale/a ~/tale/b` is exactly `mv
		// ~/tale/tree/a ~/tale/tree/b` used to be.
		let parent_in_tree = canon::in_room(parent.0) || parent.0 == ROOT_INO;
		let newparent_in_tree = canon::in_room(newparent.0) || newparent.0 == ROOT_INO;
		match (parent_in_tree, newparent_in_tree) {
			(true, true) => {
				// A door is never a source (nothing to move) or a
				// destination (the name's taken) for a plain rename
				if parent.0 == ROOT_INO && is_door_name(name) {
					reply.error(Errno::EPERM);
					return;
				}
				if newparent.0 == ROOT_INO && is_door_name(newname) {
					reply.error(Errno::EEXIST);
					return;
				}
				let tree_parent = if parent.0 == ROOT_INO {
					canon::TREE_ROOT_INO
				} else {
					parent.0
				};
				let tree_newparent = if newparent.0 == ROOT_INO {
					canon::TREE_ROOT_INO
				} else {
					newparent.0
				};
				let moved =
					self
						.tree
						.lock()
						.unwrap()
						.rename(tree_parent, name, tree_newparent, newname);
				match moved {
					Ok(()) => reply.ok(),
					Err(errno) => reply.error(Errno::from_i32(errno)),
				}
				return;
			},
			(false, false) => {},
			_ => {
				reply.error(Errno::EXDEV);
				return;
			},
		}
		let (parent, newparent) = (to_world(parent.0), to_world(newparent.0));
		let actions = {
			let mut world = self.world.lock().unwrap();
			if flags.contains(RenameFlags::RENAME_NOREPLACE)
				&& world.lookup(newparent, newname).is_some()
			{
				Err(libc::EEXIST)
			} else {
				world.rename(parent, name, newparent, newname)
			}
		};
		match actions {
			Ok(actions) => self.acted(actions, reply),
			Err(errno) => reply.error(Errno::from_i32(errno)),
		}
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
		if hosts::in_room(parent.0) || facets::in_room(parent.0) {
			reply.error(Errno::EROFS);
			return;
		}
		let Some(name) = name.to_str() else {
			reply.error(Errno::EINVAL);
			return;
		};
		// Dropping a file into media/ is a birth too: buffered now, spooled
		// + journaled on the last close, and posted to the gallery's own
		// upload door from there
		if media::in_room(parent.0) {
			match self.media.lock().unwrap().create(parent.0, name) {
				Ok(meta) => reply.created(
					&TTL,
					&self.media_attr(meta),
					Generation(0),
					FileHandle(0),
					FopenFlags::empty(),
				),
				Err(errno) => reply.error(Errno::from_i32(errno)),
			}
			return;
		}
		// Dropping a file into the tree room is a birth: buffered now,
		// spooled + journaled + linked on the last close — the root
		// included, now that `tree/` retired into it
		if canon::in_room(parent.0) || parent.0 == ROOT_INO {
			if parent.0 == ROOT_INO && is_door_name(name) {
				reply.error(Errno::EEXIST);
				return;
			}
			let tree_parent = if parent.0 == ROOT_INO {
				canon::TREE_ROOT_INO
			} else {
				parent.0
			};
			match self.tree.lock().unwrap().create(tree_parent, name) {
				Ok(meta) => reply.created(
					&TTL,
					&self.tree_attr(meta),
					Generation(0),
					FileHandle(0),
					FopenFlags::empty(),
				),
				Err(errno) => reply.error(Errno::from_i32(errno)),
			}
			return;
		}
		let mut world = self.world.lock().unwrap();
		let trunc = flags & libc::O_TRUNC != 0;
		match world.create(to_world(parent.0), name, trunc) {
			Ok(ino) => {
				world.open_file(ino);
				match self.attr(&world, ino) {
					Some(attr) => reply.created(
						&TTL,
						&attr,
						Generation(0),
						FileHandle(0),
						FopenFlags::empty(),
					),
					None => reply.error(Errno::EIO),
				}
			},
			Err(errno) => reply.error(Errno::from_i32(errno)),
		}
	}

	fn open(&self, _req: &Request, ino: INodeNo, flags: OpenFlags, reply: ReplyOpen) {
		if hosts::in_room(ino.0) {
			let f = flags.0;
			let write = (f & libc::O_ACCMODE) != libc::O_RDONLY
				|| f & (libc::O_TRUNC | libc::O_APPEND) != 0;
			// The gesture that moves bytes: fault the payload in (or hit
			// the cache), then hand out a plain handle
			match self.hosts.lock().unwrap().open(ino.0, write) {
				Ok(()) => reply.opened(FileHandle(0), FopenFlags::empty()),
				Err(errno) => reply.error(Errno::from_i32(errno)),
			}
			return;
		}
		if canon::in_room(ino.0) {
			let f = flags.0;
			let write = (f & libc::O_ACCMODE) != libc::O_RDONLY
				|| f & (libc::O_TRUNC | libc::O_APPEND) != 0;
			let trunc = f & libc::O_TRUNC != 0;
			match self.tree.lock().unwrap().open(ino.0, write, trunc) {
				Ok(()) => reply.opened(FileHandle(0), FopenFlags::empty()),
				Err(errno) => reply.error(Errno::from_i32(errno)),
			}
			return;
		}
		if facets::in_room(ino.0) {
			let f = flags.0;
			let write = (f & libc::O_ACCMODE) != libc::O_RDONLY
				|| f & (libc::O_TRUNC | libc::O_APPEND) != 0;
			match self.facets.lock().unwrap().open(ino.0, write) {
				Ok(()) => reply.opened(FileHandle(0), FopenFlags::empty()),
				Err(errno) => reply.error(Errno::from_i32(errno)),
			}
			return;
		}
		if media::in_room(ino.0) {
			let f = flags.0;
			let write = (f & libc::O_ACCMODE) != libc::O_RDONLY
				|| f & (libc::O_TRUNC | libc::O_APPEND) != 0;
			let trunc = f & libc::O_TRUNC != 0;
			match self.media.lock().unwrap().open(ino.0, write, trunc) {
				Ok(()) => reply.opened(FileHandle(0), FopenFlags::empty()),
				Err(errno) => reply.error(Errno::from_i32(errno)),
			}
			return;
		}
		let mut world = self.world.lock().unwrap();
		if !world.is_file(ino.0) {
			reply.error(Errno::ENOENT);
			return;
		}
		if flags.0 & libc::O_TRUNC != 0 {
			if let Err(errno) = world.truncate(ino.0, 0) {
				reply.error(Errno::from_i32(errno));
				return;
			}
		}
		world.open_file(ino.0);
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
		if hosts::in_room(ino.0) {
			match self.hosts.lock().unwrap().read(ino.0, offset, size) {
				Ok(bytes) => reply.data(&bytes),
				Err(errno) => reply.error(Errno::from_i32(errno)),
			}
			return;
		}
		if canon::in_room(ino.0) {
			match self.tree.lock().unwrap().read(ino.0, offset, size) {
				Ok(bytes) => reply.data(&bytes),
				Err(errno) => reply.error(Errno::from_i32(errno)),
			}
			return;
		}
		if facets::in_room(ino.0) {
			match self.facets.lock().unwrap().read(ino.0, offset, size) {
				Ok(bytes) => reply.data(&bytes),
				Err(errno) => reply.error(Errno::from_i32(errno)),
			}
			return;
		}
		if media::in_room(ino.0) {
			match self.media.lock().unwrap().read(ino.0, offset, size) {
				Ok(bytes) => reply.data(&bytes),
				Err(errno) => reply.error(Errno::from_i32(errno)),
			}
			return;
		}
		let world = self.world.lock().unwrap();
		let Some(bytes) = world.read_bytes(ino.0) else {
			reply.error(Errno::ENOENT);
			return;
		};
		let start = (offset as usize).min(bytes.len());
		let end = start.saturating_add(size as usize).min(bytes.len());
		reply.data(&bytes[start..end]);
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
		if hosts::in_room(ino.0) || facets::in_room(ino.0) {
			reply.error(Errno::EROFS);
			return;
		}
		if media::in_room(ino.0) {
			match self.media.lock().unwrap().write(ino.0, offset, data) {
				Ok(n) => reply.written(n),
				Err(errno) => reply.error(Errno::from_i32(errno)),
			}
			return;
		}
		if canon::in_room(ino.0) {
			match self.tree.lock().unwrap().write(ino.0, offset, data) {
				Ok(n) => reply.written(n),
				Err(errno) => reply.error(Errno::from_i32(errno)),
			}
			return;
		}
		let mut world = self.world.lock().unwrap();
		match world.write(ino.0, offset, data) {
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
		if hosts::in_room(ino.0) || facets::in_room(ino.0) {
			// Nothing of the attic's (or a derived view's) is dirty, ever
			reply.ok();
			return;
		}
		if canon::in_room(ino.0) || media::in_room(ino.0) {
			// The buffer is already on its way to the spool at release; an
			// fsync mid-write has nothing durable to add yet
			reply.ok();
			return;
		}
		let actions = self.world.lock().unwrap().commit(ino.0);
		self.acted(actions, reply);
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
		if hosts::in_room(ino.0) {
			self.hosts.lock().unwrap().release(ino.0);
			reply.ok();
			return;
		}
		if facets::in_room(ino.0) {
			self.facets.lock().unwrap().release(ino.0);
			reply.ok();
			return;
		}
		if media::in_room(ino.0) {
			// The last close is the commit: spool, journal, drain
			match self.media.lock().unwrap().release(ino.0) {
				Ok(()) => reply.ok(),
				Err(errno) => reply.error(Errno::from_i32(errno)),
			}
			return;
		}
		if canon::in_room(ino.0) {
			// The last close is the commit: spool, journal, drain
			match self.tree.lock().unwrap().release(ino.0) {
				Ok(()) => reply.ok(),
				Err(errno) => reply.error(Errno::from_i32(errno)),
			}
			return;
		}
		let actions = self.world.lock().unwrap().release(ino.0);
		self.acted(actions, reply);
	}

	fn readdir(
		&self,
		_req: &Request,
		ino: INodeNo,
		_fh: FileHandle,
		offset: u64,
		mut reply: ReplyDirectory,
	) {
		if hosts::in_room(ino.0)
			|| canon::in_room(ino.0)
			|| facets::in_room(ino.0)
			|| media::in_room(ino.0)
		{
			let listed = if hosts::in_room(ino.0) {
				self.hosts.lock().unwrap().readdir(ino.0)
			} else if canon::in_room(ino.0) {
				self.tree.lock().unwrap().readdir(ino.0)
			} else if media::in_room(ino.0) {
				self.media.lock().unwrap().readdir(ino.0)
			} else {
				self.facets.lock().unwrap().readdir(ino.0)
			};
			let mut rows = match listed {
				Ok(rows) => rows,
				Err(errno) => {
					reply.error(Errno::from_i32(errno));
					return;
				},
			};
			// `kurji/`'s own top level also carries the facet rooms
			// (`by-date/`, `by-kind/`, …) — the old facets, now living
			// where views live (docs/kurji.md) — and, past those, the
			// asker's own views: their own dirname always, plus — with
			// exactly one view — its content blended straight in (the
			// single-view collapse). A record's own name always wins a
			// same-named facet room or view.
			if ino.0 == media::MEDIA_ROOT_INO {
				let mut have: HashSet<String> = rows.iter().map(|e| e.name.clone()).collect();
				for room in self.facets.lock().unwrap().rooms() {
					if !have.contains(&room.name) {
						have.insert(room.name.clone());
						rows.push(room);
					}
				}
				match self.media.lock().unwrap().root_view_rows() {
					Ok(extra) => {
						for row in extra {
							if !have.contains(&row.name) {
								have.insert(row.name.clone());
								rows.push(row);
							}
						}
					},
					Err(errno) => log::debug!(
						"dock: the views tier didn't answer this readdir ({errno}); the rest \
						 of the mount still does."
					),
				}
			}
			let head = [
				(ino.0, FileType::Directory, ".".to_string()),
				(ROOT_INO, FileType::Directory, "..".to_string()),
			];
			let all = head.into_iter().chain(rows.into_iter().map(|e| {
				(
					e.ino,
					if e.is_dir {
						FileType::Directory
					} else {
						FileType::RegularFile
					},
					e.name,
				)
			}));
			for (i, (ino, kind, name)) in all.enumerate().skip(offset as usize) {
				if reply.add(INodeNo(ino), (i + 1) as u64, kind, &name) {
					break;
				}
			}
			reply.ok();
			return;
		}
		let world = self.world.lock().unwrap();
		// The mount root lists the four doors, then the user's own tree —
		// the notes list behind `chunks/`, whose inside is the world's root
		let at_root = ino.0 == ROOT_INO;
		let entries: &[Entry] = if at_root {
			&[]
		} else if let Some(entries) = world.entries(to_world(ino.0)) {
			entries
		} else {
			// A grace dir readdir tells only the truth: itself and up
			if world.is_dir(to_world(ino.0)) {
				if offset < 1 && reply.add(ino, 1, FileType::Directory, ".") {
					reply.ok();
					return;
				}
				if offset < 2 {
					let _ = reply.add(INodeNo(CHUNKS_INO), 2, FileType::Directory, "..");
				}
				reply.ok();
			} else {
				reply.error(Errno::ENOENT);
			}
			return;
		};
		// `.`/`..` first, then the listing; offsets are 1-based positions.
		// `..` points at the chunk door: a multi-parent note has no single
		// parent, and the kernel resolves `..` itself on real path walks
		// anyway. The door's own `..` is the mount root.
		let up = if at_root || ino.0 == CHUNKS_INO {
			ROOT_INO
		} else {
			CHUNKS_INO
		};
		let head = [
			(ino.0, FileType::Directory, ".".to_string()),
			(up, FileType::Directory, "..".to_string()),
		];
		// The mount root carries the four doors: `.by-id/`, `hosts/`,
		// `chunks/`, `kurji/` — the same names `lookup` answers by
		let by_id_row =
			at_root.then(|| (BY_ID_INO, FileType::Directory, BY_ID_NAME.to_string()));
		let hosts_row = at_root.then(|| {
			(
				hosts::HOSTS_ROOT_INO,
				FileType::Directory,
				hosts::HOSTS_NAME.to_string(),
			)
		});
		let chunks_row =
			at_root.then(|| (CHUNKS_INO, FileType::Directory, CHUNKS_NAME.to_string()));
		let media_row = at_root.then(|| {
			(
				media::MEDIA_ROOT_INO,
				FileType::Directory,
				media::MEDIA_NAME.to_string(),
			)
		});
		// …and, past the four doors, the user's own tree — the `tree/`
		// door retired into the root itself (docs/kurji.md): whatever a
		// person organized rides here under its own names, unless one
		// collides with a door's, which the door wins honestly
		// ([`shadow_root_name`]).
		let tree_rows: Vec<(u64, FileType, String)> = if at_root {
			// Bound, not matched on directly: a `match` on a lock guard's own
			// expression would hold it through every arm, and the `Ok` arm
			// below re-locks `self.tree` per shadowed name — a deadlock this
			// avoids by dropping the guard before the map runs.
			let listed = self.tree.lock().unwrap().readdir(canon::TREE_ROOT_INO);
			match listed {
				Ok(rows) => rows
					.into_iter()
					.map(|e| {
						let name = if is_door_name(&e.name) {
							let id = self.tree.lock().unwrap().id_of(e.ino);
							shadow_root_name(&e.name, id.as_deref())
						} else {
							e.name
						};
						let kind = if e.is_dir {
							FileType::Directory
						} else {
							FileType::RegularFile
						};
						(e.ino, kind, name)
					})
					.collect(),
				// Never a frozen root: a tree still on its way (or offline)
				// shows just the four doors, refreshed behind the answer
				Err(_) => Vec::new(),
			}
		} else {
			Vec::new()
		};
		let rows = head
			.into_iter()
			.chain(by_id_row)
			.chain(hosts_row)
			.chain(chunks_row)
			.chain(media_row)
			.chain(tree_rows)
			.chain(entries.iter().map(|e| {
				(
					e.ino,
					if e.is_dir {
						FileType::Directory
					} else {
						FileType::RegularFile
					},
					e.name.clone(),
				)
			}));
		for (i, (ino, kind, name)) in rows.enumerate().skip(offset as usize) {
			if reply.add(INodeNo(ino), (i + 1) as u64, kind, &name) {
				break;
			}
		}
		reply.ok();
	}

	fn getxattr(
		&self,
		_req: &Request,
		ino: INodeNo,
		name: &OsStr,
		size: u32,
		reply: ReplyXattr,
	) {
		if hosts::in_room(ino.0) {
			let room = self.hosts.lock().unwrap();
			match name.to_str() {
				Some(XATTR_ID) => match room.id_of(ino.0) {
					Some(id) => xattr_reply(reply, size, id.as_bytes()),
					None => reply.error(Errno::NO_XATTR),
				},
				Some(XATTR_PLACEHOLDER) if room.is_placeholder(ino.0) => {
					xattr_reply(reply, size, b"1")
				},
				_ => reply.error(Errno::NO_XATTR),
			}
			return;
		}
		if canon::in_room(ino.0) {
			let room = self.tree.lock().unwrap();
			match name.to_str() {
				Some(XATTR_ID) => match room.id_of(ino.0) {
					Some(id) => xattr_reply(reply, size, id.as_bytes()),
					None => reply.error(Errno::NO_XATTR),
				},
				Some(XATTR_PLACEHOLDER) if room.is_placeholder(ino.0) => {
					xattr_reply(reply, size, b"1")
				},
				_ => reply.error(Errno::NO_XATTR),
			}
			return;
		}
		if facets::in_room(ino.0) {
			let room = self.facets.lock().unwrap();
			match name.to_str() {
				// A leaf's badge is its media id — the same id the web attic uses
				Some(XATTR_ID) => match room.id_of(ino.0) {
					Some(id) => xattr_reply(reply, size, id.as_bytes()),
					None => reply.error(Errno::NO_XATTR),
				},
				Some(XATTR_PLACEHOLDER) if room.is_placeholder(ino.0) => {
					xattr_reply(reply, size, b"1")
				},
				_ => reply.error(Errno::NO_XATTR),
			}
			return;
		}
		if media::in_room(ino.0) {
			let room = self.media.lock().unwrap();
			match name.to_str() {
				// The badge is the record's own id — the one the gallery
				// shows, and the one `dacru pin` takes
				Some(XATTR_ID) => match room.id_of(ino.0) {
					Some(id) => xattr_reply(reply, size, id.as_bytes()),
					None => reply.error(Errno::NO_XATTR),
				},
				// A birth the node hasn't taken yet is pending, not a
				// placeholder: its bytes are here, its id isn't
				Some(XATTR_PENDING) if room.is_pending(ino.0) => xattr_reply(reply, size, b"1"),
				Some(XATTR_PLACEHOLDER) if room.is_placeholder(ino.0) => {
					xattr_reply(reply, size, b"1")
				},
				_ => reply.error(Errno::NO_XATTR),
			}
			return;
		}
		let world = self.world.lock().unwrap();
		if ino.0 == ROOT_INO {
			return match (name.to_str(), world.signed_out) {
				(Some(XATTR_SIGNED_OUT), Some(since)) => {
					xattr_reply(reply, size, since.to_string().as_bytes())
				},
				_ => reply.error(Errno::NO_XATTR),
			};
		}
		let Some(id) = Self::id_of(&world, ino.0) else {
			reply.error(Errno::NO_XATTR);
			return;
		};
		match name.to_str() {
			Some(XATTR_ID) => xattr_reply(reply, size, id.as_bytes()),
			Some(XATTR_PENDING) if world.pending.contains(&id) => {
				xattr_reply(reply, size, b"1")
			},
			_ => reply.error(Errno::NO_XATTR),
		}
	}

	fn listxattr(&self, _req: &Request, ino: INodeNo, size: u32, reply: ReplyXattr) {
		if hosts::in_room(ino.0) {
			let room = self.hosts.lock().unwrap();
			let Some(_) = room.id_of(ino.0) else {
				xattr_reply(reply, size, b"");
				return;
			};
			let mut names = format!("{XATTR_ID}\0");
			if room.is_placeholder(ino.0) {
				names.push_str(XATTR_PLACEHOLDER);
				names.push('\0');
			}
			xattr_reply(reply, size, names.as_bytes());
			return;
		}
		if canon::in_room(ino.0) {
			let room = self.tree.lock().unwrap();
			let Some(_) = room.id_of(ino.0) else {
				xattr_reply(reply, size, b"");
				return;
			};
			let mut names = format!("{XATTR_ID}\0");
			if room.is_placeholder(ino.0) {
				names.push_str(XATTR_PLACEHOLDER);
				names.push('\0');
			}
			xattr_reply(reply, size, names.as_bytes());
			return;
		}
		if facets::in_room(ino.0) {
			let room = self.facets.lock().unwrap();
			let mut names = String::new();
			if room.id_of(ino.0).is_some() {
				names.push_str(XATTR_ID);
				names.push('\0');
			}
			if room.is_placeholder(ino.0) {
				names.push_str(XATTR_PLACEHOLDER);
				names.push('\0');
			}
			xattr_reply(reply, size, names.as_bytes());
			return;
		}
		if media::in_room(ino.0) {
			let room = self.media.lock().unwrap();
			let mut names = String::new();
			if room.id_of(ino.0).is_some() {
				names.push_str(XATTR_ID);
				names.push('\0');
			} else if room.is_pending(ino.0) {
				names.push_str(XATTR_PENDING);
				names.push('\0');
			}
			if room.is_placeholder(ino.0) {
				names.push_str(XATTR_PLACEHOLDER);
				names.push('\0');
			}
			xattr_reply(reply, size, names.as_bytes());
			return;
		}
		let world = self.world.lock().unwrap();
		if ino.0 == ROOT_INO {
			let names = if world.signed_out.is_some() {
				format!("{XATTR_SIGNED_OUT}\0")
			} else {
				String::new()
			};
			xattr_reply(reply, size, names.as_bytes());
			return;
		}
		let Some(id) = Self::id_of(&world, ino.0) else {
			xattr_reply(reply, size, b"");
			return;
		};
		let mut names = format!("{XATTR_ID}\0");
		if world.pending.contains(&id) {
			names.push_str(XATTR_PENDING);
			names.push('\0');
		}
		xattr_reply(reply, size, names.as_bytes());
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

	/// **One thread, one guard.** A lock taken in a `match` scrutinee is a
	/// temporary, and a temporary in a scrutinee lives until the whole
	/// `match` ends — so an arm that locks the *same* room again is a
	/// thread waiting on itself. `std::sync::Mutex` is not reentrant, and
	/// fuser dispatches every syscall on one thread, so the wait is not one
	/// process hanging: it is the mount dead for everything, until it is
	/// remounted. `PATIENCE` cannot save it either, because the hang is a
	/// lock and not the wire.
	///
	/// This shipped. `readdir(kurji/)` names the facet rooms, the kernel
	/// then looks each one up, every one misses the flat room, and the miss
	/// arm re-locked `media` — so `ls -l kurji/` wedged the mount.
	///
	/// Scanned from the source rather than exercised: driving `lookup`
	/// needs a real kernel mount, since `ReplyEntry` has no constructor
	/// outside fuser — the same reason the four-doors test above checks the
	/// set instead of the syscall. A different room in an arm is fine and
	/// deliberate (the facet-room rung), so only self-re-entry is refused.
	#[test]
	fn no_match_on_a_room_lock_takes_that_room_again() {
		// Comments go first, or the paragraph above `lookup` — which spells
		// the bug out on purpose — reads as the bug. Line structure is kept
		// so the offsets below still name real lines.
		let src: String = include_str!("fs.rs")
			.lines()
			.map(|l| l.split("//").next().unwrap_or(""))
			.collect::<Vec<_>>()
			.join("\n");
		let src = src.as_str();
		let bytes = src.as_bytes();
		let mut offenders = Vec::new();

		for (at, _) in src.match_indices("match self.") {
			let rest = &src[at + "match self.".len()..];
			let Some(dot) = rest.find('.') else { continue };
			let room = &rest[..dot];
			if !rest[dot..].starts_with(".lock()") {
				continue;
			}
			// The match body: from its opening brace to the one that closes
			// it. Format strings in here (`{}`, `{:?}`) are balanced, so
			// plain brace counting is enough.
			let Some(open) = src[at..].find(" {").map(|o| at + o + 1) else {
				continue;
			};
			let mut depth = 0usize;
			let mut end = open;
			for (i, b) in bytes.iter().enumerate().skip(open) {
				match b {
					b'{' => depth += 1,
					b'}' => {
						depth -= 1;
						if depth == 0 {
							end = i;
							break;
						}
					},
					_ => {},
				}
			}
			let body = &src[open..end];
			if body.contains(&format!("self.{room}.lock()")) {
				let line = src[..at].lines().count();
				offenders.push(format!(
					"fs.rs:{line}: match on self.{room}.lock() re-locks it"
				));
			}
		}

		assert!(
			offenders.is_empty(),
			"a `match` arm re-locks the room its own scrutinee still holds, \
			 which deadlocks the whole mount. Bind the result first \
			 (`let found = self.{{room}}.lock().unwrap().…;` then `match found`):\n{}",
			offenders.join("\n")
		);
	}
}
