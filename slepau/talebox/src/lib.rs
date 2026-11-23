//! **The node.** Every slepau's router in one process, the web dist inside
//! it, the federation wire, and the exit hatch's CLI on the front.
//!
//! This is a *packaging* crate and nothing else (`docs/talebox_release.md`):
//! the services stay exactly the crates they are,
//! keep their own ports, and read the same config. `main.rs` per service
//! still exists and still works — the dev loop runs those. `src/main.rs`
//! here is the clap surface over this library, and the release artifact is
//! one file per arch.
//!
//! ## Why a library and not just a binary
//!
//! A binary can only be asked questions by being *run*, so every question
//! about the front door's table, the export handler or the status merge
//! used to cost a booted box and five listeners. The modules below are
//! public so a test — or the Tauri app, or any future embedder — can reach
//! a router with [`tower::ServiceExt::oneshot`] instead. Nothing outside
//! this crate may *depend* on it in the workspace sense (it is the
//! packaging of the services, not a service), but everything inside its own
//! test tree may, and that is where the suite's speed comes from.
//!
//! | module | what it is |
//! |---|---|
//! | [`serve`] | the boot: every carried slepau, one runtime, one shutdown |
//! | [`web`] | the front door — the build-time table and the runtime doc layer |
//! | [`fed`] | the federation wire: transport, node, and the release wave gate |
//! | [`blob`] | the blob plane: placement, claims, and the bytes themselves |
//! | [`union`] | entry union: a carrier's journal, offered to the pen that owns it |
//! | [`directory`] | the family directory: `/f/<key>`, the record this box holds |
//! | [`canon`] | what the owner holds, read off the newest head it signed |
//! | [`discover`] | the UDP answer a fresh install finds this box by (`/pair`'s neighbour in `docs/vidni.md` §7.9) |
//! | [`doc`] | the record's CLI — show, sign, push, checkout |
//! | [`first_boot`] | the terminal ceremony that turns a binary into a box |
//! | [`heal`] | the pool's maintenance pass |
//! | [`pair`] | the door a pair code points at: `/pair`, public and script-free |
//! | [`release`] | the release lane this box serves to its peers |
//! | [`spine`] | `talebox spine` — a stopped box's tables, inspected |
//! | [`settings`] | `talebox settings` — the knobs of a box that isn't serving |
//! | [`status`] | `talebox status` — the merged `fed/*` view |
//! | [`update`] | self-update: check, stage, re-exec |

pub mod blob;
pub mod canon;
pub mod directory;
pub mod discover;
pub mod doc;
pub mod fed;
pub mod first_boot;
pub mod heal;
pub mod pair;
pub mod release;
pub mod serve;
pub mod settings;
pub mod spine;
pub mod status;
pub mod union;
pub mod update;
pub mod web;

/// What this build is. Stamped into `--version`, into `GET /version` on
/// the web listener (E point 3's toast), and \u2014 through
/// `pool::head::HEAD_FORMAT` \u2014 into every head it signs, which is what
/// lets an older build refuse a snapshot from the future (E point 4).
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
