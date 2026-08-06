use std::fs;

use log::{error, info};

use crate::{conf::Conf, Cache};

impl Cache {
	pub fn init(conf: &Conf) -> Self {
		fs::read(&conf.cache_path)
			.map(|v| serde_json::from_slice::<Cache>(v.as_ref()).unwrap())
			.unwrap_or_default()
	}
	pub fn save(&self, conf: &Conf) {
		let s = serde_json::to_string_pretty(self).unwrap();
		if let Err(err) = fs::write(&conf.cache_path, s) {
			error!("Couldn't write cache: {err:?}");
		} else {
			info!("Saved cache -> {}", conf.cache_path);
		}
	}
}
