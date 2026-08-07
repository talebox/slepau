//! The device leg of the tunnel: `:7000` on the server, and the client that
//! dials it from the device.
//!
//! Both ends go through [`crate::tls`] before a byte of the handshake line is
//! read, so on a federated box everything below this line is already inside
//! TLS keyed by doc-enrolled node keys.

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
	secret,
	tls::Tls,
	DeviceId, Result, DEVICE_CONNECTIONS, LOCAL_ADDR, PENDING_CONNECTIONS,
};

pub async fn accept_device_connections(
	addr: &str,
	tls: Arc<Tls>,
	shutdown: tokio::sync::watch::Receiver<()>,
) -> Result<()> {
	serve_device_connections(TcpListener::bind(addr).await?, tls, shutdown).await
}

/// The loop, over a listener somebody else bound — which is how a test can
/// take port 0 and still know where to dial.
pub async fn serve_device_connections(
	listener: TcpListener,
	tls: Arc<Tls>,
	mut shutdown: tokio::sync::watch::Receiver<()>,
) -> Result<()> {
	loop {
		select! {
			r = listener.accept() => {
				let (socket, peer) = r?;
				let shutdown = shutdown.clone();
				let tls = tls.clone();
				tokio::spawn(async move {
					if let Err(e) = handle_device_connection(socket, peer, tls, shutdown).await {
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
	socket: TcpStream,
	peer: SocketAddr,
	tls: Arc<Tls>,
	mut shutdown: tokio::sync::watch::Receiver<()>,
) -> Result<()> {
	// The TLS handshake is inside the deadline with the line read: a peer that
	// starts one and then stalls would otherwise park a task with no bound,
	// which is the same hole the line read's timeout closed.
	let (socket, line) = timeout(HANDSHAKE_TIMEOUT, async {
		let mut socket = tls.accept(socket).await?;
		let line = read_handshake_line(&mut socket).await?;
		Ok::<_, Error>((socket, line))
	})
	.await
	.map_err(|_| Error::HandshakeTimeout)??;

	match parse_handshake(&line, secret()?)? {
		Handshake::Device(device_id) => {
			// Lower socket keepalive timings, just in case of network down
			// or power supply issues.
			{
				let socket = socket2::SockRef::from(socket.tcp());
				socket.set_tcp_keepalive(
					&TcpKeepalive::new()
						.with_time(Duration::from_secs(60))
						.with_interval(Duration::from_secs(1))
						.with_retries(3),
				)?;
			}

			// Client handlers only ever write, so the map holds the write half
			// and this task keeps the read half — no lock, no polling. A TLS
			// stream has one shared state, so this is `io::split` rather than
			// `TcpStream::into_split`; the control channel carries one short
			// line per session, so the split's internal lock is never hot.
			let wrapped = socket.is_tls();
			let (mut read_half, write_half) = io::split(socket);
			let device_conn = Arc::new(RwLock::new(write_half));

			// Store the device connection
			{
				let mut devices = DEVICE_CONNECTIONS.write().await;
				devices.insert(device_id, device_conn.clone());
				let how = if wrapped { "TLS" } else { "plaintext" };
				info!("Device connected: {device_id} ({peer}, {how})");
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
			// Handing over the leg is safe: the handshake read stopped at the
			// newline, so no client bytes were swallowed — and under TLS the
			// record layer's buffered plaintext travels with the stream.
			let _ = tx.send(socket);
			trace!("Session connected: {session_id}");
		},
	}

	Ok(())
}

pub async fn run_device_client(
	server_addr: &str,
	device_id: DeviceId,
	tls: Arc<Tls>,
	mut shutdown: tokio::sync::watch::Receiver<()>,
) -> Result<()> {
	// Connect to the server (control channel)
	let control_stream = TcpStream::connect(server_addr)
		.await
		.map_err(Error::ServerConnection)?;
	let mut control_stream = tls.connect(control_stream).await?;

	// Register with our id and the shared secret
	let register_message = format!("DEVICE {device_id} {}\n", secret()?);
	control_stream
		.write_all(register_message.as_bytes())
		.await?;
	control_stream.flush().await?;
	info!("Registered {}", tls.describe());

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
							let session_stream = TcpStream::connect(server_addr)
								.await
								.map_err(Error::ServerConnection)?;
							let mut session_stream = tls.connect(session_stream).await?;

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
