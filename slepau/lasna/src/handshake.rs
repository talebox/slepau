//! The first line a peer sends on `:7000`, and its authentication.
//!
//! Both kinds carry the shared secret:
//! - `DEVICE <device_id> <secret>` — registers a control channel.
//! - `SESSION <session_id> <secret>` — claims a client waiting on that id.

use std::time::Duration;

use tokio::io::{AsyncRead, AsyncReadExt};

use crate::{DeviceId, Result, SessionId, error::Error};

/// Bytes we read looking for the handshake's `\n` before giving up, so a
/// peer can't grow our buffer forever by never sending one.
pub const HANDSHAKE_MAX: usize = 256;
/// How long a peer gets to send its handshake line.
pub const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(10);

/// An authenticated handshake line.
#[derive(Debug, PartialEq, Eq)]
pub enum Handshake {
	Device(DeviceId),
	Session(SessionId),
}

/// Reads one `\n`-terminated line a byte at a time: capped at
/// `HANDSHAKE_MAX`, and nothing past the `\n` is consumed, so the socket can
/// be handed onward (a `BufReader` would silently eat pipelined bytes). One
/// syscall per byte is fine for a ≤256 byte line that is rare either place
/// it's read: the handshake on `:7000`, and the device's control channel,
/// where the server sends one short `NEW_CONNECTION` line per session and
/// gets the same cap.
pub async fn read_handshake_line<R: AsyncRead + Unpin>(reader: &mut R) -> Result<String> {
	let mut line = Vec::with_capacity(64);
	let mut byte = [0u8; 1];
	loop {
		if reader.read(&mut byte).await? == 0 {
			return Err(Error::ConnectionClosed);
		}
		if byte[0] == b'\n' {
			break;
		}
		line.push(byte[0]);
		if line.len() >= HANDSHAKE_MAX {
			return Err(Error::HandshakeTooLong);
		}
	}
	String::from_utf8(line).map_err(|_| Error::MalformedHandshake)
}

/// Verifies the shared secret before decoding the id, so a peer without the
/// secret can't probe which ids exist.
pub fn parse_handshake(line: &str, secret: &str) -> Result<Handshake> {
	let mut parts = line.trim().split_whitespace();
	let kind = parts.next().unwrap_or_default();
	if !matches!(kind, "DEVICE" | "SESSION") {
		return Err(Error::UnknownHandshake(kind.into()));
	}
	let Some(id) = parts.next() else {
		return Err(Error::MalformedHandshake);
	};
	let Some(given) = parts.next() else {
		return Err(Error::SecretMissing);
	};
	if !secret_matches(given, secret) {
		return Err(Error::SecretInvalid);
	}
	if kind == "DEVICE" {
		Ok(Handshake::Device(DeviceId::from_quint(id)?))
	} else {
		Ok(Handshake::Session(SessionId::from_quint(id)?))
	}
}

/// Compares every byte before deciding, so a wrong secret leaks no timing
/// hint about how much of it was right. Length isn't secret, contents are.
pub fn secret_matches(given: &str, expected: &str) -> bool {
	let (given, expected) = (given.as_bytes(), expected.as_bytes());
	let mut diff = u8::from(given.len() != expected.len());
	for i in 0..given.len().max(expected.len()) {
		diff |= given.get(i).copied().unwrap_or(0) ^ expected.get(i).copied().unwrap_or(0);
	}
	diff == 0
}
