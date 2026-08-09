#![feature(stmt_expr_attributes)]
use serde::{Deserialize, Serialize};

pub mod blob;
pub mod cache;
pub mod conf;
pub mod federation;
pub mod fenced;
pub mod gossip;
pub mod http;
pub mod init;
pub mod node;
pub mod proquint;
pub mod samn;
pub mod socket;
pub mod sonnerie;
pub mod stage;
#[cfg(test)]
mod test_env;
pub mod utils;
pub mod vreji;
pub mod wire;

#[derive(Serialize, Deserialize, Default, Debug)]
#[serde(default)]
pub struct Cache {
	pub last_backup: u64,
}
