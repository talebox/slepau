//! A shim over [`progra::serve`]. The dev loop keeps a binary per
//! service; the `talebox` bin calls the same [`progra::serve::build`].

#[tokio::main]
async fn main() {
	common::node::solo(progra::serve::GREETING, progra::serve::build).await
}
