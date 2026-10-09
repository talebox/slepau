//! A shim over [`kurji::serve`]. The dev loop keeps a binary per service;
//! the `talebox` bin calls the very same [`kurji::serve::build`].

#[tokio::main]
async fn main() { common::node::solo(kurji::serve::GREETING, kurji::serve::build).await }
