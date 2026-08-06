//! A shim over [`auth::serve`]. The dev loop keeps a binary per service;
//! the `talebox` bin calls the very same [`auth::serve::build`].

#[tokio::main]
async fn main() { common::node::solo(auth::serve::GREETING, auth::serve::build).await }
