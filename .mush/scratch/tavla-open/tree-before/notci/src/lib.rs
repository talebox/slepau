//! notci (Lojban: *a note, a message*) — the note's words and shape
//! (`docs/notes.md`, the design of record), in one place.
//!
//! There were three. `common`'s implementation served every slepau; dacru's
//! was a hand-written twin, because the mount is a FUSE client and `common`
//! would drag axum, redb and reqwest into it for one pattern; and the client
//! core carried a narrow, claim-only copy, because it has to build for
//! Android and takes no axum either. The *grammar* never drifted — all three
//! baked `config/regex.toml` — but the *region logic* (walking the tail,
//! splicing a line, rebuilding the block) existed three times, and one
//! corpus, `config/note_vectors.json`, was the only thing holding the copies
//! together. So: one implementation, three consumers.
//!
//! - the services reach it as `common::note` (a re-export: chunk's write
//!   path, its graph, its conflict copy and its tidier all name that path);
//! - dacru links it directly, as `notci::note`;
//! - the client links it for [`note::set_claim`] alone — the claim a
//!   re-mint carries to its new resource.
//!
//! The refusals, up front: no axum, no tokio, no socket, no savefile, no
//! config, no network, no HTTP. Every function is a pure function of its
//! arguments, which is what lets the same bytes come back on any machine,
//! and the one file it answers to — the corpus — is baked in at compile
//! time.
//!
//! The web and the app never parse a note's text: they are field clients,
//! they read the fields a view carries and they write fields, and the text
//! is assembled where the bytes are. There is deliberately no JS twin here
//! to drift.

pub mod note;
