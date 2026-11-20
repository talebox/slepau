//! A shim over [`rilti::serve`]. The dev loop keeps a binary per service;
//! the `talebox` bin calls the very same [`rilti::serve::build`].

#[tokio::main]
async fn main() { common::node::solo(rilti::serve::GREETING, rilti::serve::build).await }
