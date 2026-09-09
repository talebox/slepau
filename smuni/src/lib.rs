//! smuni (Lojban: *meaning*) — derivable meaning, as a crate
//! (`docs/smuni.md`). The librarian's portable half, narrowed to what
//! generalizes past one household:
//!
//! > **smuni computes meaning from facts it is handed. It holds no
//! > state, serves no door, calls no network, and never refuses to
//! > start.**
//!
//! The refusals, up front: no axum, no tokio, no socket, no savefile, no
//! config file, no network, no HTTP. Functions in, values out. Nothing
//! here reads a clock, an environment variable or a global — every rule
//! is a pure function of its arguments, which is what makes a hash-keyed
//! cache over them honest, and what lets the same answer come back on
//! another machine. The one impurity is [`vectors::VectorFile`]'s mmap,
//! and its path comes from the caller.
//!
//! - [`rules`] — the deterministic floor: kind, dates with their
//!   provenance, the label rules, the civil-date math.
//! - [`clusters`] — the near-dup ladder: dHash, name stems, cosine, all
//!   into one union-find. The vector lookup arrives as a closure.
//! - [`vectors`] — the f16 codec, and the flat file the floats live in.
//! - [`judgment`] — what a cached model answer is, how it is keyed, and
//!   when an old one still stands.
//! - [`tokenizer`] — WordPiece, BERT-uncased, pure: a vocabulary in,
//!   token ids out.
//! - [`embed`] — [`embed::embed`], and the 15 MB of weights it rides on.
//!   The one model small enough to be unconditional, so it is compiled in:
//!   no download at build, at boot, or ever.
//!
//! lanli (`docs/lanli.md`) is the first consumer, and nothing here knows
//! it: a caller brings the facts, the prompt contracts and the store.

pub mod clusters;
pub mod embed;
pub mod judgment;
pub mod rules;
pub mod tokenizer;
pub mod vectors;

mod unicode;
