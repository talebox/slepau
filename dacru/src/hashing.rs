//! Content hashes: whole files, and the mtimes that decide which files
//! need one.
//!
//! Empty on purpose. **T2a** moves `ingest::hash_all`/`hash_file`/
//! `mtime_ns` and the two whole-file blake3 one-liners here (D11).
