//! The app shell, with no webview attached.
//!
//! JSON lines in on stdin, JSON lines out on stdout, logs on stderr —
//! `client_headless`'s shape, wrapped around the *real* shell: `core.rs`,
//! `commands.rs`, `http.rs`, the blob cache and the front-door dispatch all
//! run exactly as they do under a webview. `tauri::test`'s mock runtime
//! provides a real `AppHandle` (manage/state/emit/listen all work) without a
//! window or a display server. See docs/app_testing.md.
//!
//! Key first: `TALEBOX_ROOT` is the family's root public key in hex,
//! `TALEBOX_RECORD` a record file (`{doc, root, sig}`) and
//! `TALEBOX_DIRECTORY` the directory list — `Shell::open` boots the family
//! from them (a stored family and its cached record also work), never from
//! an address. `TALEBOX_NODE` is gone; the app holds a key, never an address.
//!
//! ```text
//! TALEBOX_ROOT=<64 hex> TALEBOX_RECORD=<doc.json> TALEBOX_DATA=.tmp/e2e/phone \
//!   app_headless
//! {"cmd":"http_fetch","method":"POST","url":"/login","body":"{\"user\":\"ada\",\"pass\":\"…\"}"}
//! {"cmd":"socket_send","stream":"/chunk/stream","text":"{\"resource\":\"views/notes\",\"id\":1}"}
//! {"cmd":"pending"}
//! ```
//!
//! Every `talebox://*` event the webview would hear is forwarded to stdout
//! as `{"event":"socket"|"status"|"pending"|"acked"|"refused"|"reminted", …}`,
//! and every notice the budget lets through as `{"event":"notice", …}` (see
//! [`notify::Recorded`]).

use std::{env, path::PathBuf, sync::Arc};

use serde::Deserialize;
use serde_json::{Value, json};
use talebox_app_lib::{
	commands,
	core::{self, Shell},
	http::HttpRequest,
	notify, protocol,
};
use tauri::{AppHandle, Listener, Manager, test::MockRuntime};
use tokio::io::{AsyncBufReadExt, BufReader};

#[derive(Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
enum Cmd {
	/// What `SocketDB.send` produces, dispatched the way the bridge does.
	/// The reply arrives as a `socket` event, id and all.
	SocketSend {
		text: String,
		#[serde(default)]
		stream: Option<String>,
	},
	/// The bridge's `fetch`: one request to the node, the core's cookie on
	/// it. A `/login` here logs the core in (`Set-Cookie` is captured).
	HttpFetch {
		#[serde(default)]
		tag: Option<String>,
		#[serde(flatten)]
		request: HttpRequest,
	},
	/// The custom-scheme door, minus the webview: what an `<img src>` gets.
	FrontDoor {
		#[serde(default)]
		tag: Option<String>,
		method: String,
		/// Path with its query (`/kurji/kurji/babab_dabab?max=500`)
		path: String,
		#[serde(default)]
		headers: Vec<(String, String)>,
	},
	FamilySet {
		spec: String,
	},
	FamilyGet {},
	/// Every family this install holds, the running one marked
	Families {},
	/// A move to a family already held, by its root key in hex
	FamilySwitch {
		root: String,
	},
	Pending {
		#[serde(default)]
		tag: Option<String>,
	},
	/// The value the UI would see offline: cache + queued writes overlaid
	Cached {
		resource: String,
		#[serde(default)]
		stream: Option<String>,
	},
	/// Forgets the token without touching the journal
	Logout,
	Quit,
}

fn out(v: Value) {
	println!("{v}");
}

/// `{"event": <name>, …payload}` — the payload's own fields, flattened.
fn event_out(name: &str, payload: &str) {
	let parsed: Value = serde_json::from_str(payload).unwrap_or(Value::Null);
	let mut obj = match parsed {
		Value::Object(map) => map,
		other => {
			let mut map = serde_json::Map::new();
			if !other.is_null() {
				map.insert("value".into(), other);
			}
			map
		},
	};
	obj.insert("event".into(), json!(name));
	out(Value::Object(obj));
}

fn main() {
	let env = env_logger::Env::default()
		.filter_or("LOG_LEVEL", "info")
		.write_style_or("LOG_STYLE", "auto");
	env_logger::init_from_env(env);
	// One crypto provider, same as lib.rs::run(): ring, before anything TLS.
	rustls::crypto::ring::default_provider()
		.install_default()
		.ok();

	// A real `AppHandle` over the mock runtime: no window, no display.
	let app = tauri::test::mock_builder()
		.build(tauri::test::mock_context(tauri::test::noop_assets()))
		.expect("a mock app");
	let handle = app.handle().clone();

	let data: PathBuf = env::var("TALEBOX_DATA")
		.unwrap_or_else(|_| ".tmp/talebox_app".into())
		.into();
	std::fs::create_dir_all(&data).expect("a writable data dir");
	let shell = Arc::new(Shell::open(data));
	app.manage(shell.clone());
	// The budget is the same one a desktop runs; only the mouth differs.
	// `Recorded` prints one `{"event":"notice",…}` line per bubble, which is
	// how `test app` asserts that a re-edit says nothing and a resolved
	// conflict says nothing more. Managed before the core starts, so the
	// told-set is pointed at the node's file the moment it does.
	app.manage(Arc::new(notify::Notify::new(Box::new(notify::Recorded))));

	// Forward every event the webview would hear, before the core starts,
	// so the first `status` is already on the record.
	for (name, event) in [
		("socket", core::EV_SOCKET),
		("status", core::EV_STATUS),
		("pending", core::EV_PENDING),
		("acked", core::EV_ACKED),
		("refused", core::EV_REFUSED),
		("reminted", core::EV_REMINTED),
	] {
		handle.listen(event, move |ev| event_out(name, ev.payload()));
	}

	// The same runtime `lib.rs` blocks on: `conn::spawn` and friends need a
	// tokio context, and the shell's internals spawn on both this and
	// `tokio::spawn` — which resolve to the same place from in here.
	tauri::async_runtime::block_on(run(handle, shell));
}

async fn run(handle: AppHandle<MockRuntime>, shell: Arc<Shell>) {
	// The lane points the shell at a family with `TALEBOX_ROOT` and
	// `TALEBOX_RECORD`, read in `Shell::open`; a stored family also works.
	shell.start(&handle).await;
	tauri::async_runtime::spawn(core::flush_loop(handle.clone()));

	out(json!({
		"event": "ready",
		"family": shell.family_info(),
		"device": shell.device().id(),
		"pending": shell.pending().count,
	}));

	let mut lines = BufReader::new(tokio::io::stdin()).lines();
	while let Ok(Some(line)) = lines.next_line().await {
		if line.trim().is_empty() {
			continue;
		}
		match serde_json::from_str::<Cmd>(&line) {
			Ok(Cmd::Quit) => break,
			// Spawned, not awaited: a read waiting out an offline timeout
			// must not deafen the loop to the commands behind it.
			Ok(cmd) => {
				let handle = handle.clone();
				let shell = shell.clone();
				tauri::async_runtime::spawn(async move { dispatch(cmd, handle, shell).await });
			},
			Err(err) => out(json!({"event": "error", "reason": err.to_string()})),
		}
	}
	shell.cache_flush();
	for handle in shell.handles() {
		handle.shutdown();
	}
	out(json!({"event": "bye"}));
}

async fn dispatch(cmd: Cmd, handle: AppHandle<MockRuntime>, shell: Arc<Shell>) {
	match cmd {
		Cmd::SocketSend { text, stream } => {
			// The reply (when the message carried an id) arrives as a
			// `socket` event, exactly as the bridge would hear it.
			if let Err(reason) =
				commands::socket_send(handle.clone(), handle.state(), text, stream).await
			{
				out(json!({"event": "error", "reason": reason}));
			}
		},
		Cmd::HttpFetch { tag, request } => {
			let url = request.url.clone();
			match commands::http_fetch(handle.clone(), handle.state(), request).await {
				Ok(reply) => out(json!({
					"event": "http",
					"tag": tag,
					"url": url,
					"status": reply.status,
					"status_text": reply.status_text,
					"headers": reply.headers,
					"body": reply.body,
					"body_base64": reply.body_base64,
				})),
				Err(reason) => {
					out(json!({"event": "http", "tag": tag, "url": url, "error": reason}))
				},
			}
		},
		Cmd::FrontDoor {
			tag,
			method,
			path,
			headers,
		} => {
			let (path, query) = match path.split_once('?') {
				Some((p, q)) => (p.to_owned(), Some(q.to_owned())),
				None => (path, None),
			};
			let answer = protocol::dispatch(
				&handle,
				&method,
				&path,
				query.as_deref(),
				headers,
				Vec::new(),
			)
			.await;
			let header = |name: &str| {
				answer
					.headers()
					.get(name)
					.and_then(|v| v.to_str().ok())
					.map(str::to_owned)
			};
			let content_type = header("content-type");
			let cached = header("x-talebox-cached").is_some();
			let body = answer.body();
			out(json!({
				"event": "door",
				"tag": tag,
				"path": path,
				"status": answer.status().as_u16(),
				"content_type": content_type,
				"bytes": body.len(),
				"cached": cached,
				"body": std::str::from_utf8(body).ok(),
			}));
		},
		Cmd::FamilySet { spec } => match shell.set_family(&handle, &spec).await {
			Ok(info) => out(json!({"event": "family", "family": info})),
			Err(reason) => out(json!({"event": "family", "error": reason})),
		},
		Cmd::FamilyGet {} => out(json!({"event": "family", "family": shell.family_info()})),
		Cmd::Families {} => out(json!({"event": "families", "families": shell.families()})),
		Cmd::FamilySwitch { root } => match shell.set_family(&handle, &root).await {
			Ok(info) => out(json!({"event": "family", "family": info})),
			Err(reason) => out(json!({"event": "family", "error": reason})),
		},
		Cmd::Pending { tag } => {
			let p = shell.pending();
			let mut v = serde_json::to_value(&p).unwrap_or_default();
			if let Value::Object(map) = &mut v {
				map.insert("event".into(), json!("pending"));
				map.insert("tag".into(), json!(tag));
			}
			out(v);
		},
		Cmd::Cached { resource, stream } => {
			let value = shell.cached_for(stream.as_deref().unwrap_or(core::STREAM), &resource);
			out(json!({"event": "cached", "resource": resource, "value": value}));
		},
		Cmd::Logout => {
			let info = commands::logout(handle.state());
			out(json!({"event": "family", "family": info}));
		},
		Cmd::Quit => {},
	}
}
