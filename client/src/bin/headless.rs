//! The core, with no webview attached.
//!
//! JSON lines in on stdin, JSON lines out on stdout, logs on stderr — so
//! `test_e2e` can drive the replay and conflict flows the acceptance
//! walkthrough describes without a browser or a phone in the loop.
//!
//! ```text
//! TALEBOX_ROOT=<64 hex> TALEBOX_RECORD=<doc.json> TALEBOX_DATA=.tmp/e2e/phone \
//!   client_headless
//! {"cmd":"login","user":"alice","pass":"alice-pass-1"}
//! {"cmd":"write","resource":"chunks/babab_dabab/value","value":"# Note\n\nid: babab_dabab\n"}
//! {"cmd":"pending"}
//! ```
//!
//! Key first: `TALEBOX_ROOT` is the root public key in hex, `TALEBOX_RECORD`
//! a record file (`{doc, root, sig}`) and `TALEBOX_DIRECTORY` the directory
//! list — the record is booted through the family store, and the journal,
//! token and spool live under the family. `TALEBOX_AT` is the one address
//! road left, and it is a **test instrument**, not a client shape:
//! `web/e2e/honesty.test.js`'s Gate speaks for the stack on a loopback port
//! no record can name, so `clients.mjs` hands the core that address directly
//! (one target, no plan, no family leaves). Every lane boots key-first.
//!
//! Kill it mid-queue and start it again: the journal is a real file, so
//! the queue is exactly where it was.

use std::{env, path::PathBuf, sync::Arc};

use client::{
	cache::Cache,
	conn::{
		self, Config, Event, Handle, MEDIA_POST, NodeUploader, Status, TlsFetch, Uploads,
	},
	family::{
		FamilyCell,
		source::{Directory, File, RecordSource, bases_from},
		store::Store,
	},
	journal::Journal,
	secret::{DeviceKey, FileToken, TokenStore},
	upload::Spool,
};
use serde::Deserialize;
use serde_json::json;
use tokio::io::{AsyncBufReadExt, BufReader};

#[derive(Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
enum Cmd {
	Login {
		user: String,
		pass: String,
	},
	/// Forgets the token without touching the journal: what a stale token
	/// looks like from the outside
	Logout,
	Write {
		resource: String,
		value: String,
		#[serde(default)]
		base: Option<String>,
	},
	/// Queues a photo: the bytes are read from `path`, spooled beside the
	/// journal and posted when there is somebody to post them to
	Upload {
		path: String,
		#[serde(default)]
		mime: Option<String>,
	},
	Request {
		resource: String,
		#[serde(default)]
		value: Option<String>,
	},
	/// The canonical value with the journal overlaid, as the UI sees it
	Cached {
		resource: String,
	},
	Pending,
	Quit,
}

fn main() {
	env_logger::init();
	let rt = tokio::runtime::Runtime::new().expect("a tokio runtime");
	rt.block_on(run());
}

fn out(v: serde_json::Value) {
	println!("{v}");
}

async fn run() {
	let data: PathBuf = env::var("TALEBOX_DATA")
		.unwrap_or_else(|_| ".tmp/talebox".into())
		.into();
	let stream = env::var("TALEBOX_STREAM").unwrap_or_else(|_| "/chunk/stream".into());
	// chunk speaks brotli-binary replies
	let brotli = env::var("TALEBOX_BROTLI").map(|v| v != "0").unwrap_or(true);

	// Key first, when a root is given: boot the record through the family
	// store and keep every leaf under the family. Otherwise `TALEBOX_AT`
	// is the suite's address instrument — one target, no plan, and no
	// family leaves to keep.
	let (
		mut cfg,
		token_store,
		journal_path,
		spool_dir,
		pocket_dir,
		cache_path,
		device_path,
	) = match env::var("TALEBOX_ROOT") {
		Ok(root_hex) => {
			let Some(root) = parse_root(&root_hex) else {
				out(json!({"event": "fatal", "reason": "TALEBOX_ROOT isn't 64 hex digits"}));
				return;
			};
			let store = match Store::open(&data) {
				Ok(store) => store,
				Err(err) => {
					out(json!({"event": "fatal", "reason": err.to_string()}));
					return;
				},
			};
			let sources = record_sources();
			let family = match FamilyCell::boot(store.clone(), &root, &sources) {
				Ok(family) => family,
				Err(err) => {
					out(json!({"event": "fatal", "reason": err.to_string()}));
					return;
				},
			};
			let cfg = match Config::over(family, stream, brotli, true) {
				Ok(cfg) => cfg,
				Err(err) => {
					out(json!({"event": "fatal", "reason": err.to_string()}));
					return;
				},
			};
			(
				cfg,
				store.token(&root),
				store.journal_path(&root),
				store.spool_dir(&root),
				store.pocket_dir(&root),
				store.cache_path(&root),
				store.device_key_path(),
			)
		},
		Err(_) => {
			let at = env::var("TALEBOX_AT").unwrap_or_else(|_| "http://localhost:4002".into());
			let cfg = match Config::at(at, stream, brotli, true) {
				Ok(cfg) => cfg,
				Err(err) => {
					out(json!({"event": "fatal", "reason": err.to_string()}));
					return;
				},
			};
			(
				cfg,
				FileToken::new(data.join("token")),
				data.join("journal"),
				data.join("spool"),
				data.join("pocket"),
				data.join("cache.json"),
				data.join("device.key"),
			)
		},
	};
	// The pocket rides beside the journal: registers, envelopes and wanted
	// bytes, carried between whatever boxes this device visits (D5–D7).
	cfg.pocket = Some(pocket_dir);

	// One key per data dir, beside the journal it signs for: a walkthrough
	// that kills this binary and starts it again is the same device coming
	// back, so the entries it queued stay attributable to it.
	let device = Arc::new(DeviceKey::open(device_path).expect("a writable device key"));
	let journal = Journal::open(journal_path)
		.expect("a writable journal")
		.signed_by(device.clone());
	let mut cache = Cache::open(cache_path).expect("a writable cache");
	out(json!({
		"event": "ready",
		"pending": journal.pending_count(),
		"device": device.id(),
	}));

	// Media uploads: spooled beside the journal, posted over plain HTTP.
	// The app hands the core an uploader built on the bridge's transport;
	// here the core carries its own, so the headless one is whole.
	let uploads = Uploads::new(
		Spool::open(spool_dir).expect("a writable spool"),
		Arc::new(NodeUploader::new(
			env::var("TALEBOX_MEDIA_POST").unwrap_or_else(|_| MEDIA_POST.into()),
		)),
	);
	let (handle, mut events) =
		conn::spawn_with(cfg.clone(), token_store.get(), journal, Some(uploads));
	// The journal lives in the core now; its state arrives as events
	let mut pending = Pending::default();

	let mut lines = BufReader::new(tokio::io::stdin()).lines();
	loop {
		tokio::select! {
			line = lines.next_line() => {
				let Ok(Some(line)) = line else { break };
				if line.trim().is_empty() { continue }
				match serde_json::from_str::<Cmd>(&line) {
					Ok(Cmd::Quit) => break,
					Ok(cmd) => {
						if !dispatch(cmd, &cfg, &handle, &token_store, &mut cache, &pending).await {
							break;
						}
					},
					Err(err) => out(json!({"event": "error", "reason": err.to_string()})),
				}
			}
			ev = events.recv() => {
				let Some(ev) = ev else { break };
				report(ev, &token_store, &mut cache, &mut pending);
			}
		}
	}
	handle.shutdown();
	cache.flush().ok();
	out(json!({"event": "bye"}));
}

/// `TALEBOX_ROOT`: the root public key in hex.
fn parse_root(hex_root: &str) -> Option<[u8; 32]> {
	hex::decode(hex_root.trim()).ok()?.try_into().ok()
}

/// The record sources, in the boot ladder's order: the file the lane
/// handed us, then the directory list (`TALEBOX_DIRECTORY` replaces the
/// compiled default; an off value means ask nobody).
fn record_sources() -> Vec<Box<dyn RecordSource>> {
	let mut sources: Vec<Box<dyn RecordSource>> = Vec::new();
	if let Ok(path) = env::var("TALEBOX_RECORD") {
		if !path.trim().is_empty() {
			sources.push(Box::new(File::new(path)));
		}
	}
	let configured = env::var("TALEBOX_DIRECTORY").ok();
	let bases = bases_from(configured.as_deref());
	if !bases.is_empty() {
		sources.push(Box::new(Directory::with_fetch(bases, Arc::new(TlsFetch))));
	}
	sources
}

/// What the core last said about the queue
#[derive(Default)]
struct Pending {
	count: usize,
	resources: Vec<String>,
	state: &'static str,
}

/// `false` to stop
async fn dispatch(
	cmd: Cmd,
	cfg: &Config,
	handle: &Handle,
	token_store: &FileToken,
	cache: &mut Cache,
	pending: &Pending,
) -> bool {
	match cmd {
		Cmd::Login { user, pass } => match conn::login(cfg, &user, &pass).await {
			Ok(token) => {
				token_store.set(&token).ok();
				handle.set_token(Some(token));
				out(json!({"event": "login", "ok": true}));
			},
			Err(reason) => out(json!({"event": "login", "ok": false, "reason": reason})),
		},
		Cmd::Logout => {
			token_store.clear().ok();
			handle.set_token(None);
			out(json!({"event": "logout"}));
		},
		Cmd::Write {
			resource,
			value,
			base,
		} => {
			handle.write(&resource, &value, base.as_deref());
			out(json!({"event": "queued", "resource": resource}));
		},
		Cmd::Upload { path, mime } => {
			let mime = mime.unwrap_or_else(|| "application/octet-stream".into());
			match std::fs::read(&path) {
				Ok(bytes) => match handle.upload(bytes, &mime).await {
					Ok(resource) => {
						out(json!({"event": "queued", "resource": resource, "path": path}))
					},
					Err(reason) => out(json!({"event": "error", "reason": reason})),
				},
				Err(err) => out(json!({"event": "error", "reason": format!("{path}: {err}")})),
			}
		},
		Cmd::Request { resource, value } => {
			let r = handle.request(&resource, value.as_deref()).await;
			match r {
				Ok(v) => out(json!({"event": "reply", "resource": resource, "value": v})),
				Err(reason) => {
					out(json!({"event": "reply", "resource": resource, "error": reason}))
				},
			}
		},
		Cmd::Cached { resource } => {
			// No journal here to overlay with — the core owns it — so this
			// is the canonical value as of the last sync
			out(
				json!({"event": "cached", "resource": resource, "value": cache.get(&resource)}),
			);
		},
		Cmd::Pending => out(json!({
			"event": "pending",
			"count": pending.count,
			"resources": pending.resources,
			"state": pending.state,
		})),
		Cmd::Quit => return false,
	}
	true
}

fn report(ev: Event, token_store: &FileToken, cache: &mut Cache, pending: &mut Pending) {
	match ev {
		Event::Status(s) => {
			let (state, reason) = match s {
				Status::Connecting => ("connecting", None),
				Status::Online => ("online", None),
				Status::Offline(r) => ("offline", Some(r)),
				Status::SignedOut => ("signed_out", None),
			};
			pending.state = state;
			out(json!({"event": "status", "state": state, "reason": reason}));
		},
		Event::Message(m) => {
			if let Some(value) = &m.value {
				if !m.resource.is_empty() {
					cache.set(&m.resource, value);
				}
			}
			out(json!({
				"event": "message",
				"resource": m.resource,
				"value": m.value,
				"type": m._type.map(|v| format!("{v:?}")),
			}));
		},
		Event::Acked {
			op,
			resource,
			outcome,
			id,
			conflict_id,
		} => {
			out(json!({
				"event": "acked",
				"op": op,
				"resource": resource,
				"outcome": outcome,
				"id": id,
				"conflict_id": conflict_id,
			}));
		},
		Event::Refused {
			op,
			resource,
			reason,
		} => out(json!({
			"event": "refused", "op": op, "resource": resource, "reason": reason
		})),
		Event::Reminted { from, to } => {
			out(json!({"event": "reminted", "from": from, "to": to}))
		},
		Event::Pending { count, resources } => {
			pending.count = count;
			pending.resources = resources;
			out(json!({
				"event": "pending",
				"count": pending.count,
				"resources": pending.resources,
				"state": pending.state,
			}));
		},
		// A fresh session arrived by pocket (D7). The core is already using
		// it; this end just makes it survive a restart.
		Event::Token(token) => {
			token_store.set(&token).ok();
			out(json!({"event": "token_renewed"}));
		},
	}
}
