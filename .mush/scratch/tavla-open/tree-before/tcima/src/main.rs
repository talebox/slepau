//! The clap surface over [`tcima`] — parse a forecast, start the shim,
//! open the control door, wait.

use std::net::SocketAddr;

use clap::Parser;
use tcima::{Config, Error, LinkConfig, Shim, router};

#[derive(Parser)]
#[command(
	name = "tcima",
	about = "network weather: a TCP shim that degrades links on purpose",
	long_about = "A userspace TCP proxy between a client and a door. Each link's \
weather (latency, jitter, loss, caps, silence, refusal, flapping) is set per \
direction at start and changed live over the loopback control API:\n\n  \
GET  /links\n  POST /link/{name}  {\"both\": \"storm\"}\n\nProfiles: clear, rain, \
storm, silent, refuse, flap — or explicit fields."
)]
struct Args {
	/// Forecast file: [links.<name>] tables with listen/upstream and
	/// optional starting weather.
	#[arg(long, value_name = "file.toml")]
	config: Option<String>,
	/// One link without a file: name=listen,upstream (repeatable).
	#[arg(long, value_name = "name=listen,upstream")]
	link: Vec<String>,
	/// Loopback control port (overrides the file; default 7710).
	#[arg(long)]
	control: Option<u16>,
}

#[tokio::main]
async fn main() -> Result<(), Error> {
	env_logger::builder().format_timestamp_millis().init();
	let args = Args::parse();
	let mut conf: Config = match &args.config {
		Some(path) => toml::from_str(&std::fs::read_to_string(path)?)?,
		None => Config::default(),
	};
	for spec in &args.link {
		let (name, rest) = spec
			.split_once('=')
			.ok_or_else(|| format!("--link wants name=listen,upstream, got '{spec}'"))?;
		let (listen, upstream) = rest
			.split_once(',')
			.ok_or_else(|| format!("--link wants name=listen,upstream, got '{spec}'"))?;
		conf.links.insert(name.into(), LinkConfig {
			listen: listen.into(),
			upstream: upstream.into(),
			to_upstream: None,
			to_client: None,
		});
	}
	if conf.links.is_empty() {
		return Err("no links: give a --config file or at least one --link".into());
	}
	let control = args.control.or(conf.control).unwrap_or(7710);
	let shim = Shim::start(conf.links).await?;
	let addr = SocketAddr::from(([127, 0, 0, 1], control));
	let listener = tokio::net::TcpListener::bind(addr).await?;
	log::info!("control door on {addr}");
	axum::serve(listener, router(shim)).await?;
	Ok(())
}
