//! One manifest row, one parser, one policy per caller.
//!
//! Empty on purpose. Three parsers and two writers of the same file live
//! in `send`, `ingest` and `takeout` today; **T2a** merges them here
//! around `client::batch::TreeEntry` as the single row type, with the
//! bad-line policy an argument rather than a fork (D6).
