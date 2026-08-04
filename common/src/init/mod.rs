use std::{fs, path::PathBuf};

/// Common data management functionality for the Slepau, initialization, backups etc...
use log::{error, info, trace};
use serde::{de::DeserializeOwned, Serialize};

use crate::utils::{LockedAtomic, DB_BACKUP_FOLDER, DB_INIT, DB_PATH};

pub mod backup;
pub mod magic_bean;

pub async fn init<T: DeserializeOwned + Default>() -> T {
	fn failover<T: Default>(path: &str) -> T {
		info!("Reading {} failed, initializing empty DB", path);
		T::default()
	}

	// If db_init present, then attempt to connect to it's URL and initialize from it
	match DB_INIT.as_ref() {
		Some(db_init) => {
			trace!("Fetching {}", db_init);
			failover(db_init)
			// match reqwest::get(format!("{db_init}/api/mirror/{}", magic_bean::MAGIC_BEAN)).await {
			// 	Ok(v) => {
			// 		if v.status() != StatusCode::OK {
			// 			return failover(db_init);
			// 		}
			// 		serde_json::from_slice::<T>(&v.bytes().await.unwrap()).unwrap()
			// 	}
			// 	_ => failover(db_init),
			// }
		},
		None => {
			let db_path = DB_PATH.clone();
			match fs::read_to_string(&db_path) {
				Ok(db_json) => match serde_json::from_str::<T>(db_json.as_str()) {
					Ok(db_in) => {
						info!("Read {}", &db_path);

						db_in
					},
					Err(err) => {
						error!("Failed parsing {db_path}: {err}. Trying the newest backup.");
						newest_backup().unwrap_or_else(|| failover(&db_path))
					},
				},
				_ => failover(&db_path),
			}
		},
	}
}

/**
 * Instead of taking a &T, we take the locked atomic and handle errors accordingly right here.
 *
 * Only allow clearing poison if we're shutting down, otherwise leave it false.
 **/
pub fn save_db<T: Serialize>(db: &LockedAtomic<T>, clear_poison: bool) {
	if db.is_poisoned() {
		if clear_poison {
			error!(
				"DB was poisoned, we'll clear it for now. \
				This probaly happened because of an error. \
				Logging service will soon be implemented to notify of these."
			);
			db.clear_poison();
		} else {
			error!("DB was poisoned and we're not allowed to unpoison it, so we can't save.");
			return;
		}
	}

	#[cfg(debug_assertions)]
	let data = serde_json::to_string_pretty(&*db.read().unwrap()).unwrap();

	#[cfg(not(debug_assertions))]
	let data = serde_json::to_string(&*db.read().unwrap()).unwrap();

	let db_path = DB_PATH.clone();
	// Write to a temp file first, then rename atomically so a crash
	// mid-write can't leave a truncated DB behind
	let tmp_path = format!("{db_path}.tmp");
	match fs::write(&tmp_path, &data).and_then(|()| fs::rename(&tmp_path, &db_path)) {
		Ok(()) => info!("DB saved on {db_path}"),
		Err(e) => {
			error!("Saving DB to path {db_path}: {e}");
		},
	};
}

/// Try loading the DB from the newest valid backup in DB_BACKUP_FOLDER
fn newest_backup<T: DeserializeOwned>() -> Option<T> {
	let mut backups = fs::read_dir(DB_BACKUP_FOLDER.as_str())
		.ok()?
		.filter_map(|e| e.ok())
		.filter_map(|e| {
			let name = e.file_name().into_string().ok()?;
			let days: u64 = name.strip_suffix(".json")?.parse().ok()?;
			Some((days, e.path()))
		})
		.collect::<Vec<(u64, PathBuf)>>();
	backups.sort_unstable_by_key(|(days, _)| *days);

	// Try from newest to oldest
	for (_, path) in backups.into_iter().rev() {
		if let Ok(db_json) = fs::read_to_string(&path) {
			if let Ok(db) = serde_json::from_str::<T>(db_json.as_str()) {
				info!("Recovered DB from backup {path:?}.");
				return Some(db);
			}
		}
	}
	None
}
