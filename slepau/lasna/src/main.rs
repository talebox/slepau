// main.rs

use std::{collections::HashMap, env, str::FromStr, sync::Arc, time::Duration};

use client::accept_client_connections;
use common::{
	conf::Conf,
	proquint::Proquint,
	utils::{log_env, terminate_signal},
};
use device::{accept_device_connections, run_device_client};
use env_logger::Env;
use error::Error;
use lazy_static::lazy_static;
use log::{error, info, warn};
use tls::{Leg, Tls};
use tokio::{
	io::WriteHalf,
	sync::{RwLock, oneshot},
	time::sleep,
};

/// This slepau's name — the [`Conf::var`] prefix, so `LASNA_LOCAL_ADDR`
/// resolves before a bare `LOCAL_ADDR` does.
const SERVICE: &str = "lasna";

type DeviceId = Proquint<u16>;
type SessionId = Proquint<u32>;
/// Only the write half: the read half stays with the task watching for the
/// device to hang up (see `device::handle_device_connection`).
type DeviceConnection = Arc<RwLock<WriteHalf<Leg>>>;
/// A std lock, not tokio's, because `client::Pending` removes its entry from
/// `Drop`, which can't await. Nothing is awaited while it's held.
type PendingConnections =
	Arc<std::sync::RwLock<HashMap<SessionId, oneshot::Sender<Leg>>>>;
type Result<T> = std::result::Result<T, error::Error>;

lazy_static! {
	static ref DEVICE_CONNECTIONS: Arc<RwLock<HashMap<DeviceId, DeviceConnection>>> =
		Arc::new(RwLock::new(HashMap::new()));
	static ref PENDING_CONNECTIONS: PendingConnections = Default::default();
	/// What the device leg forwards to. Through [`Conf::var`], so a box
	/// that runs lasna beside anything else can say `LASNA_LOCAL_ADDR`
	/// rather than put a name this generic in the shared env.
	static ref LOCAL_ADDR: String = Conf::var(SERVICE, "LOCAL_ADDR")
		.unwrap_or_else(|| "127.0.0.1:80".into());
	/// Shared secret both tunnel ends put on their handshake lines.
	static ref LASNA_SECRET: Option<String> =
		env::var("LASNA_SECRET").ok().filter(|v| !v.is_empty());
}

mod client;
mod device;
mod error;
mod handshake;
mod server;
#[cfg(test)]
mod tests;
mod tls;

/// Without it neither leg can be authenticated, so both server and device
/// mode refuse to start (see `main`).
fn secret() -> Result<&'static str> { LASNA_SECRET.as_deref().ok_or(Error::SecretNotSet) }

/// Device mode needs an explicit id: a random one would register the device
/// under a subdomain nobody routes to.
fn device_id() -> Result<DeviceId> {
	let v = env::var("DEVICE_ID").map_err(|_| Error::MissingDeviceId)?;
	DeviceId::from_quint(&v).map_err(|_| Error::InvalidDeviceId(v))
}

/// What this process does, from `LASNA_MODE`.
enum Mode {
	/// Relay half: devices on `:7000`, clients on `:7001`, plus status API.
	Server,
	/// Device half: dials the relay at this address.
	Device(String),
	/// Nothing. The binary ships in images that don't tunnel.
	Idle,
}

impl FromStr for Mode {
	type Err = Error;
	fn from_str(v: &str) -> Result<Self> {
		match v.trim() {
			"server" => Ok(Self::Server),
			"" | "none" | "idle" => Ok(Self::Idle),
			v => {
				let host = v.strip_prefix("device:").unwrap_or_else(|| {
					warn!("LASNA_MODE='{v}' is the legacy form, prefer 'device:{v}'");
					v
				});
				if host.is_empty() {
					return Err(Error::InvalidMode(v.into()));
				}
				Ok(Self::Device(host.into()))
			},
		}
	}
}

/// Misconfiguration shouldn't degrade into an unauthenticated tunnel.
fn fatal(err: Error) -> ! {
	error!("{err}");
	std::process::exit(1);
}

#[tokio::main]
async fn main() {
	let env = Env::default()
		.filter_or("LOG_LEVEL", "info")
		.write_style_or("LOG_STYLE", "auto");

	env_logger::init_from_env(env);
	log_env();

	let lasna_mode = env::var("LASNA_MODE").unwrap_or("none".into());
	print!(
		"\
	Hi, I'm Lasna ☄️!\n\
    \n\
	I make a tunnel between the remote server and this device.\n\
	So you can access your device from the world wide web.\n\
	\n\
	Our current mode is '{lasna_mode}'.\n\
	\n\
	"
	);

	let mode = Mode::from_str(&lasna_mode).unwrap_or_else(|err| fatal(err));

	// Registered before any listener binds below: a signal between "the door
	// answers" and "the wait at the bottom runs" must shut down, not kill —
	// see `terminate_signal`.
	let terminate = terminate_signal();

	let (shutdown_tx, shutdown_rx) = tokio::sync::watch::channel(());

	let server = match mode {
		Mode::Server => {
			// Refuse to relay without a secret; an open ':7000' lets anyone
			// claim a device's subdomain or steal a pending session. TLS keyed
			// by the doc is the outer layer now, but the secret still says
			// which id an enrolled peer may claim.
			if let Err(err) = secret() {
				fatal(err);
			}
			let tls = Arc::new(Tls::from_env().unwrap_or_else(|err| fatal(err)));

			// Spawn the device/client connection handlers
			let device_addr = "0.0.0.0:7000"; // Port for devices to connect
			let client_addr = "0.0.0.0:7001"; // Port for clients to connect (Nginx will forward to this port)

			info!("Devices on {device_addr} {}", tls.describe());

			let shutdown_devices = shutdown_rx.clone();
			let shutdown_clients = shutdown_rx.clone();
			let devices = tokio::spawn(async move {
				if let Err(e) =
					accept_device_connections(device_addr, tls, shutdown_devices).await
				{
					error!("Error in device connection handler: {e}");
				}
			});

			let clients = tokio::spawn(async move {
				if let Err(e) = accept_client_connections(client_addr, shutdown_clients).await {
					error!("Error in client connection handler: {e}");
				}
			});

			// The status API goes through the shared `common::node` harness;
			// the raw-TCP accept loops ride along as its tasks, so `run` joins
			// them after the HTTP side has drained.
			let slepau = server::build(shutdown_rx.clone(), vec![devices, clients]).await;
			Some(tokio::spawn(slepau.run(shutdown_rx)))
		},
		Mode::Device(host) => {
			if let Err(err) = secret() {
				fatal(err);
			}
			let device_id = match device_id() {
				Ok(v) => v,
				Err(err) => fatal(err),
			};
			let mut tls = Arc::new(Tls::from_env().unwrap_or_else(|err| fatal(err)));
			let server_addr = format!("{host}:7000");
			info!("Device id: {device_id}");
			tokio::spawn(async move {
				while let Err(err) =
					run_device_client(&server_addr, device_id, tls.clone(), shutdown_rx.clone())
						.await
				{
					error!("{err}");
					println!("Error connecting; waiting 10s to retry...");
					sleep(Duration::from_secs(10)).await;
					// The join ceremony can hand this box its doc while lasna is
					// already running; wrapped-or-not was decided at boot, so
					// re-decide on the backoff instead of waiting for a restart.
					// `Tls::open` logs the upgrade itself. Never a downgrade.
					if let Some(upgraded) = tls.upgraded_from_env() {
						tls = Arc::new(upgraded);
					}
				}
				// OK means shutdown was called on client
			});
			None
		},
		Mode::Idle => None,
	};

	terminate.await;
	shutdown_tx.send(()).unwrap();
	info!("Sent shutdown signal");
	if let Some(server) = server {
		server.await.ok();
	}
}
