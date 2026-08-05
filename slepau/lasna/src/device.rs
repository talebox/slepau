//! The device leg of the tunnel: `:7000` on the server, and the client that
//! dials it from the device.

use std::{net::SocketAddr, sync::Arc, time::Duration};

use log::{error, info, trace, warn};
use socket2::TcpKeepalive;
use tokio::{
	io::{self, AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
	net::{TcpListener, TcpStream},
	select,
	sync::RwLock,
	time::timeout,
};

use crate::{
	error::Error,
	handshake::{parse_handshake, read_handshake_line, Handshake, HANDSHAKE_TIMEOUT},
	secret, DeviceId, Result, DEVICE_CONNECTIONS, LOCAL_ADDR, PENDING_CONNECTIONS,
};

pub async fn accept_device_connections(
	addr: &str,
	mut shutdown: tokio::sync::watch::Receiver<()>,
) -> Result<()> {
	let listener = TcpListener::bind(addr).await?;
	loop {
		select! {
			r = listener.accept() => {
				let (socket, peer) = r?;
				let shutdown = shutdown.clone();
				tokio::spawn(async move {
					if let Err(e) = handle_device_connection(socket, peer, shutdown).await {
						error!("Error handling device connection from {peer}: {e}");
					}
				});
			}
			_ = shutdown.changed() => {
				break Ok(());
			}
		}
	}
}

// Handle device connections (initial device connection or new connection for a session)
async fn handle_device_connection(
	mut socket: TcpStream,
	peer: SocketAddr,
	mut shutdown: tokio::sync::watch::Receiver<()>,
) -> Result<()> {
	// TODO(ch3): wrap this leg in TLS (rustls) keyed by doc-delivered node
	// keys. Until then LASNA_SECRET is the only authentication, and
	// WireGuard stays the documented stopgap for confidentiality.
	let line = timeout(HANDSHAKE_TIMEOUT, read_handshake_line(&mut socket))
		.await
		.map_err(|_| Error::HandshakeTimeout)??;

	match parse_handshake(&line, secret()?)? {
		Handshake::Device(device_id) => {
			// Lower socket keepalive timings, just in case of network down
			// or power supply issues.
			{
				let socket = socket2::SockRef::from(&socket);
				socket.set_tcp_keepalive(
					&TcpKeepalive::new()
						.with_time(Duration::from_secs(60))
						.with_interval(Duration::from_secs(1))
						.with_retries(3),
				)?;
			}

			// Client handlers only ever write, so the map holds the write half
			// and this task keeps the read half — no lock, no polling.
			let (mut read_half, write_half) = socket.into_split();
			let device_conn = Arc::new(RwLock::new(write_half));

			// Store the device connection
			{
				let mut devices = DEVICE_CONNECTIONS.write().await;
				devices.insert(device_id, device_conn.clone());
				info!("Device connected: {device_id} ({peer})");
			}

			// The device says nothing on the control channel, so a read that
			// ends is our disconnect signal.
			let mut buf = [0u8; 32];
			loop {
				select! {
					r = read_half.read(&mut buf) => match r {
						Ok(0) => break,
						Ok(n) => warn!("Device {device_id} sent {n} unexpected bytes"),
						Err(err) => {
							trace!("Device {device_id} read error: {err}");
							break;
						},
					},
					_ = shutdown.changed() => break,
				}
			}

			info!("Device disconnected: {device_id}");
			// Only clear the entry if it's still ours; a reconnect may have
			// replaced it while we were monitoring.
			let mut devices = DEVICE_CONNECTIONS.write().await;
			if devices
				.get(&device_id)
				.is_some_and(|v| Arc::ptr_eq(v, &device_conn))
			{
				devices.remove(&device_id);
			}
		},
		Handshake::Session(session_id) => {
			// Taken synchronously; nothing awaits while the map is locked.
			let tx = PENDING_CONNECTIONS.write().unwrap().remove(&session_id);
			let Some(tx) = tx else {
				return Err(Error::NoPendingSession(session_id));
			};
			// Handing over the bare socket is safe: the handshake read stopped
			// at the newline, so no client bytes were swallowed.
			let _ = tx.send(socket);
			trace!("Session connected: {session_id}");
		},
	}

	Ok(())
}

pub async fn run_device_client(
	server_addr: &str,
	device_id: DeviceId,
	mut shutdown: tokio::sync::watch::Receiver<()>,
) -> Result<()> {
	// Connect to the server (control channel)
	let mut control_stream = TcpStream::connect(server_addr)
		.await
		.map_err(Error::ServerConnection)?;

	// Register with our id and the shared secret
	let register_message = format!("DEVICE {device_id} {}\n", secret()?);
	control_stream
		.write_all(register_message.as_bytes())
		.await?;
	control_stream.flush().await?;
	info!("Registered");

	// Create a BufReader to read lines from the control stream
	let mut control_reader = BufReader::new(control_stream);

	loop {
		// Read messages from the server
		let mut message = String::new();
		select! {
			res = control_reader.read_line(&mut message) => {
				match res {
					Ok(0) => {
						// Server closed the connection
						return Err(Error::ConnectionClosed);
					}
					Ok(_) => {
						let message = message.trim_end();
						if message.starts_with("NEW_CONNECTION ") {
							// Extract the session ID
							let session_id = message.strip_prefix("NEW_CONNECTION ").unwrap().trim().to_string();

							// Open a new connection to the server for this session
							let mut session_stream = TcpStream::connect(server_addr)
								.await
								.map_err(Error::ServerConnection)?;

							// Claim the session, proving we're the registered device
							let session_message = format!("SESSION {session_id} {}\n", secret()?);
							session_stream.write_all(session_message.as_bytes()).await?;
							session_stream.flush().await?;
							trace!("Session {session_id}: Opened");

							// Connect to the local service (e.g., Nginx on port 80)
							let local_addr = LOCAL_ADDR.as_str();
							let mut local_stream = TcpStream::connect(local_addr)
								.await
								.map_err(Error::NginxConnection)?;

							// Forward data between the server and the local service
							// Spawn tasks to handle bidirectional copying
							tokio::spawn(async move {
								match io::copy_bidirectional(&mut local_stream, &mut session_stream).await {
									Ok((from_a, from_b)) => {
										trace!("Session {session_id} success: Sent {from_a} bytes; Received {from_b} bytes.")
									}
									Err(err) => {
										error!("Session {session_id} I/O error: {err}")
									}
								}
							});
						} else {
							return Err(Error::Other(format!(
								"Received unknown message on control channel: {}",
								message
							)));
						}
					}
					Err(e) => {
						return Err(Error::Other(format!(
							"Error reading from control connection: {}",
							e
						)));
					}
				}
			}
			_ = shutdown.changed() => {return Ok(());}
		}
	}
}
