//! The fuser glue: syscalls in, [`World`] answers out.
//!
//! Deliberately thin — every decision (names, clashes, hard links,
//! grace, scratch, quota) already happened in [`World`], which is what
//! keeps the macOS/Windows doors (File Provider, Cloud Filter) possible
//! later. Writes leave as [`Action`]s on a channel; the sync side is the
//! only thing that touches the wire.

use std::{
	ffi::OsStr,
	sync::{Arc, Mutex},
	time::{Duration, SystemTime, UNIX_EPOCH},
};

use fuser::{
	FileAttr, FileType, Filesystem, ReplyAttr, ReplyCreate, ReplyData, ReplyDirectory,
	ReplyEmpty, ReplyEntry, ReplyOpen, ReplyWrite, ReplyXattr, Request, TimeOrNow,
};
use tokio::sync::mpsc::UnboundedSender;

use crate::world::{Action, World, BY_ID_INO, ROOT_INO};

/// Kernel cache TTL: short, because a resource ping can rename anything
const TTL: Duration = Duration::from_secs(1);

/// The xattr badges: the same three names for every room
const XATTR_ID: &str = "user.talebox.id";
const XATTR_PENDING: &str = "user.talebox.pending";

pub struct DacruFs {
	world: Arc<Mutex<World>>,
	actions: UnboundedSender<Action>,
	uid: u32,
	gid: u32,
}

impl DacruFs {
	pub fn new(world: Arc<Mutex<World>>, actions: UnboundedSender<Action>) -> Self {
		Self {
			world,
			actions,
			// SAFETY: no arguments, no failure modes — the process's own ids
			uid: unsafe { libc::getuid() },
			gid: unsafe { libc::getgid() },
		}
	}

	fn act(&self, actions: Vec<Action>) {
		for a in actions {
			self.actions.send(a).ok();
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
			ino,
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

	fn dir_attr(&self, ino: u64, created: u64, modified: u64) -> FileAttr {
		FileAttr {
			ino,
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
		reply.error(libc::ERANGE);
	}
}

impl Filesystem for DacruFs {
	fn lookup(&mut self, _req: &Request, parent: u64, name: &OsStr, reply: ReplyEntry) {
		let world = self.world.lock().unwrap();
		let Some(name) = name.to_str() else {
			reply.error(libc::ENOENT);
			return;
		};
		match world.lookup(parent, name) {
			Some(entry) => match self.attr(&world, entry.ino) {
				Some(attr) => reply.entry(&TTL, &attr, 0),
				None => reply.error(libc::ENOENT),
			},
			None => reply.error(libc::ENOENT),
		}
	}

	fn getattr(&mut self, _req: &Request, ino: u64, _fh: Option<u64>, reply: ReplyAttr) {
		let world = self.world.lock().unwrap();
		match self.attr(&world, ino) {
			Some(attr) => reply.attr(&TTL, &attr),
			None => reply.error(libc::ENOENT),
		}
	}

	fn setattr(
		&mut self,
		_req: &Request,
		ino: u64,
		_mode: Option<u32>,
		_uid: Option<u32>,
		_gid: Option<u32>,
		size: Option<u64>,
		_atime: Option<TimeOrNow>,
		_mtime: Option<TimeOrNow>,
		_ctime: Option<SystemTime>,
		_fh: Option<u64>,
		_crtime: Option<SystemTime>,
		_chgtime: Option<SystemTime>,
		_bkuptime: Option<SystemTime>,
		_flags: Option<u32>,
		reply: ReplyAttr,
	) {
		let mut world = self.world.lock().unwrap();
		if let Some(size) = size {
			if let Err(errno) = world.truncate(ino, size) {
				reply.error(errno);
				return;
			}
		}
		// Everything else (chmod, chown, utimens) is accepted and ignored:
		// the mode is the mount's, and time is the note's `modified`
		match self.attr(&world, ino) {
			Some(attr) => reply.attr(&TTL, &attr),
			None => reply.error(libc::ENOENT),
		}
	}

	fn mknod(
		&mut self,
		_req: &Request,
		parent: u64,
		name: &OsStr,
		mode: u32,
		_umask: u32,
		_rdev: u32,
		reply: ReplyEntry,
	) {
		if mode & libc::S_IFMT != libc::S_IFREG {
			reply.error(libc::EPERM);
			return;
		}
		let Some(name) = name.to_str() else {
			reply.error(libc::EINVAL);
			return;
		};
		let mut world = self.world.lock().unwrap();
		match world.create(parent, name, false) {
			Ok(ino) => match self.attr(&world, ino) {
				Some(attr) => reply.entry(&TTL, &attr, 0),
				None => reply.error(libc::EIO),
			},
			Err(errno) => reply.error(errno),
		}
	}

	fn mkdir(
		&mut self,
		_req: &Request,
		_parent: u64,
		_name: &OsStr,
		_mode: u32,
		_umask: u32,
		reply: ReplyEntry,
	) {
		// Children are made by making files; the dir is derived
		reply.error(libc::EPERM);
	}

	fn unlink(&mut self, _req: &Request, parent: u64, name: &OsStr, reply: ReplyEmpty) {
		let Some(name) = name.to_str() else {
			reply.error(libc::ENOENT);
			return;
		};
		let actions = {
			let mut world = self.world.lock().unwrap();
			world.unlink(parent, name)
		};
		match actions {
			Ok(actions) => {
				self.act(actions);
				reply.ok();
			},
			Err(errno) => reply.error(errno),
		}
	}

	fn rmdir(&mut self, _req: &Request, parent: u64, name: &OsStr, reply: ReplyEmpty) {
		let Some(name) = name.to_str() else {
			reply.error(libc::ENOENT);
			return;
		};
		let mut world = self.world.lock().unwrap();
		match world.rmdir(parent, name) {
			Ok(()) => reply.ok(),
			Err(errno) => reply.error(errno),
		}
	}

	fn rename(
		&mut self,
		_req: &Request,
		parent: u64,
		name: &OsStr,
		newparent: u64,
		newname: &OsStr,
		flags: u32,
		reply: ReplyEmpty,
	) {
		if flags & libc::RENAME_EXCHANGE != 0 {
			reply.error(libc::EINVAL);
			return;
		}
		let (Some(name), Some(newname)) = (name.to_str(), newname.to_str()) else {
			reply.error(libc::ENOENT);
			return;
		};
		let actions = {
			let mut world = self.world.lock().unwrap();
			if flags & libc::RENAME_NOREPLACE != 0 && world.lookup(newparent, newname).is_some()
			{
				Err(libc::EEXIST)
			} else {
				world.rename(parent, name, newparent, newname)
			}
		};
		match actions {
			Ok(actions) => {
				self.act(actions);
				reply.ok();
			},
			Err(errno) => reply.error(errno),
		}
	}

	fn create(
		&mut self,
		_req: &Request,
		parent: u64,
		name: &OsStr,
		_mode: u32,
		_umask: u32,
		flags: i32,
		reply: ReplyCreate,
	) {
		let Some(name) = name.to_str() else {
			reply.error(libc::EINVAL);
			return;
		};
		let mut world = self.world.lock().unwrap();
		let trunc = flags & libc::O_TRUNC != 0;
		match world.create(parent, name, trunc) {
			Ok(ino) => {
				world.open_file(ino);
				match self.attr(&world, ino) {
					Some(attr) => reply.created(&TTL, &attr, 0, 0, 0),
					None => reply.error(libc::EIO),
				}
			},
			Err(errno) => reply.error(errno),
		}
	}

	fn open(&mut self, _req: &Request, ino: u64, flags: i32, reply: ReplyOpen) {
		let mut world = self.world.lock().unwrap();
		if !world.is_file(ino) {
			reply.error(libc::ENOENT);
			return;
		}
		if flags & libc::O_TRUNC != 0 {
			if let Err(errno) = world.truncate(ino, 0) {
				reply.error(errno);
				return;
			}
		}
		world.open_file(ino);
		reply.opened(0, 0);
	}

	fn read(
		&mut self,
		_req: &Request,
		ino: u64,
		_fh: u64,
		offset: i64,
		size: u32,
		_flags: i32,
		_lock_owner: Option<u64>,
		reply: ReplyData,
	) {
		let world = self.world.lock().unwrap();
		let Some(bytes) = world.read_bytes(ino) else {
			reply.error(libc::ENOENT);
			return;
		};
		let start = (offset.max(0) as usize).min(bytes.len());
		let end = start.saturating_add(size as usize).min(bytes.len());
		reply.data(&bytes[start..end]);
	}

	fn write(
		&mut self,
		_req: &Request,
		ino: u64,
		_fh: u64,
		offset: i64,
		data: &[u8],
		_write_flags: u32,
		_flags: i32,
		_lock_owner: Option<u64>,
		reply: ReplyWrite,
	) {
		let mut world = self.world.lock().unwrap();
		match world.write(ino, offset.max(0) as u64, data) {
			Ok(n) => reply.written(n),
			Err(errno) => reply.error(errno),
		}
	}

	fn flush(
		&mut self,
		_req: &Request,
		_ino: u64,
		_fh: u64,
		_lock_owner: u64,
		reply: ReplyEmpty,
	) {
		// Deliberately not a commit: flush fires on *every* close of a
		// dup'd fd — a shell redirect's O_TRUNC would publish the empty
		// in-between state as a real version. The saves are fsync (the
		// durability gesture) and release (the last close).
		reply.ok();
	}

	fn fsync(
		&mut self,
		_req: &Request,
		ino: u64,
		_fh: u64,
		_datasync: bool,
		reply: ReplyEmpty,
	) {
		let actions = self.world.lock().unwrap().commit(ino);
		self.act(actions);
		reply.ok();
	}

	fn release(
		&mut self,
		_req: &Request,
		ino: u64,
		_fh: u64,
		_flags: i32,
		_lock_owner: Option<u64>,
		_flush: bool,
		reply: ReplyEmpty,
	) {
		let actions = self.world.lock().unwrap().release(ino);
		self.act(actions);
		reply.ok();
	}

	fn readdir(
		&mut self,
		_req: &Request,
		ino: u64,
		_fh: u64,
		offset: i64,
		mut reply: ReplyDirectory,
	) {
		let world = self.world.lock().unwrap();
		let Some(entries) = world.entries(ino) else {
			// A grace dir readdir tells only the truth: itself and up
			if world.is_dir(ino) {
				if offset < 1 && reply.add(ino, 1, FileType::Directory, ".") {
					reply.ok();
					return;
				}
				if offset < 2 {
					let _ = reply.add(ROOT_INO, 2, FileType::Directory, "..");
				}
				reply.ok();
			} else {
				reply.error(libc::ENOENT);
			}
			return;
		};
		// `.`/`..` first, then the listing; offsets are 1-based positions.
		// `..` points at the root: a multi-parent note has no single parent,
		// and the kernel resolves `..` itself on real path walks anyway.
		let head = [
			(ino, FileType::Directory, ".".to_string()),
			(ROOT_INO, FileType::Directory, "..".to_string()),
		];
		let rows = head.into_iter().chain(entries.iter().map(|e| {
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
		for (i, (ino, kind, name)) in rows.enumerate().skip(offset.max(0) as usize) {
			if reply.add(ino, (i + 1) as i64, kind, &name) {
				break;
			}
		}
		reply.ok();
	}

	fn getxattr(
		&mut self,
		_req: &Request,
		ino: u64,
		name: &OsStr,
		size: u32,
		reply: ReplyXattr,
	) {
		let world = self.world.lock().unwrap();
		let Some(id) = Self::id_of(&world, ino) else {
			reply.error(libc::ENODATA);
			return;
		};
		match name.to_str() {
			Some(XATTR_ID) => xattr_reply(reply, size, id.as_bytes()),
			Some(XATTR_PENDING) if world.pending.contains(&id) => {
				xattr_reply(reply, size, b"1")
			},
			_ => reply.error(libc::ENODATA),
		}
	}

	fn listxattr(&mut self, _req: &Request, ino: u64, size: u32, reply: ReplyXattr) {
		let world = self.world.lock().unwrap();
		let Some(id) = Self::id_of(&world, ino) else {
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
