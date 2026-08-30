//! A shim over [`tavla::serve`]. The dev loop keeps a binary per service;
//! the `talebox` bin calls the very same [`tavla::serve::build`].

#[tokio::main]
async fn main() { common::node::solo(tavla::serve::GREETING, tavla::serve::build).await }
