//! A shim over [`media::serve`]. The dev loop keeps a binary per service;
//! the `talebox` bin calls the very same [`media::serve::build`].

#[tokio::main]
async fn main() { common::node::solo(media::serve::GREETING, media::serve::build).await }
