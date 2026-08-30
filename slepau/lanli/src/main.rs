//! A shim over [`lanli::serve`]. The dev loop keeps a binary per service;
//! the `talebox` bin will call the very same [`lanli::serve::build`].

#[tokio::main]
async fn main() { common::node::solo(lanli::serve::GREETING, lanli::serve::build).await }
