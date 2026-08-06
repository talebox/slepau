//! A shim over [`samn::serve`]. The dev loop keeps a binary per service;
//! the `talebox` bin calls the very same [`samn::serve::build`], behind
//! its `samn` feature.

#[tokio::main]
async fn main() { common::node::solo(samn::serve::GREETING, samn::serve::build).await }
