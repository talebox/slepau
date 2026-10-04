use serde::{Deserialize, Serialize};

pub mod alloc;
pub mod blob;
pub mod cache;
pub mod client_ip;
pub mod conf;
pub mod error;
pub mod federation;
pub mod fenced;
pub mod gossip;
pub mod household;
pub mod http;
pub mod init;
pub mod knobs;
pub mod models;
pub mod node;
pub mod note;
pub mod proquint;
pub mod push;
pub mod reach;
pub mod resource;
pub mod samn;
pub mod socket;
pub mod sonnerie;
pub mod spine;
pub mod stage;
pub mod test_env;
pub mod tls;
pub mod utils;
pub mod vreji;
pub mod wire;

#[derive(Serialize, Deserialize, Default, Debug)]
#[serde(default)]
pub struct Cache {
	pub last_backup: u64,
}
