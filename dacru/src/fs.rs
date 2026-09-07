//! The fuser glue: syscalls in, [`World`] answers out — and, since M2,
//! the [`HostsRoom`] beside it: every inode with [`hosts::HOSTS_BIT`] set
//! belongs to the attic, which is read-only (`EROFS` on every mutation)
//! and answers its own reads. Since M3 the [`TreeRoom`] sits there too
//! ([`canon::TREE_BIT`]): the canonical root, writable — its mutations
//! journal locally and drain to the node's tree doors. Since M4 the
//! [`FacetRooms`] render beside them ([`facets::FACET_BIT`]): lanli's
//! derived views as read-only directories, appearing at the root only
//! when lanli answers. Since M3's dock the [`MediaRoom`] is there too
//! ([`media::MEDIA_BIT`]): the counter as files — flat, mostly reads,
//! and a dropped file is a birth. The notes themselves sit behind one
//! more door, `chunks/` ([`CHUNKS_INO`]): the mount root is rooms,
//! nothing else.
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
	world::{Action, BY_ID_INO, Entry, ROOT_INO, World},
};

/// The chunk room's door at the mount root. The notes were the whole
/// root once; now they live under `chunks/` beside `hosts/`, `tree/` and
/// the facet rooms, and the root holds rooms only. One inode outside
/// every allocation range (bit 60; the rooms hold 61–63), translated at
/// this seam and nowhere else — the world keeps calling its own root
/// [`ROOT_INO`].
pub const CHUNKS_BIT: u64 = 1 << 60;
pub const CHUNKS_INO: u64 = CHUNKS_BIT | 1;
pub const CHUNKS_NAME: &str = "chunks";

/// The world's inode behind a FUSE one: the door is the world's root.
fn to_world(ino: u64) -> u64 { if ino == CHUNKS_INO { ROOT_INO } else { ino } }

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
		// The mount root is the rooms' doors and nothing else — a note
		// titled "hosts" lives behind `chunks/`, never beside it
		if parent.0 == ROOT_INO && name == hosts::HOSTS_NAME {
			let meta = self.hosts.lock().unwrap().attr(hosts::HOSTS_ROOT_INO);
			match meta {
				Ok(meta) => reply.entry(&TTL, &self.hosts_attr(meta), Generation(0)),
				Err(errno) => reply.error(Errno::from_i32(errno)),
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
		if parent.0 == ROOT_INO && name == canon::TREE_NAME {
			let meta = self.tree.lock().unwrap().attr(canon::TREE_ROOT_INO);
			match meta {
				Ok(meta) => reply.entry(&TTL, &self.tree_attr(meta), Generation(0)),
				Err(errno) => reply.error(Errno::from_i32(errno)),
			}
			return;
		}
		// The facet rooms only own root names while lanli answers — absent,
		// the name is nobody's
		if parent.0 == ROOT_INO
			&& let Some(meta) = self.facets.lock().unwrap().lookup_room(name)
		{
			reply.entry(&TTL, &self.hosts_attr(meta), Generation(0));
			return;
		}
		if parent.0 == ROOT_INO {
			let world = self.world.lock().unwrap();
			let door = (name == CHUNKS_NAME)
				.then(|| self.world_attr(&world, CHUNKS_INO))
				.flatten();
			match door {
				Some(attr) => reply.entry(&TTL, &attr, Generation(0)),
				None => reply.error(Errno::ENOENT),
			}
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
			match self.media.lock().unwrap().lookup(parent.0, name) {
				Ok(meta) => reply.entry(&TTL, &self.media_attr(meta), Generation(0)),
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
			reply.error(Errno::EPERM); // the root is rooms; notes go in chunks/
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
		// The tree room is the one place mkdir means mkdir
		if canon::in_room(_parent.0) {
			let Some(name) = _name.to_str() else {
				reply.error(Errno::EINVAL);
				return;
			};
			match self.tree.lock().unwrap().mkdir(_parent.0, name) {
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
			reply.error(Errno::EPERM);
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
			reply.error(Errno::EPERM);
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
		// mutation the counter doesn't sell. Rename it in the gallery.
		if media::in_room(parent.0) || media::in_room(newparent.0) {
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
		// `mv` falls back to copy+delete, which is a birth (correct).
		match (canon::in_room(parent.0), canon::in_room(newparent.0)) {
			(true, true) => {
				let moved =
					self
						.tree
						.lock()
						.unwrap()
						.rename(parent.0, name, newparent.0, newname);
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
		if parent.0 == ROOT_INO || newparent.0 == ROOT_INO {
			reply.error(Errno::EPERM); // nothing of the root's moves
			return;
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
		// Dropping a file into tree/ is a birth: buffered now, spooled +
		// journaled + linked on the last close
		if canon::in_room(parent.0) {
			match self.tree.lock().unwrap().create(parent.0, name) {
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
		if parent.0 == ROOT_INO {
			reply.error(Errno::EPERM); // the root is rooms; notes go in chunks/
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
			let rows = match listed {
				Ok(rows) => rows,
				Err(errno) => {
					reply.error(Errno::from_i32(errno));
					return;
				},
			};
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
		// The mount root lists the rooms' doors and nothing else; the notes
		// list behind `chunks/`, whose inside is the world's root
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
		// The mount root carries the rooms' doors
		let chunks_row =
			at_root.then(|| (CHUNKS_INO, FileType::Directory, CHUNKS_NAME.to_string()));
		let hosts_row = (ino.0 == ROOT_INO).then(|| {
			(
				hosts::HOSTS_ROOT_INO,
				FileType::Directory,
				hosts::HOSTS_NAME.to_string(),
			)
		});
		let tree_row = (ino.0 == ROOT_INO).then(|| {
			(
				canon::TREE_ROOT_INO,
				FileType::Directory,
				canon::TREE_NAME.to_string(),
			)
		});
		let media_row = (ino.0 == ROOT_INO).then(|| {
			(
				media::MEDIA_ROOT_INO,
				FileType::Directory,
				media::MEDIA_NAME.to_string(),
			)
		});
		// …and the facet rooms, while lanli answers (empty when it doesn't)
		let facet_rows: Vec<_> = if ino.0 == ROOT_INO {
			self
				.facets
				.lock()
				.unwrap()
				.rooms()
				.into_iter()
				.map(|e| (e.ino, FileType::Directory, e.name))
				.collect()
		} else {
			Vec::new()
		};
		let rows = head
			.into_iter()
			.chain(chunks_row)
			.chain(hosts_row)
			.chain(tree_row)
			.chain(media_row)
			.chain(facet_rows)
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
