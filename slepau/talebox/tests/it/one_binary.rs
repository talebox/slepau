//! The one binary, booted for real.
//!
//! Spawns `talebox` on ephemeral ports against a throwaway directory,
//! asks each carried service one question, then sends it a SIGTERM and
//! checks that every DB came back saved *and* sealed. That last part is
//! the difference between a self-update being safe and being a data-loss
//! bug, so it is worth a real process.
//!
//! Deliberately not a unit test: `common::conf` resolves once per
//! process, and what M3 changed is precisely how a *process* reads its
//! environment.

use std::{
	fs,
	io::{Read, Write},
	net::{Shutdown, TcpListener, TcpStream},
	path::Path,
	process::{Child, Command},
	time::{Duration, Instant},
};

use pasetors::{
	keys::{AsymmetricKeyPair, Generate},
	version4::V4,
};

use crate::tmp::TmpDir;

/// A port nothing is listening on, right now. Racy in principle; the
/// alternative is a hard-coded port that collides with a dev stack.
fn free_port() -> u16 {
	TcpListener::bind("127.0.0.1:0")
		.unwrap()
		.local_addr()
		.unwrap()
		.port()
}

struct Node {
	child: Child,
	/// Dropped after `Drop for Node` has reaped the child, so the folder
	/// goes away only once nothing is writing to it any more.
	dir: TmpDir,
	ports: Ports,
}

struct Ports {
	auth: u16,
	chunk: u16,
	media: u16,
	tavla: u16,
	vreji: u16,
	web: u16,
}

impl Drop for Node {
	fn drop(&mut self) {
		self.child.kill().ok();
		self.child.wait().ok();
	}
}

/// A dist with just enough in it to answer the paths nginx answers.
fn fake_dist(root: &Path) {
	for (path, body) in [
		("talebox/home.html", "<h1>front door</h1>"),
		("chunk/home.html", "<h1>chunk home</h1>"),
		("chunk/index.abc.js", "export const a = 1;"),
		("login/index.html", "<h1>login</h1>"),
		("shell/shell.html", "<h1>shell</h1>"),
	] {
		let file = root.join(path);
		fs::create_dir_all(file.parent().unwrap()).unwrap();
		fs::write(file, body).unwrap();
	}
}

fn boot(test: &str) -> Node {
	let dir = TmpDir::new("one_binary", test);
	for sub in ["", "vreji_db", "media", "media_cache", "dist"] {
		fs::create_dir_all(dir.join(sub)).unwrap();
	}
	fake_dist(&dir.join("dist"));

	// PASETO keys. The pool's own (K_FAMILY/K_NODE) are minted by the
	// pool on first open, so they only need a path.
	let kp = AsymmetricKeyPair::<V4>::generate().unwrap();
	fs::write(dir.join("public.k"), kp.public.as_bytes()).unwrap();
	fs::write(dir.join("secret.k"), kp.secret.as_bytes()).unwrap();

	let ports = Ports {
		auth: free_port(),
		chunk: free_port(),
		media: free_port(),
		tavla: free_port(),
		vreji: free_port(),
		web: free_port(),
	};
	let p = |name: &str| dir.join(name).to_string_lossy().into_owned();

	let child = Command::new(env!("CARGO_BIN_EXE_talebox"))
		.env("LOG_LEVEL", "info")
		.env("K_PUBLIC", p("public.k"))
		.env("K_SECRET", p("secret.k"))
		.env("K_FAMILY", p("family.k"))
		.env("K_NODE", p("node.k"))
		.env("REVOKED_PATH", p("revoked.json"))
		.env("DEVICES_PATH", p("devices.json"))
		.env("DB_PATH_LOG", p("vreji_db"))
		// One pool for the box, one dataset per service — M3's collapse
		.env("POOL_FOLDER", p("pool"))
		// The supervisor's boot mark lands beside the binary; point it at
		// this run's folder so it doesn't accumulate next to the shared
		// `target/debug/talebox` that every test shares
		.env("TALEBOX_BINARY", p("talebox"))
		// …and every per-service name prefixed, which is M3's config change
		.env("AUTH_SOCKET", format!("127.0.0.1:{}", ports.auth))
		.env("AUTH_DB_PATH", p("auth.db.json"))
		.env("AUTH_CACHE_PATH", p("auth.cache.json"))
		.env("AUTH_DB_BACKUP_FOLDER", p("auth_back"))
		.env("CHUNK_SOCKET", format!("127.0.0.1:{}", ports.chunk))
		.env("CHUNK_DB_PATH", p("chunk.db.json"))
		.env("CHUNK_CACHE_PATH", p("chunk.cache.json"))
		.env("CHUNK_DB_BACKUP_FOLDER", p("chunk_back"))
		.env("MEDIA_SOCKET", format!("127.0.0.1:{}", ports.media))
		.env("MEDIA_DB_PATH", p("media.db.json"))
		.env("MEDIA_CACHE_PATH", p("media.cache.json"))
		.env("MEDIA_DB_BACKUP_FOLDER", p("media_back"))
		.env("MEDIA_MEDIA_FOLDER", p("media"))
		.env("MEDIA_CACHE_FOLDER", p("media_cache"))
		.env("TAVLA_SOCKET", format!("127.0.0.1:{}", ports.tavla))
		.env("TAVLA_DATA_FOLDER", p("tavla"))
		.env("VREJI_SOCKET", format!("127.0.0.1:{}", ports.vreji))
		.env("TALEBOX_WEB_SOCKET", format!("127.0.0.1:{}", ports.web))
		.env("TALEBOX_WEB_DIST", p("dist"))
		.env("TALEBOX_FIRST_BOOT", "0")
		.env("RATE_LIMIT_FACTOR", "1000")
		.spawn()
		.expect("talebox to start");

	Node { child, dir, ports }
}

/// One HTTP/1.1 request, no client library: the point is that a socket
/// on that port answers, and every service is on its own.
fn request(port: u16, method: &str, path: &str, body: Option<&str>) -> (u16, String) {
	request_as(port, method, path, None, body)
}

/// [`request`], carrying a member's `auth` cookie.
fn request_as(
	port: u16,
	method: &str,
	path: &str,
	cookie: Option<&str>,
	body: Option<&str>,
) -> (u16, String) {
	let deadline = Instant::now() + Duration::from_secs(30);
	let mut stream = loop {
		match TcpStream::connect(("127.0.0.1", port)) {
			Ok(v) => break v,
			Err(err) if Instant::now() < deadline => {
				std::thread::sleep(Duration::from_millis(100));
				let _ = err;
			},
			Err(err) => panic!("nothing answered on {port}: {err}"),
		}
	};
	stream.set_read_timeout(Some(Duration::from_secs(30))).ok();

	let body = body.unwrap_or_default();
	let cookie = cookie
		.map(|v| format!("Cookie: auth={v}\r\n"))
		.unwrap_or_default();
	// `X-Real-IP` because the services take their client IP from it
	// (`common::client_ip::ClientIp`). nginx sets it
	// (`config/nginx/parts/slepau.part`); a request straight at a
	// service port has always had to say it itself, one binary or six.
	let req = format!(
		"{method} {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\
		X-Real-IP: 127.0.0.1\r\n{cookie}\
		Content-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
		body.len()
	);
	stream.write_all(req.as_bytes()).unwrap();
	stream.flush().unwrap();
	let mut out = Vec::new();
	stream.read_to_end(&mut out).ok();
	stream.shutdown(Shutdown::Both).ok();

	let text = String::from_utf8_lossy(&out).into_owned();
	let status = text
		.split_whitespace()
		.nth(1)
		.and_then(|v| v.parse().ok())
		.unwrap_or_else(|| panic!("{port} {path} answered garbage: {text:?}"));
	(status, text)
}

/// Waits until every listener answers, so the assertions below are about
/// behavior instead of about startup order.
fn wait_up(node: &Node) {
	for port in [
		node.ports.auth,
		node.ports.chunk,
		node.ports.media,
		node.ports.tavla,
		node.ports.vreji,
		node.ports.web,
	] {
		request(port, "GET", "/", None);
	}
}

#[test]
fn the_one_binary_carries_every_service_and_shuts_down_saving_and_sealing() {
	let mut node = boot("every_service");
	wait_up(&node);

	// ── one endpoint per carried service, each on its own port ─────────
	//
	// auth: the real thing. The first register on an empty DB bootstraps
	// the super admin, so this also proves auth's DB is being written.
	let (status, _) = request(
		node.ports.auth,
		"POST",
		"/register",
		Some(r#"{"user":"rubend","pass":"rdpmzxqwer"}"#),
	);
	assert_eq!(status, 200, "auth answers on its own port");

	// chunk: the public guest face, which needs no token
	let (status, _) = request(node.ports.chunk, "GET", "/page/babab-dabab", None);
	assert!(
		matches!(status, 200 | 404),
		"chunk's public page route answers ({status})"
	);
	// …and refuses what it always refused, on the same port
	let (status, _) = request(node.ports.chunk, "PUT", "/chunks", Some("{}"));
	assert_eq!(status, 403, "chunk still needs an account to write");

	// media: gated on a token, so a 403 is the router answering
	let (status, _) = request(node.ports.media, "GET", "/stats", None);
	assert_eq!(status, 403, "media answers on its own port");

	// tavla: chat is members-only, so a 403 is its router answering
	let (status, _) = request(
		node.ports.tavla,
		"POST",
		"/v1/chat/completions",
		Some(r#"{"messages":[]}"#),
	);
	assert_eq!(status, 403, "tavla answers on its own port");

	// vreji: the safety screen, gated on `status:read`
	let (status, _) = request(node.ports.vreji, "GET", "/safety", None);
	assert_eq!(status, 403, "vreji answers on its own port");

	// ── the front door: the dist, on the paths nginx used to serve ─────
	let (status, body) = request(node.ports.web, "GET", "/", None);
	assert_eq!(status, 200);
	assert!(body.contains("front door"), "/ is talebox's home.html");

	let (status, body) = request(node.ports.web, "GET", "/web/chunk/index.abc.js", None);
	assert_eq!(status, 200);
	assert!(body.contains("text/javascript"), "a module script's type");

	// The old member door bounces to the one member url, deep route and all
	let (status, body) = request(node.ports.web, "GET", "/chunk/app/babab-dabab", None);
	assert_eq!(status, 302, "/chunk/app… is the shell's now: {body}");
	assert!(
		body
			.to_lowercase()
			.contains("location: /app/chunk/babab-dabab"),
		"…deep route and all: {body}"
	);
	// The one member url: the shell answers, deep routes reload
	let (status, body) = request(node.ports.web, "GET", "/app/chunk/babab-dabab", None);
	assert_eq!(status, 200);
	assert!(
		body.contains("shell"),
		"deep routes reload the shell: {body}"
	);
	let (status, body) = request(node.ports.web, "GET", "/chunk/", None);
	assert!(body.contains("chunk home"), "and / is still the home page");
	assert_eq!(status, 200);

	// The tarak bug, pinned end to end: the front page links `/chunk`
	// (no slash), and the door must redirect it, not 404
	let (status, body) = request(node.ports.web, "GET", "/chunk", None);
	assert_eq!(status, 301, "/chunk redirects to its slash: {body}");
	assert!(
		body.to_lowercase().contains("location: /chunk/"),
		"…to /chunk/: {body}"
	);

	// vreji has no home page — its root bounces to the app
	let (status, body) = request(node.ports.web, "GET", "/vreji/", None);
	assert_eq!(status, 302, "/vreji/ is a root_redirect: {body}");
	assert!(
		body.to_lowercase().contains("location: /vreji/app"),
		"…to /vreji/app: {body}"
	);

	// ── the front door: the proxy half, no nginx anywhere ─────────────
	//
	// A write chunk refuses is proof the request crossed the door, got
	// its X-Real-IP stamped (chunk refuses a request without one), had
	// its prefix stripped, and was answered by chunk itself.
	let (status, _) = request(node.ports.web, "PUT", "/chunk/chunks", Some("{}"));
	assert_eq!(status, 403, "the door hands /chunk/* to chunk");

	// The guest face: /page/ proxied with nothing stripped
	let (status, _) = request(node.ports.web, "GET", "/page/babab-dabab", None);
	assert!(
		matches!(status, 200 | 404),
		"the door hands /page/* to chunk unchanged ({status})"
	);

	// …and media, gated on a token: a 403 is media's router answering
	let (status, _) = request(node.ports.web, "GET", "/media/stats", None);
	assert_eq!(status, 403, "the door hands /media/* to media");

	// …and tavla, the same way: prefix stripped, members-only refused
	let (status, _) = request(
		node.ports.web,
		"POST",
		"/tavla/v1/chat/completions",
		Some(r#"{"messages":[]}"#),
	);
	assert_eq!(status, 403, "the door hands /tavla/* to tavla");

	// The version the front door toasts, and the formats that ride heads
	let (status, body) = request(node.ports.web, "GET", "/version", None);
	assert_eq!(status, 200);
	assert!(body.contains("\"talebox\""), "{body}");
	assert!(body.contains("\"format\""), "format versions are visible");

	// ── one signal, every DB saved and sealed ──────────────────────────
	let pid = node.child.id();
	Command::new("kill")
		.arg(pid.to_string())
		.status()
		.expect("kill");
	let status = wait_for_exit(&mut node.child);
	assert!(status.success(), "a graceful shutdown exits cleanly");

	for name in ["auth", "chunk"] {
		assert!(
			node.dir.join(format!("{name}.db.json")).is_file(),
			"{name}'s DB was saved on the way out"
		);
	}
	// media's truth is its spine (M0b): every accepted write was already
	// committed, so there is nothing to save on the way out — the file's
	// existence and the marker inside it are the promise now
	assert!(
		node.dir.join("media/spine.redb").is_file(),
		"media's spine is on disk"
	);
	let pool = pool::Pool::open_at(
		node.dir.join("pool"),
		&node.dir.join("family.k"),
		&node.dir.join("node.k"),
	)
	.unwrap();
	// auth and chunk seal (media has no backup service yet, by design —
	// its originals are the pool's business, not its DB's). One pool,
	// distinct datasets: M3's collapse, checked.
	for dataset in ["auth", "chunk"] {
		let head = pool
			.latest_head(dataset)
			.unwrap()
			.unwrap_or_else(|| panic!("'{dataset}' was never sealed"));
		assert_eq!(head.head.dataset, dataset);
		assert!(
			head.head.seq >= 1,
			"'{dataset}' was sealed before exit, at seq {}",
			head.head.seq
		);
	}
}

/// E point 4, end to end from the one binary: *old code never loads a
/// snapshot from the future.*
///
/// `pool` refuses it (`PoolError::FromTheFuture`) and `common::init`
/// panics on that refusal rather than booting empty over the head. Both
/// are already tested where they live; what is untested until here is
/// that the **node binary** inherits it — a one-binary node that booted
/// empty would have its 2-hourly seal overwrite the newer snapshot within
/// the hour, and it would do it for every carried service at once.
#[test]
fn a_head_from_the_future_stops_the_whole_node() {
	use pool::{
		head::{HEAD_FORMAT, Head, MANIFEST_FORMAT, Manifest, NodeKey},
		now_secs,
	};

	let dir = TmpDir::new("future", "head");
	fs::create_dir_all(dir.join("vreji_db")).unwrap();
	let p = |name: &str| dir.join(name).to_string_lossy().into_owned();

	// A head this build's node key signs happily, naming a manifest from a
	// format it has never heard of — a snapshot from a newer talebox.
	let node = NodeKey::load_or_mint(&dir.join("node.k")).unwrap();
	let pool =
		pool::Pool::open_at(dir.join("pool"), &dir.join("family.k"), &dir.join("node.k"))
			.unwrap();
	let manifest = pool
		.put_sealed(
			&serde_json::to_vec(&Manifest {
				format: MANIFEST_FORMAT + 1,
				chunker: 1,
				len: 0,
				chunks: vec![],
			})
			.unwrap(),
		)
		.unwrap();
	pool
		.heads()
		.accept(&node.sign(Head {
			format: HEAD_FORMAT,
			dataset: "chunk".into(),
			manifest,
			seq: 1,
			secs: now_secs(),
			key_epoch: 0,
			applied: Default::default(),
		}))
		.unwrap();
	drop(pool);

	let kp = AsymmetricKeyPair::<V4>::generate().unwrap();
	fs::write(dir.join("public.k"), kp.public.as_bytes()).unwrap();
	fs::write(dir.join("secret.k"), kp.secret.as_bytes()).unwrap();

	// No chunk.db.json, so the pool head is what it would boot from
	let out = Command::new(env!("CARGO_BIN_EXE_talebox"))
		.env("K_PUBLIC", p("public.k"))
		.env("K_SECRET", p("secret.k"))
		.env("K_FAMILY", p("family.k"))
		.env("K_NODE", p("node.k"))
		.env("REVOKED_PATH", p("revoked.json"))
		.env("DEVICES_PATH", p("devices.json"))
		.env("DB_PATH_LOG", p("vreji_db"))
		.env("POOL_FOLDER", p("pool"))
		.env("TALEBOX_BINARY", p("talebox"))
		.env("TALEBOX_FIRST_BOOT", "0")
		.env("TALEBOX_WEB", "0")
		.env("AUTH_SOCKET", format!("127.0.0.1:{}", free_port()))
		.env("AUTH_DB_PATH", p("auth.db.json"))
		.env("AUTH_CACHE_PATH", p("auth.cache.json"))
		.env("AUTH_DB_BACKUP_FOLDER", p("auth_back"))
		.env("CHUNK_SOCKET", format!("127.0.0.1:{}", free_port()))
		.env("CHUNK_DB_PATH", p("chunk.db.json"))
		.env("CHUNK_CACHE_PATH", p("chunk.cache.json"))
		.env("CHUNK_DB_BACKUP_FOLDER", p("chunk_back"))
		.env("MEDIA_SOCKET", format!("127.0.0.1:{}", free_port()))
		.env("MEDIA_DB_PATH", p("media.db.json"))
		.env("MEDIA_CACHE_PATH", p("media.cache.json"))
		.env("MEDIA_DB_BACKUP_FOLDER", p("media_back"))
		.env("MEDIA_MEDIA_FOLDER", p("media"))
		.env("MEDIA_CACHE_FOLDER", p("media_cache"))
		.env("VREJI_SOCKET", format!("127.0.0.1:{}", free_port()))
		.output()
		.expect("talebox to run");

	assert!(!out.status.success(), "it must not come up");
	let text = String::from_utf8_lossy(&out.stderr);
	assert!(
		text.contains("sealed by a newer build"),
		"and it must say why: {text}"
	);
	assert!(
		!dir.join("chunk.db.json").exists(),
		"nothing was written over that head"
	);
}

/// The reference registry, across real service boundaries: a note's image
/// survives the gallery's delete with an answer naming the note, and
/// collects — record and bytes — once the note lets go. `docs/anchor.md`
/// M0d's gate: "delete-safety answers correctly on a note's image".
#[test]
fn a_notes_image_survives_the_gallery_and_collects_when_the_note_lets_go() {
	/// The first quoted value of `key` in a JSON body — enough of a parser
	/// for ids in bodies this test itself shaped.
	fn field(text: &str, key: &str) -> String {
		let at = text
			.find(&format!("\"{key}\":\""))
			.unwrap_or_else(|| panic!("no {key} in {text:?}"));
		let rest = &text[at + key.len() + 4..];
		rest[..rest.find('"').unwrap()].to_string()
	}

	let node = boot("registry");
	wait_up(&node);

	// A member. The first register on an empty box is the bootstrap.
	let (status, _) = request(
		node.ports.auth,
		"POST",
		"/register",
		Some(r#"{"user":"anna22","pass":"rdpmzxqwer"}"#),
	);
	assert_eq!(status, 200);
	let (status, text) = request(
		node.ports.auth,
		"POST",
		"/login",
		Some(r#"{"user":"anna22","pass":"rdpmzxqwer"}"#),
	);
	assert_eq!(status, 200, "{text}");
	let cookie = {
		let at = text.find("auth=").expect("a Set-Cookie with the token");
		let rest = &text[at + 5..];
		rest[..rest.find(';').unwrap()].to_string()
	};
	let cookie = Some(cookie.as_str());

	// Her photo, and a note that shows it
	let (status, text) = request_as(
		node.ports.media,
		"POST",
		"/media",
		cookie,
		Some("some image bytes"),
	);
	assert_eq!(status, 200, "{text}");
	let media_id = field(&text, "id");
	// Originals are content-addressed (M0a): the record carries the full
	// blake3 and the bytes live in the fanout store under it
	let b3 = field(&text, "b3");
	let blob = node
		.dir
		.join("media")
		.join("blobs")
		.join(&b3[0..2])
		.join(&b3[2..4])
		.join(&b3);
	assert!(blob.is_file(), "the original landed in the blob store");
	let (status, text) = request_as(
		node.ports.chunk,
		"PUT",
		"/chunks",
		cookie,
		Some(&format!(r##"{{"value":"# Trip\n(image/{media_id})"}}"##)),
	);
	assert_eq!(status, 200, "{text}");

	// chunk states the reference (debounced); media's registry learns it
	let deadline = Instant::now() + Duration::from_secs(30);
	let refs = loop {
		let (status, text) = request_as(
			node.ports.media,
			"GET",
			&format!("/{media_id}/refs"),
			cookie,
			None,
		);
		if status == 200 && text.contains("chunk") {
			break text;
		}
		assert!(
			Instant::now() < deadline,
			"media never learned the note's reference ({status}): {text}"
		);
		std::thread::sleep(Duration::from_millis(250));
	};
	let note_id = field(refs.split("chunk").nth(1).unwrap_or(&refs), "id");

	// Delete from the gallery: ownership goes, the bytes stay, and the
	// answer names the note — delete-safety, across two services
	let (status, text) = request_as(
		node.ports.media,
		"DELETE",
		&format!("/media/{media_id}"),
		cookie,
		None,
	);
	assert_eq!(status, 200, "{text}");
	assert!(
		text.contains("\"removed\":false"),
		"kept, not removed: {text}"
	);
	assert!(
		text.contains("\"service\":\"chunk\"") && text.contains(&note_id),
		"the survival is explained: {text}"
	);
	assert!(blob.is_file(), "the note still shows these bytes");

	// The note lets go; the registry was the last root, so the record and
	// the bytes collect
	let (status, text) = request_as(
		node.ports.chunk,
		"DELETE",
		"/chunks",
		cookie,
		Some(&format!(r#"["{note_id}"]"#)),
	);
	assert_eq!(status, 200, "{text}");
	let deadline = Instant::now() + Duration::from_secs(30);
	loop {
		// While the record lives (unowned, claimed) this reads `AuthError`;
		// once collected, `NotFound`. Both arrive as 403 — `DbError` renders
		// every refusal that way — so the body is the distinguisher.
		let (status, text) = request_as(
			node.ports.media,
			"GET",
			&format!("/{media_id}/refs"),
			cookie,
			None,
		);
		if status == 404 || text.contains("NotFound") {
			break;
		}
		assert!(
			Instant::now() < deadline,
			"the orphaned record never collected ({status}): {text}"
		);
		std::thread::sleep(Duration::from_millis(250));
	}
	assert!(!blob.exists(), "the bytes collected with the record");
}

fn wait_for_exit(child: &mut Child) -> std::process::ExitStatus {
	let deadline = Instant::now() + Duration::from_secs(30);
	loop {
		match child.try_wait().unwrap() {
			Some(status) => return status,
			None if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(100)),
			None => panic!("talebox didn't shut down in 30s"),
		}
	}
}

#[test]
fn a_missing_prefix_is_a_refusal_not_a_shared_db() {
	// One DB_PATH for every service is the failure mode of one env, and
	// it is silent unless something looks for it. `check_collisions`
	// looks; the binary refuses to boot on it.
	let dir = TmpDir::new("clash", "db_path");

	let out = Command::new(env!("CARGO_BIN_EXE_talebox"))
		.env("DB_PATH", dir.join("everyones.db.json"))
		.env("CACHE_PATH", dir.join("everyones.cache.json"))
		.env("DB_PATH_LOG", dir.join("vreji_db"))
		.env("POOL_FOLDER", dir.join("pool"))
		.env("TALEBOX_BINARY", dir.join("talebox"))
		.env("TALEBOX_FIRST_BOOT", "0")
		.env("K_PUBLIC", dir.join("public.k"))
		.env("K_SECRET", dir.join("secret.k"))
		.output()
		.expect("talebox to run");

	assert!(!out.status.success(), "it must not boot");
	let text = String::from_utf8_lossy(&out.stderr);
	assert!(
		text.contains("would both use DB_PATH"),
		"and it must say which name and which two services: {text}"
	);
}
