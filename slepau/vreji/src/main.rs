//! A shim over [`vreji::serve`]. The dev loop keeps a binary per service;
//! the `talebox` bin calls the very same [`vreji::serve::build`].

#[tokio::main]
async fn main() { common::node::solo(vreji::serve::GREETING, vreji::serve::build).await }
