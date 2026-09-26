//! **tcima** (Lojban: weather) — a userspace TCP shim that degrades links
//! on purpose, so a lane can make a door "up but bad" instead of only
//! "up or refused". Instrument 2 of docs/net_testing.md: real TCP in front
//! of a real nginx door, no sudo, no netem.
//!
//! The machinery lives here so tests can drive it in-process; `main.rs` is
//! only the clap surface. Weather is per direction (`to_upstream` is the
//! client's bytes, `to_client` the upstream's) and reaches *live*
//! connections through `tokio::sync::watch` — a lane flips a link to
//! `silent` mid-session and the stall lands.
//!
//! Stdout carries exactly one JSON line per state change (one per link at
//! boot), so a lane's log reads like the weather report it is. Everything
//! else goes to stderr.

use std::{
	collections::BTreeMap,
	net::SocketAddr,
	sync::{
		Arc, OnceLock,
		atomic::{AtomicU64, AtomicUsize, Ordering::Relaxed},
	},
	time::{Duration, Instant},
};

use axum::{
	Json, Router,
	extract::{Path, State, rejection::JsonRejection},
	http::StatusCode,
	response::{IntoResponse, Response},
	routing::{get, post},
};
use log::{debug, info, warn};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::{
	io::{AsyncReadExt, AsyncWriteExt},
	net::{
		TcpListener, TcpSocket, TcpStream,
		tcp::{OwnedReadHalf, OwnedWriteHalf},
	},
	sync::{broadcast, watch},
	time::sleep,
};

pub type Error = Box<dyn std::error::Error + Send + Sync>;

// ── the vocabulary ──────────────────────────────────────────────────────

/// One direction's weather. Every field is optional in the explicit form;
/// the named profiles are just presets of these.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Weather {
	#[serde(skip_serializing_if = "zero_u64")]
	pub latency_ms: u64,
	#[serde(skip_serializing_if = "zero_u64")]
	pub jitter_ms: u64,
	/// Chance a chunk is "lost" — charged as delay, see [`pump`].
	#[serde(skip_serializing_if = "zero_f64")]
	pub loss: f64,
	#[serde(skip_serializing_if = "zero_u64")]
	pub rate_kbps: u64,
	/// Accepts and reads, delivers nothing, never closes.
	#[serde(skip_serializing_if = "is_false")]
	pub silent: bool,
	/// Link-level really: the listener closes, live connections are cut.
	#[serde(skip_serializing_if = "is_false")]
	pub refuse: bool,
	/// Alternate clear/silent, half the period each.
	#[serde(skip_serializing_if = "zero_u64")]
	pub flap_period_ms: u64,
	/// Connection-scoped: kill the connection once this many bytes crossed.
	#[serde(skip_serializing_if = "zero_u64")]
	pub reset_after_bytes: u64,
	/// Connection-scoped: deliver this many bytes, then go silent forever.
	#[serde(skip_serializing_if = "zero_u64")]
	pub stall_after_bytes: u64,
}

fn zero_u64(v: &u64) -> bool { *v == 0 }
fn zero_f64(v: &f64) -> bool { *v == 0.0 }
fn is_false(v: &bool) -> bool { !*v }

pub const PROFILES: &[&str] = &["clear", "rain", "storm", "silent", "refuse", "flap"];

impl Weather {
	/// The named profiles — the shared vocabulary of docs/net_testing.md.
	pub fn named(name: &str) -> Option<Weather> {
		let w = Weather::default();
		Some(match name {
			"clear" => w,
			"rain" => Weather {
				latency_ms: 40,
				jitter_ms: 10,
				loss: 0.01,
				..w
			},
			"storm" => Weather {
				latency_ms: 300,
				jitter_ms: 100,
				loss: 0.05,
				..w
			},
			"silent" => Weather { silent: true, ..w },
			"refuse" => Weather { refuse: true, ..w },
			"flap" => Weather {
				flap_period_ms: 15_000,
				..w
			},
			_ => return None,
		})
	}

	/// The profile this weather spells, if it spells one exactly.
	pub fn profile(&self) -> Option<&'static str> {
		PROFILES
			.iter()
			.find(|n| Self::named(n).as_ref() == Some(self))
			.copied()
	}

	/// Render: the profile name when it is one, the explicit fields otherwise.
	pub fn value(&self) -> Value {
		match self.profile() {
			Some(n) => Value::String(n.into()),
			None => serde_json::to_value(self).expect("weather is plain data"),
		}
	}
}

/// A weather as written: a profile name, or the explicit fields.
#[derive(Clone, Debug, Deserialize)]
#[serde(untagged)]
pub enum WeatherSpec {
	Name(String),
	Fields(Weather),
}

impl WeatherSpec {
	pub fn resolve(&self) -> Result<Weather, String> {
		match self {
			WeatherSpec::Name(n) => {
				Weather::named(n).ok_or_else(|| format!("unknown profile '{n}'"))
			},
			WeatherSpec::Fields(w) => Ok(w.clone()),
		}
	}
}

// ── config ──────────────────────────────────────────────────────────────

/// The config file: a control port and any number of links.
#[derive(Debug, Default, Deserialize)]
pub struct Config {
	pub control: Option<u16>,
	#[serde(default)]
	pub links: BTreeMap<String, LinkConfig>,
}

/// One link: listen here, forward there, starting weather optional.
#[derive(Clone, Debug, Deserialize)]
pub struct LinkConfig {
	pub listen: String,
	pub upstream: String,
	#[serde(default)]
	pub to_upstream: Option<WeatherSpec>,
	#[serde(default)]
	pub to_client: Option<WeatherSpec>,
}

// ── the shim ────────────────────────────────────────────────────────────

/// One weathered link, live.
struct LinkState {
	name: String,
	/// The address actually bound — matters when the config said port 0.
	listen: SocketAddr,
	upstream: String,
	to_upstream: watch::Sender<Weather>,
	to_client: watch::Sender<Weather>,
	connections: AtomicUsize,
	/// Cuts every live connection — `refuse` rides this.
	kill: broadcast::Sender<()>,
	seed: AtomicU64,
}

pub struct Shim {
	links: BTreeMap<String, Arc<LinkState>>,
}

/// A `POST /link/{name}` body: any subset. `both` sets both directions,
/// then the specific fields win.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Patch {
	pub to_upstream: Option<WeatherSpec>,
	pub to_client: Option<WeatherSpec>,
	pub both: Option<WeatherSpec>,
}

#[derive(Debug)]
pub enum SetError {
	NoSuchLink,
	BadWeather(String),
}

impl Shim {
	/// Bind every link and start weathering. Prints one weather line per
	/// link, so the log opens with the forecast.
	pub async fn start(links: BTreeMap<String, LinkConfig>) -> Result<Arc<Shim>, Error> {
		let mut map = BTreeMap::new();
		for (name, conf) in links {
			let to_up = match &conf.to_upstream {
				Some(s) => s.resolve()?,
				None => Weather::default(),
			};
			let to_cl = match &conf.to_client {
				Some(s) => s.resolve()?,
				None => Weather::default(),
			};
			let listen: SocketAddr = conf
				.listen
				.parse()
				.map_err(|e| format!("link {name}: bad listen '{}': {e}", conf.listen))?;
			// Bound even when born refusing — the real port is learned here;
			// the accept loop closes the door again at once.
			let listener = bind_reuse(listen)?;
			let state = Arc::new(LinkState {
				name: name.clone(),
				listen: listener.local_addr()?,
				upstream: conf.upstream,
				to_upstream: watch::Sender::new(to_up),
				to_client: watch::Sender::new(to_cl),
				connections: AtomicUsize::new(0),
				kill: broadcast::channel(4).0,
				seed: AtomicU64::new(0),
			});
			report(&state);
			tokio::spawn(accept_loop(state.clone(), Some(listener)));
			map.insert(name, state);
		}
		Ok(Arc::new(Shim { links: map }))
	}

	/// Apply a patch. Live connections feel it immediately — the pumps
	/// watch their weather.
	pub fn set(&self, name: &str, patch: &Patch) -> Result<Value, SetError> {
		let link = self.links.get(name).ok_or(SetError::NoSuchLink)?;
		let resolve = |s: &Option<WeatherSpec>| -> Result<Option<Weather>, SetError> {
			s.as_ref()
				.map(|s| s.resolve())
				.transpose()
				.map_err(SetError::BadWeather)
		};
		let both = resolve(&patch.both)?;
		let up = resolve(&patch.to_upstream)?.or_else(|| both.clone());
		let cl = resolve(&patch.to_client)?.or(both);
		let mut changed = false;
		if let Some(w) = up {
			changed |= link.to_upstream.send_replace(w.clone()) != w;
		}
		if let Some(w) = cl {
			changed |= link.to_client.send_replace(w.clone()) != w;
		}
		if changed {
			report(link);
		}
		Ok(link_value(link))
	}

	/// Every link, rendered the way `GET /links` replies.
	pub fn links_value(&self) -> Value {
		Value::Object(
			self
				.links
				.iter()
				.map(|(n, l)| (n.clone(), link_value(l)))
				.collect(),
		)
	}

	/// The address a link actually listens on — for tests that bind port 0.
	pub fn addr(&self, name: &str) -> Option<SocketAddr> {
		self.links.get(name).map(|l| l.listen)
	}
}

fn link_value(l: &LinkState) -> Value {
	json!({
		"listen": l.listen.to_string(),
		"upstream": l.upstream,
		"to_upstream": l.to_upstream.borrow().value(),
		"to_client": l.to_client.borrow().value(),
		"connections": l.connections.load(Relaxed),
	})
}

/// The weather report: one JSON line on stdout per state change —
/// nothing else prints there.
fn report(l: &LinkState) {
	println!(
		"{}",
		json!({
			"link": l.name,
			"to_upstream": l.to_upstream.borrow().value(),
			"to_client": l.to_client.borrow().value(),
		})
	);
}

/// Bind with SO_REUSEADDR, so listening again after `refuse` doesn't trip
/// over connections still in TIME_WAIT on the same port.
fn bind_reuse(addr: SocketAddr) -> std::io::Result<TcpListener> {
	let sock = if addr.is_ipv4() {
		TcpSocket::new_v4()?
	} else {
		TcpSocket::new_v6()?
	};
	sock.set_reuseaddr(true)?;
	sock.bind(addr)?;
	sock.listen(64)
}

/// One task per link: accepts while the weather allows it, closes the door
/// entirely under `refuse`, listens again when the sky changes.
async fn accept_loop(link: Arc<LinkState>, mut listener: Option<TcpListener>) {
	let mut to_up = link.to_upstream.subscribe();
	let mut to_cl = link.to_client.subscribe();
	info!("{}: {} -> {}", link.name, link.listen, link.upstream);
	loop {
		// refuse in either direction closes the whole door — it is really
		// about the listener, whichever field it arrived in.
		let up_refuses = to_up.borrow_and_update().refuse;
		let cl_refuses = to_cl.borrow_and_update().refuse;
		if up_refuses || cl_refuses {
			if listener.take().is_some() {
				let _ = link.kill.send(());
				info!(
					"{}: refusing — door closed, live connections cut",
					link.name
				);
			}
			tokio::select! {
				_ = to_up.changed() => {},
				_ = to_cl.changed() => {},
			}
			continue;
		}
		if listener.is_none() {
			match bind_reuse(link.listen) {
				Ok(l) => {
					info!("{}: listening again on {}", link.name, link.listen);
					listener = Some(l);
				},
				Err(e) => {
					warn!("{}: can't listen on {}: {e}", link.name, link.listen);
					sleep(Duration::from_millis(250)).await;
					continue;
				},
			}
		}
		tokio::select! {
			r = listener.as_ref().unwrap().accept() => match r {
				Ok((client, _)) => {
					// subscribe before spawning, so a kill sent a beat later
					// still reaches this connection
					let kill = link.kill.subscribe();
					let seed = link.seed.fetch_add(1, Relaxed);
					tokio::spawn(connection(link.clone(), client, kill, seed));
				}
				Err(e) => {
					warn!("{}: accept failed: {e}", link.name);
					sleep(Duration::from_millis(100)).await;
				}
			},
			_ = to_up.changed() => {},
			_ = to_cl.changed() => {},
		}
	}
}

struct Gauge(Arc<LinkState>);

impl Drop for Gauge {
	fn drop(&mut self) { self.0.connections.fetch_sub(1, Relaxed); }
}

/// One accepted client: dial upstream, then one pump per direction. The
/// link-level `kill` cuts both at once; a pump's `reset_after_bytes` does
/// the same through the connection-scoped `die`.
async fn connection(
	link: Arc<LinkState>,
	client: TcpStream,
	mut kill: broadcast::Receiver<()>,
	seed: u64,
) {
	link.connections.fetch_add(1, Relaxed);
	let _open = Gauge(link.clone());
	let upstream = match TcpStream::connect(&link.upstream).await {
		Ok(s) => s,
		Err(e) => {
			debug!("{}: upstream {} unreachable: {e}", link.name, link.upstream);
			return;
		},
	};
	let (cr, cw) = client.into_split();
	let (ur, uw) = upstream.into_split();
	let (die, _) = broadcast::channel(4);
	let mut rng = Rng::new(seed);
	let a = tokio::spawn(pump(
		cr,
		uw,
		link.to_upstream.subscribe(),
		die.clone(),
		rng.next(),
	));
	let b = tokio::spawn(pump(
		ur,
		cw,
		link.to_client.subscribe(),
		die.clone(),
		rng.next(),
	));
	let (ah, bh) = (a.abort_handle(), b.abort_handle());
	tokio::select! {
		_ = kill.recv() => {
			ah.abort();
			bh.abort();
		}
		_ = async move { let _ = tokio::join!(a, b); } => {}
	}
}

/// How much we move per read — the "chunk" that loss and the
/// connection-scoped faults are charged at.
const CHUNK: usize = 16 * 1024;

/// One direction of one connection. Reads a chunk, consults the weather,
/// and delivers it late, paced, clipped — or not at all.
async fn pump(
	mut rx: OwnedReadHalf,
	mut tx: OwnedWriteHalf,
	mut weather: watch::Receiver<Weather>,
	die: broadcast::Sender<()>,
	seed: u64,
) {
	let mut die_rx = die.subscribe();
	let mut rng = Rng::new(seed);
	let mut buf = vec![0u8; CHUNK];
	// bytes delivered in this direction, for the connection-scoped faults
	let mut crossed: u64 = 0;
	let mut stalled = false;
	let mut eof = false;
	loop {
		let w = weather.borrow_and_update().clone();
		if stalled || w.silent || flap_silent(&w) {
			// the half-open router: keep reading, deliver nothing, never
			// close — what arrives here vanishes
			tokio::select! {
				r = rx.read(&mut buf), if !eof => match r {
					Ok(0) => eof = true,
					Ok(_) => {}
					Err(_) => return,
				},
				r = weather.changed() => if r.is_err() { return },
				_ = flap_flip(&w) => {},
				_ = die_rx.recv() => return,
			}
			continue;
		}
		if eof {
			// the source hung up while we were quiet; pass the close on now
			let _ = tx.shutdown().await;
			return;
		}
		let read = tokio::select! {
			r = rx.read(&mut buf) => r,
			r = weather.changed() => {
				if r.is_err() { return; }
				continue;
			}
			_ = flap_flip(&w) => continue,
			_ = die_rx.recv() => return,
		};
		let mut n = match read {
			Ok(0) => {
				let _ = tx.shutdown().await;
				return;
			},
			Ok(n) => n as u64,
			Err(_) => return,
		};
		// connection-scoped faults clip the chunk at their boundary
		let mut reset = false;
		if w.reset_after_bytes > 0 {
			n = n.min(w.reset_after_bytes.saturating_sub(crossed));
			reset = crossed + n >= w.reset_after_bytes;
		}
		if w.stall_after_bytes > 0 && crossed + n >= w.stall_after_bytes {
			n = w.stall_after_bytes.saturating_sub(crossed);
			stalled = true;
		}
		let mut wait = jittered(w.latency_ms, w.jitter_ms, &mut rng);
		// loss at byte-chunk granularity, simulated as delay: this is TCP,
		// so a "lost" chunk is really a stall + retransmit — charge it
		// ~200 ms + 2x the latency and deliver late
		if w.loss > 0.0 && rng.chance(w.loss) {
			wait += 200 + 2 * w.latency_ms;
		}
		// serialization time at the cap, in ms
		if let Some(ms) = (n * 8).checked_div(w.rate_kbps) {
			wait += ms;
		}
		if nap(wait, &mut die_rx).await {
			return;
		}
		if n > 0 && tx.write_all(&buf[..n as usize]).await.is_err() {
			return;
		}
		crossed += n;
		if reset {
			// the wire yanked mid-word: the whole connection goes with it
			let _ = die.send(());
			return;
		}
	}
}

/// Sleep that a dying connection may interrupt. True means die.
async fn nap(ms: u64, die: &mut broadcast::Receiver<()>) -> bool {
	if ms == 0 {
		return false;
	}
	tokio::select! {
		_ = sleep(Duration::from_millis(ms)) => false,
		_ = die.recv() => true,
	}
}

fn jittered(latency: u64, jitter: u64, rng: &mut Rng) -> u64 {
	if jitter == 0 {
		return latency;
	}
	let j = rng.below(2 * jitter + 1) as i64 - jitter as i64;
	(latency as i64 + j).max(0) as u64
}

/// Flap phases read one shared clock, so every connection on a flapping
/// link flips together — as the wifi at the edge of the yard would.
fn epoch() -> Instant {
	static EPOCH: OnceLock<Instant> = OnceLock::new();
	*EPOCH.get_or_init(Instant::now)
}

fn flap_half(w: &Weather) -> u64 { (w.flap_period_ms / 2).max(1) }

/// Whether a flapping weather is in its silent half right now.
fn flap_silent(w: &Weather) -> bool {
	w.flap_period_ms > 0 && (epoch().elapsed().as_millis() as u64 / flap_half(w)) % 2 == 1
}

/// Sleeps until the flap flips phase; pends forever when not flapping.
async fn flap_flip(w: &Weather) {
	if w.flap_period_ms == 0 {
		return std::future::pending().await;
	}
	let half = flap_half(w);
	let gone = epoch().elapsed().as_millis() as u64 % half;
	sleep(Duration::from_millis(half - gone)).await;
}

// ── the control surface ─────────────────────────────────────────────────

/// Loopback HTTP. The shape is a contract — lanes call it from nu as
/// `http post http://127.0.0.1:7710/link/south_north {both: "storm"}`.
pub fn router(shim: Arc<Shim>) -> Router {
	Router::new()
		.route("/links", get(links_all))
		.route("/link/{name}", post(link_set))
		.with_state(shim)
}

async fn links_all(State(shim): State<Arc<Shim>>) -> Json<Value> {
	Json(shim.links_value())
}

async fn link_set(
	State(shim): State<Arc<Shim>>,
	Path(name): Path<String>,
	patch: Result<Json<Patch>, JsonRejection>,
) -> Response {
	let patch = match patch {
		Ok(Json(p)) => p,
		Err(e) => return (StatusCode::BAD_REQUEST, e.body_text()).into_response(),
	};
	match shim.set(&name, &patch) {
		Ok(v) => Json(v).into_response(),
		Err(SetError::NoSuchLink) => {
			(StatusCode::NOT_FOUND, format!("no link named '{name}'")).into_response()
		},
		Err(SetError::BadWeather(e)) => (StatusCode::BAD_REQUEST, e).into_response(),
	}
}

// ── rng ─────────────────────────────────────────────────────────────────

/// splitmix64 — a whole rng in a handful of lines, so jitter and loss
/// need no crate.
struct Rng(u64);

impl Rng {
	fn new(seed: u64) -> Self { Rng(seed ^ 0x9e3779b97f4a7c15) }

	fn next(&mut self) -> u64 {
		self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
		let mut z = self.0;
		z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
		z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
		z ^ (z >> 31)
	}

	/// Uniform in `0..n`.
	fn below(&mut self, n: u64) -> u64 { self.next() % n }

	/// True with probability `p`.
	fn chance(&mut self, p: f64) -> bool {
		((self.next() >> 11) as f64 / (1u64 << 53) as f64) < p
	}
}
