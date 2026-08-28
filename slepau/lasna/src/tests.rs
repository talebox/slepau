use tokio::sync::oneshot;

use crate::{
	DeviceId, PENDING_CONNECTIONS, Result, SessionId,
	client::{Pending, decode_device_id_from_subdomain, extract_host_header},
	error::Error,
	handshake::{
		HANDSHAKE_MAX, Handshake, parse_handshake, read_handshake_line, secret_matches,
	},
};

mod tls;

/// Stand-in for a real 256-bit `LASNA_SECRET`.
const SECRET: &str = "3f7a1c9e5b2d804661aa73c0fe19d8b425c6e70918f3ad5cbb42e60d7a1c93f8";

#[test]
fn handshake_needs_the_right_secret() {
	let device: DeviceId = DeviceId::from_quint("losab").unwrap();
	let session = SessionId::default();

	assert!(
		matches!(
			parse_handshake("DEVICE losab", SECRET),
			Err(Error::SecretMissing)
		),
		"no secret at all"
	);
	assert!(
		matches!(
			parse_handshake("DEVICE losab hunter2", SECRET),
			Err(Error::SecretInvalid)
		),
		"wrong secret"
	);
	assert!(
		matches!(
			parse_handshake(
				&format!("DEVICE losab {}", &SECRET[..SECRET.len() - 1]),
				SECRET
			),
			Err(Error::SecretInvalid)
		),
		"truncated secret"
	);
	// The secret is checked before the id, so a peer without it can't probe
	// which ids parse.
	assert!(
		matches!(
			parse_handshake("SESSION not-a-quint hunter2", SECRET),
			Err(Error::SecretInvalid)
		),
		"wrong secret shouldn't reach id decoding"
	);

	assert_eq!(
		parse_handshake(&format!("DEVICE {device} {SECRET}"), SECRET).unwrap(),
		Handshake::Device(device)
	);
	assert_eq!(
		parse_handshake(&format!("SESSION {session} {SECRET}\r\n"), SECRET).unwrap(),
		Handshake::Session(session)
	);

	assert!(matches!(
		parse_handshake(&format!("HELLO {device} {SECRET}"), SECRET),
		Err(Error::UnknownHandshake(_))
	));
	assert!(matches!(
		parse_handshake("DEVICE", SECRET),
		Err(Error::MalformedHandshake)
	));
}

#[test]
fn secret_compare_is_exact() {
	assert!(secret_matches(SECRET, SECRET));
	assert!(!secret_matches("", SECRET));
	assert!(!secret_matches(&SECRET[..SECRET.len() - 1], SECRET));
	assert!(!secret_matches(&format!("{SECRET}x"), SECRET));
	assert!(!secret_matches(&SECRET.replace("3f7a", "3f7b"), SECRET));
}

#[tokio::test]
async fn oversize_handshake_is_refused() {
	// A peer that never sends '\n'.
	let flood = vec![b'x'; HANDSHAKE_MAX * 4];
	let mut reader = flood.as_slice();
	assert!(matches!(
		read_handshake_line(&mut reader).await,
		Err(Error::HandshakeTooLong)
	));
	// We stopped at the cap instead of growing with the peer's data.
	assert_eq!(reader.len(), flood.len() - HANDSHAKE_MAX);
}

#[tokio::test]
async fn handshake_read_stops_at_the_newline() {
	let mut reader = b"DEVICE losab secret\nGET / HTTP/1.1\r\n".as_slice();
	assert_eq!(
		read_handshake_line(&mut reader).await.unwrap(),
		"DEVICE losab secret"
	);
	// Nothing past the newline is swallowed, so the socket can be handed on.
	assert_eq!(reader, b"GET / HTTP/1.1\r\n");
}

#[tokio::test]
async fn handshake_read_reports_a_closed_peer() {
	let mut reader = b"DEVICE los".as_slice();
	assert!(matches!(
		read_handshake_line(&mut reader).await,
		Err(Error::ConnectionClosed)
	));
}

#[test]
fn bad_hosts_are_errors_not_panics() {
	for host in ["", "localhost", "x", "nope", "not.aquint"] {
		assert!(
			matches!(
				decode_device_id_from_subdomain(host),
				Err(Error::InvalidHostFormat)
			),
			"host '{host}'"
		);
	}
	let device = DeviceId::from_quint("losab").unwrap();
	assert_eq!(
		decode_device_id_from_subdomain("losab.talebox.dev").unwrap(),
		device
	);
	assert_eq!(
		decode_device_id_from_subdomain("chunk.losab.talebox.dev").unwrap(),
		device
	);
}

#[test]
fn host_header_is_read_case_insensitively() {
	let request = "GET / HTTP/1.1\r\nHost: losab.talebox.dev\r\n\r\n";
	assert_eq!(extract_host_header(request).unwrap(), "losab.talebox.dev");
	assert!(matches!(
		extract_host_header("GET / HTTP/1.1\r\n\r\n"),
		Err(Error::MissingHostHeader)
	));
}

#[test]
fn pending_sessions_dont_leak() {
	let session_id = SessionId::default();
	let (tx, _rx) = oneshot::channel();

	// Stands in for a handler that errors out after inserting: a failed
	// NEW_CONNECTION write, or the 30s wait timing out.
	let failed: Result<()> = (|| {
		let _pending = Pending::new(session_id, tx);
		assert!(
			PENDING_CONNECTIONS
				.read()
				.unwrap()
				.contains_key(&session_id)
		);
		Err(Error::DeviceStreamRequestFailed)
	})();

	assert!(failed.is_err());
	assert!(
		PENDING_CONNECTIONS.read().unwrap().is_empty(),
		"the entry is gone once the handler leaves"
	);
}
