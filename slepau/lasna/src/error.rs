use std::fmt;

use common::proquint::QuintError;

use crate::{handshake::HANDSHAKE_MAX, SessionId};

// Custom error type
#[derive(Debug)]
pub enum Error {
	Io(std::io::Error),
	NginxConnection(std::io::Error),
	ServerConnection(std::io::Error),
	MissingHostHeader,
	InvalidHostFormat,
	DeviceStreamRequestFailed,
	ConnectionClosed,
	Proquint(QuintError),
	InvalidMode(String),
	MissingDeviceId,
	InvalidDeviceId(String),
	/// No `LASNA_SECRET` in the environment; nothing can be authenticated.
	SecretNotSet,
	SecretMissing,
	SecretInvalid,
	MalformedHandshake,
	UnknownHandshake(String),
	HandshakeTooLong,
	HandshakeTimeout,
	NoPendingSession(SessionId),
	Other(String),
}

impl fmt::Display for Error {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		match self {
			Error::Io(err) => write!(f, "IO error: {}", err),
			Error::NginxConnection(err) => write!(f, "Nginx Connection error: {}", err),
			Error::ServerConnection(err) => write!(f, "Server Connection error: {}", err),
			Error::MissingHostHeader => write!(f, "Missing Host header"),
			Error::InvalidHostFormat => write!(f, "Invalid host format"),
			Error::ConnectionClosed => write!(f, "Connection closed"),
			Error::DeviceStreamRequestFailed => write!(f, "Device stream request failed"),
			Error::Proquint(err) => write!(f, "Proquint error: {}", err),
			Error::InvalidMode(v) => write!(
				f,
				"LASNA_MODE '{v}' isn't a mode; use 'server', 'device:<host>' or 'none'"
			),
			Error::MissingDeviceId => {
				write!(
					f,
					"DEVICE_ID unset; device mode needs an explicit proquint id"
				)
			},
			Error::InvalidDeviceId(v) => {
				write!(f, "DEVICE_ID '{v}' isn't a valid proquint")
			},
			Error::SecretNotSet => write!(
				f,
				"LASNA_SECRET unset; both tunnel ends need the same 256-bit secret"
			),
			Error::SecretMissing => write!(f, "Handshake carried no secret"),
			Error::SecretInvalid => write!(f, "Handshake secret doesn't match"),
			Error::MalformedHandshake => write!(f, "Malformed handshake line"),
			Error::UnknownHandshake(v) => write!(f, "Unknown handshake kind '{v}'"),
			Error::HandshakeTooLong => {
				write!(f, "Handshake had no newline within {HANDSHAKE_MAX} bytes")
			},
			Error::HandshakeTimeout => write!(f, "Handshake timed out"),
			Error::NoPendingSession(id) => write!(f, "No pending session for {id}"),
			Error::Other(v) => write!(f, "{v}"),
		}
	}
}

impl std::error::Error for Error {}

// Implement `From` traits for automatic error conversion
impl From<std::io::Error> for Error {
	fn from(err: std::io::Error) -> Error { Error::Io(err) }
}

impl From<QuintError> for Error {
	fn from(err: QuintError) -> Self { Error::Proquint(err) }
}
