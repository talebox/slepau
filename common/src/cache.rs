use std::{fs, path::Path};

use log::{error, info};

use crate::{Cache, conf::Conf, init::write_atomic};

impl Cache {
	pub fn init(conf: &Conf) -> Self {
		fs::read(&conf.cache_path)
			.map(|v| serde_json::from_slice::<Cache>(v.as_ref()).unwrap())
			.unwrap_or_default()
	}
	/// Tmp-then-rename like the DB: a crash mid-save can't leave a
	/// truncated cache for [`Cache::init`] to choke on
	pub fn save(&self, conf: &Conf) {
		let s = serde_json::to_string_pretty(self).unwrap();
		if let Err(err) = write_atomic(Path::new(&conf.cache_path), s.as_bytes()) {
			error!("Couldn't write cache: {err:?}");
		} else {
			info!("Saved cache -> {}", conf.cache_path);
		}
	}
}

#[cfg(test)]
mod tests {
	use std::fs;

	use super::*;
	use crate::test_env::TmpDir;

	/// **The cache is saved the way the DB is**: a new file renamed into
	/// place, no `.tmp` left beside it — one atomic write in the crate, so
	/// a crash mid-save can't leave a truncated `cache.json` for
	/// [`Cache::init`] to choke on.
	#[test]
	fn a_cache_save_is_a_new_file_and_leaves_no_tmp_behind() {
		let dir = TmpDir::new("common_cache", "save");
		let cache_path = dir.join("cache.json").to_string_lossy().into_owned();
		let conf = Conf::resolve_from("media", |name| {
			(name == "CACHE_PATH").then(|| cache_path.clone())
		});

		Cache { last_backup: 1 }.save(&conf);
		assert_eq!(Cache::init(&conf).last_backup, 1);
		let first = fs::metadata(&conf.cache_path).unwrap();

		Cache { last_backup: 2 }.save(&conf);
		assert_eq!(Cache::init(&conf).last_backup, 2);
		#[cfg(unix)]
		{
			use std::os::unix::fs::MetadataExt;
			assert_ne!(
				fs::metadata(&conf.cache_path).unwrap().ino(),
				first.ino(),
				"replaced by a new file, not rewritten in place"
			);
		}
		let mut names: Vec<String> = fs::read_dir(dir.path())
			.unwrap()
			.map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
			.collect();
		names.sort();
		assert_eq!(names, vec!["cache.json"], "no .tmp beside it");
	}
}
