//! The note's text — `notci::note`, re-exported.
//!
//! It lives in [`notci`] now: the note had three implementations (this
//! module, dacru's hand-written twin, and the client's claim-only copy),
//! one grammar (`config/regex.toml`, which all three baked) and one corpus
//! holding them together (`config/note_vectors.json`). The extraction left
//! one implementation and three consumers (`docs/notes.md` §"One grammar,
//! Rust twice, and nothing in JS" — the twice is once).
//!
//! Every `common::note::…` path still resolves — chunk's write path, its
//! graph, its conflict copy, its tidier and the tests all name this one —
//! and a service that wants the crate itself can link `notci` directly.

pub use notci::note::*;
