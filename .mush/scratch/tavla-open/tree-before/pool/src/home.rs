//! **Where a box writes.** One function reads the environment — [`home`] —
//! and every path below it is that home plus a name.
//!
//! There is no per-path environment any more. `<SVC>_DB_PATH`,
//! `POOL_FOLDER`, `K_FAMILY`, `KNOBS_PATH`, `MEDIA_FOLDER` and the rest are
//! gone as readers: a box's filesystem is its home, and a name that decides
//! one file is a name that can disagree with the home about where the box
//! lives. What a lane or an operator may still place by hand keeps its own
//! spelling ([`crate::K_RELEASE`] and friends, `POOL_HOUSEHOLD`,
//! `TALEBOX_DATA` itself).
//!
//! ## Why here, and not `common`
//!
//! `common` sits *above* this crate (`common` → `pool`), and the pool's own
//! command line has to resolve this box's folder and keyring. So the reader
//! lives at the bottom, and `common` re-exports it as `common::home`: the
//! spelling every slepau and the node use.
//!
//! ## The home
//!
//! 1. `TALEBOX_DATA`, when it is set — a lane, a test or an operator saying
//!    where the box lives;
//! 1. else, in a **release** build, `<the folder the binary is in>/node`.
//!    `TALEBOX_BINARY` names the binary when a supervisor puts it elsewhere
//!    (`crate::release`'s `Updater` writes `<binary>.next` beside it, so the
//!    two already agree about which file is the box);
//! 1. else, in a **debug** build, `<workspace>/.tmp/node` — the repo's own
//!    scratch, so a `cargo run` from anywhere means the same box.
//!
//! Beside-the-binary is deliberate and it is tavla's call, made once
//! (`slepau/tavla/src/config.rs::data_dir`): it is true however the process
//! was started, and the cwd trap is silent — a service started from `/`
//! makes a second, empty home and every conversation on the box looks gone.
//! The update lane already requires a writable directory beside the binary
//! for `talebox.next`, so the box has one requirement instead of two.
//!
//! ## The names
//!
//! ```text
//! <home>/<service>.spine.redb        spine()   a service's live truth
//! <home>/<name>/                     local()   what a deletion would hurt
//! <home>/cache/<name>/               cache()   bytes a deletion cannot hurt
//! <home>/pool/                       pool()    the sealed store
//! <home>/<name>                      file()    a flat file: keys, registries
//! ```
//!
//! Every caller above this crate computes its paths out of these five, so
//! "where does the box write" is one function deep rather than one env name
//! per file. Nothing here creates anything: a folder is made by the thing
//! that writes into it, and [`home`] only ever answers.

use std::path::{Path, PathBuf};

/// **The one environment read.** See the module docs for the order.
///
/// Read on every call, never cached: [`crate::cli`] resolves paths per
/// verb, `common::sonnerie` reads its log folder per write, and a test
/// harness points `TALEBOX_DATA` at a scratch folder and expects the very
/// next call to obey it.
pub fn home() -> PathBuf {
	if let Some(dir) = std::env::var_os("TALEBOX_DATA").filter(|v| !v.is_empty()) {
		return PathBuf::from(dir);
	}
	#[cfg(debug_assertions)]
	{
		// `CARGO_MANIFEST_DIR` is *this* crate's at compile time — `pool/`
		// — so the workspace is one level up, whichever crate asked. Spelled
		// with a parent rather than a `..` component: the folder is what
		// gets created, and `create_dir_all` does not reliably make one
		// through a `..`.
		PathBuf::from(env!("CARGO_MANIFEST_DIR"))
			.parent()
			.unwrap_or_else(|| Path::new("."))
			.join(".tmp/node")
	}
	#[cfg(not(debug_assertions))]
	{
		binary_dir().join("node")
	}
}

/// The folder the running binary is in: `TALEBOX_BINARY` when a supervisor
/// names it, else the executable's own path.
///
/// Unreadable — and there is no reason to refuse to start over that —
/// falls back to the bare relative `node`, which is what a box with no
/// home of its own had before this module existed.
#[cfg(not(debug_assertions))]
fn binary_dir() -> PathBuf {
	std::env::var_os("TALEBOX_BINARY")
		.filter(|v| !v.is_empty())
		.map(PathBuf::from)
		.or_else(|| std::env::current_exe().ok())
		.as_deref()
		.and_then(Path::parent)
		.map(Path::to_path_buf)
		.unwrap_or_else(|| PathBuf::from("."))
}

/// `<home>/<service>.spine.redb` — the service's live truth, redb,
/// write-through.
///
/// Flat in the home rather than inside `local(service)`: the spine is the
/// service's *estate*, and the folders under the home are for the bytes
/// that are somebody's to read, edit or lose. A box with its spines and
/// its `kurji/` in one place is a box whose backup story is one line.
pub fn spine(service: &str) -> PathBuf { home().join(format!("{service}.spine.redb")) }

/// `<home>/<name>/` — a folder whose contents are not derivable: kurji's
/// uploaded originals (`kurji/`), tavla's conversations a human edits
/// (`tavla/`), the box's own log (`vreji/`), the directory shelf
/// (`directory/`), the gossip spool (`pocket/`).
pub fn local(name: &str) -> PathBuf { home().join(name) }

/// `<home>/cache/<name>/` — bytes a deletion cannot hurt: kurji's
/// thumbnails and conversions, lanli's vector sidecars and their compaction
/// scratch. One folder for every service's derived bytes, so "what may be
/// deleted on a full disk" is a single answer.
pub fn cache(name: &str) -> PathBuf { home().join("cache").join(name) }

/// `<home>/pool` — the one pool: sealed blobs and heads, and the only
/// directory the pool crate itself writes.
pub fn pool() -> PathBuf { home().join("pool") }

/// `<home>/<name>` — a flat file of the box's own: its keys (`family.k`,
/// `node.k`, `root.k`, `root.pub`, `secret.k`, `public.k`), its registries
/// (`devices.json`, `push.json`, `revoked.json`), what a keeper turned
/// (`knobs.json`), and the lock and staging siblings they each wear.
///
/// Flat on purpose. A `keys/` inside the home was the second place a box's
/// secrets lived, and the registries that defaulted to it were read from
/// the cwd — the five names that made a box boot believing every device it
/// had revoked was still trusted.
pub fn file(name: &str) -> PathBuf { home().join(name) }

#[cfg(test)]
mod tests {
	use super::*;

	/// Every name hangs off the home and nowhere else. `TALEBOX_DATA` is
	/// the process's own here, which is the one thing these cells may
	/// touch — `home` is read on every call precisely so a harness can.
	#[test]
	fn every_name_is_the_home_plus_a_name() {
		let dir = std::env::temp_dir().join(format!("home_test_{}", std::process::id()));
		// SAFETY: single-threaded cell; the variable is removed below.
		unsafe { std::env::set_var("TALEBOX_DATA", &dir) };
		assert_eq!(home(), dir);
		assert_eq!(spine("chunk"), dir.join("chunk.spine.redb"));
		assert_eq!(local("tavla"), dir.join("tavla"));
		assert_eq!(cache("kurji"), dir.join("cache/kurji"));
		assert_eq!(pool(), dir.join("pool"));
		assert_eq!(file("node.k"), dir.join("node.k"));
		// SAFETY: as above.
		unsafe { std::env::remove_var("TALEBOX_DATA") };
	}

	/// Unset, the home is absolute: a box never writes into whatever
	/// directory the process happened to be started from.
	#[test]
	fn without_the_env_the_home_is_absolute() {
		// SAFETY: single-threaded cell; the value is restored below.
		let was = std::env::var_os("TALEBOX_DATA");
		unsafe { std::env::remove_var("TALEBOX_DATA") };
		assert!(home().is_absolute(), "{:?}", home());
		if let Some(was) = was {
			unsafe { std::env::set_var("TALEBOX_DATA", was) };
		}
	}
}
