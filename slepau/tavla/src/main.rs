//! A shim over [`tavla::serve`]. The dev loop keeps a binary per service;
//! at wire-in this becomes `common::node::solo(GREETING, serve::build)` like
//! the other slepau, and the `talebox` bin calls the very same build.

#[tokio::main]
async fn main() { tavla::serve::run().await }
