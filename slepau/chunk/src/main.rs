//! A shim over [`chunk::serve`]. The dev loop keeps a binary per service;
//! the `talebox` bin calls the very same [`chunk::serve::build`].

#[tokio::main]
async fn main() { common::node::solo(chunk::serve::GREETING, chunk::serve::build).await }
