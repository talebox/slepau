use std::net::{IpAddr, Ipv4Addr};

use chrono::Utc;
use log::error;
use serde::Serialize;
use sonnerie::{record, CreateTx, Record, RecordBuilder};

use crate::{proquint::Proquint, sonnerie::DB_PATH_LOG};

pub fn ip_to_u32(ip: IpAddr) -> u32 {
	match ip {
		IpAddr::V4(v4) => v4.into(),
		IpAddr::V6(_) => 0,
	}
}

#[derive(Serialize)]
pub struct RecordValues {
	pub key: String,
	pub time: u64,
	pub ip: String,
	pub user: Option<String>,
	pub id: Option<String>,
}
impl RecordValues {
	/// Parses an ip-log record (format `u[s[U...]]`).
	///
	/// Returns `None` for records logged with any other schema,
	/// instead of panicking on unexpected column types.
	pub fn parse(r: &Record) -> Option<Self> {
		let f = r.format();
		if !f.starts_with('u') {
			return None;
		}
		let user = (f.as_bytes().get(1) == Some(&b's')).then(|| r.get::<String>(1));
		let id = (f.as_bytes().get(2) == Some(&b'U')).then(|| {
			let v = r.get::<u64>(2);
			if v <= u32::MAX.into() {
				Proquint::<u32>::from(v as u32).to_quint()
			} else {
				Proquint::<u64>::from(v).to_quint()
			}
		});
		Some(Self {
			key: r.key().into(),
			time: r.timestamp_nanos(),
			ip: Ipv4Addr::from(r.get::<u32>(0)).to_string(),
			user,
			id,
		})
	}
}

/// Writes a single record, best-effort.
///
/// Logging must never crash business logic, so failures
/// (full disk, corrupt db, ...) are logged, not propagated.
fn log(name: &str, values: impl RecordBuilder) {
	let mut t = match CreateTx::new(DB_PATH_LOG.as_path()) {
		Ok(t) => t,
		Err(err) => {
			error!("Couldn't create log transaction for '{name}': {err:?}");
			return;
		},
	};
	if let Err(err) = t.add_record(name, Utc::now().naive_utc(), values) {
		error!("Couldn't add log record '{name}': {err:?}");
		return;
	}
	if let Err(err) = t.commit() {
		error!("Couldn't commit log record '{name}': {err:?}");
	}
}

pub fn log_ip(name: &str, ip: IpAddr) { log(name, record(ip_to_u32(ip))); }
pub fn log_ip_user(name: &str, ip: IpAddr, user: &str) {
	log(name, record(ip_to_u32(ip)).add(user));
}
pub fn log_ip_user_id(name: &str, ip: IpAddr, user: &str, id: u64) {
	log(name, record(ip_to_u32(ip)).add(user).add(id));
}
pub fn log_ip_user_id_bytes(name: &str, ip: IpAddr, user: &str, id: u64, size: u32) {
	log(name, record(ip_to_u32(ip)).add(user).add(id).add(size));
}
