use std::fmt;

use common::proquint::QuintError;

use crate::{SessionId, handshake::HANDSHAKE_MAX};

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
	/// `LASNA_TLS` was set to something that isn't a mode.
	InvalidTlsMode(String),
	/// `LASNA_TLS=require`, and this box has nothing to key TLS with.
	TlsUnavailable(String),
	/// `LASNA_TLS=require`, and a peer opened the leg in plaintext.
	TlsRequired,
	/// A TLS ClientHello arrived on a leg that isn't wrapped.
	TlsUnexpected,
	Tls(std::io::Error),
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
			Error::InvalidTlsMode(v) => write!(
				f,
				"LASNA_TLS '{v}' isn't a mode; use 'off', 'auto' or 'require'"
			),
			Error::TlsUnavailable(why) => write!(
				f,
				"LASNA_TLS=require, but this box can't key TLS: {why} Enroll it in the \
				 placement doc, or drop back to LASNA_TLS=auto"
			),
			Error::TlsRequired => write!(
				f,
				"Peer opened the device leg in plaintext and LASNA_TLS=require; it needs \
				 a node key enrolled in this federation's placement doc"
			),
			Error::TlsUnexpected => write!(
				f,
				"Peer started a TLS handshake on a leg this box didn't wrap; it is \
				 further along than this relay is"
			),
			Error::Tls(err) => write!(f, "TLS handshake failed: {err}"),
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
