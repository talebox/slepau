//! The one walk: read_dir → sort → stat → receipt, symlinks recorded and
//! never followed, the House a wall by name *and* by ancestry.
//!
//! Empty on purpose. `ingest::visit` and `takeout::walk` are the two
//! copies this replaces; **T2a** merges them here, and with them the fix
//! that every file push — a preserved repo's dirty files included — goes
//! through `rules::matching_file` (R2), and that a mount inside a Takeout
//! folder is a wall too (R6/D8).
