//! Every `talebox` integration test, in **one** binary.
//!
//! It used to be thirteen — `tests/cli.rs`, `tests/revocation.rs`, one file
//! per subject, which is how cargo discovers `tests/*.rs`. That shape costs
//! twice, and both costs are paid on every run:
//!
//! - **cargo serializes test binaries.** Thirteen binaries ran one after
//!   another and the wall time was their sum, even though these suites are
//!   process orchestration — sleeping on a poll, waiting on a socket — and
//!   overlap almost perfectly. libtest *does* parallelize, but only inside
//!   one binary, so the only way to overlap `join_ceremony` with `recovery`
//!   is to make them modules of the same one.
//! - **thirteen links.** Each binary linked the whole dependency tree with
//!   full debug info (~400 MB apiece then; ~160 MB under the current
//!   `debug = 0` + `strip = "debuginfo"` profile), and eight of them each
//!   recompiled the `node` harness. Now: one link, one harness.
//!
//! So the files are modules, `mod node;`/`mod tmp;` is declared once here
//! instead of per file, and libtest names become `revocation::…` — which is
//! what `docs/promises.toml` points at, and what `--test it <filter>` selects.
//!
//! ```sh
//! cargo test -p talebox --test it                       # all of it
//! cargo test -p talebox --test it revocation::           # one suite
//! ```
//!
//! **Everything in here shares one process**, which is the one rule this
//! shape adds: a test may not mutate the process environment, because the
//! boxes other threads are spawning inherit it. `config_audit` resolves the
//! shipped config through [`common::conf::Conf::resolve_from`] for exactly
//! that reason.

// The harness, shared. `node` boots real processes; `tmp` says where their
// bytes may go; `audit` is how the audit suites read shipped files; `dacru`
// locates the binary *this run* built.
mod audit;
mod dacru;
mod node;
mod tmp;

// The suites, cheapest first — the order a reader should meet them in, not
// the order they run in.
mod adopt;
// The blind hunt against the anchor's promises (AGENTS.md, "The blind
// rule"): authored from docs/anchor.md + docs/lanli.md and the harness
// alone, never from the implementations. A red cell here is a finding,
// not a broken test.
mod anchor_blind_filing;
mod anchor_blind_ingest;
mod anchor_blind_progra;
mod anchor_blind_views;
mod cli;
mod config_audit;
mod doc;
mod door;
mod durable_ack;
mod exit_readable;
mod fed_boot;
mod first_boot;
mod ingest;
mod join_ceremony;
mod kurji_bytes;
mod kurji_spine;
mod lanli;
mod mount_facets;
mod mount_hosts;
mod mount_tree;
mod mount_world;
mod notify;
mod one_binary;
mod progra;
mod promises;
mod recovery;
mod release;
mod revocation;
mod route_audit;
mod takeout;
mod tales;
// The blind hunt against tavla's promises (AGENTS.md, "The blind rule";
// docs/tavla.md §9 P2): authored from docs/tavla_sync.md, the tavla section
// of docs/family_services.md and the harness alone, never from the
// implementation. A red cell here is a finding, not a broken test.
mod tavla_blind;
