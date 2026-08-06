//! A shim over [`zarci::serve`]. The dev loop keeps a binary per service;
//! the `talebox` bin calls the very same [`zarci::serve::build`].

#[tokio::main]
async fn main() { common::node::solo(zarci::serve::GREETING, zarci::serve::build).await }
