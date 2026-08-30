//! The one client-address rule, for every slepau and for the node's door.
//!
//! Who is asking used to be answered three different ways: endpoints read
//! `X-Real-IP` and nothing else (`axum_client_ip::XRealIp`), the rate
//! limiters keyed on the *leftmost* `X-Forwarded-For` entry — which the
//! client writes — and the node's door stamped `X-Real-IP` from its own
//! socket peer, erasing what nginx had already said whenever nginx sat in
//! front. That last one is why every session and every vreji record on a
//! proxied box read `127.0.0.1`.
//!
//! [`resolve`] is the rule, everything else here is plumbing:
//!
//! - **A peer that isn't this box is the client itself**, and its headers
//!   are whatever it felt like sending. Overruled, never believed.
//! - **A loopback peer is one of our doors** — nginx
//!   (`config/nginx/parts/slepau.part`) or the node's own
//!   (`slepau/talebox/src/web/door.rs`), always on this box. Each hop
//!   appends the address it answered to `X-Forwarded-For`, so the client
//!   is the *rightmost* entry that isn't a hop on this box; when every
//!   entry is local (dev), `X-Real-IP` says so honestly, and failing even
//!   that the peer is the answer.
//!
//! v4-mapped v6 addresses (`::ffff:1.2.3.4`) read as their v4 self, so the
//! same browser doesn't show up under two names.

use std::net::{IpAddr, SocketAddr};

use axum::{
	extract::{ConnectInfo, FromRequestParts},
	http::{HeaderMap, Request, StatusCode, request::Parts},
};
use tower_governor::{errors::GovernorError, key_extractor::KeyExtractor};

/// The client's address, resolved by [`resolve`]. What every endpoint
/// logs, records and answers about — extract it like any other argument.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClientIp(pub IpAddr);

/// The rule itself. `peer` is the socket's other end when the server knows
/// it (`into_make_service_with_connect_info`); `None` only in tests that
/// call handlers directly.
pub fn resolve(headers: &HeaderMap, peer: Option<IpAddr>) -> Option<IpAddr> {
	let peer = peer.map(|ip| ip.to_canonical());
	// Anyone who isn't this box is themselves; their headers are claims.
	if let Some(peer) = peer {
		if !peer.is_loopback() {
			return Some(peer);
		}
	}
	// A door on this box fed us this request. The rightmost forwarded
	// entry that isn't another local hop is the client it answered…
	if let Some(ip) = headers
		.get("x-forwarded-for")
		.and_then(|v| v.to_str().ok())
		.into_iter()
		.flat_map(|v| v.rsplit(','))
		.filter_map(|s| s.trim().parse::<IpAddr>().ok())
		.map(|ip| ip.to_canonical())
		.find(|ip| !ip.is_loopback())
	{
		return Some(ip);
	}
	// …and when the whole chain is local, `X-Real-IP` is the door's honest
	// "it really is this box asking" (dev, or a service speaking for
	// itself — see chunk's claims poster).
	if let Some(ip) = headers
		.get("x-real-ip")
		.and_then(|v| v.to_str().ok())
		.and_then(|s| s.trim().parse::<IpAddr>().ok())
	{
		return Some(ip.to_canonical());
	}
	peer
}

impl<S: Send + Sync> FromRequestParts<S> for ClientIp {
	type Rejection = (StatusCode, &'static str);

	async fn from_request_parts(
		parts: &mut Parts,
		_state: &S,
	) -> Result<Self, Self::Rejection> {
		let peer = parts
			.extensions
			.get::<ConnectInfo<SocketAddr>>()
			.map(|v| v.0.ip());
		resolve(&parts.headers, peer).map(Self).ok_or((
			StatusCode::BAD_REQUEST,
			"Can't tell who's asking: the request carries no address.",
		))
	}
}

/// The same rule as a rate-limiter key, replacing
/// `tower_governor::key_extractor::SmartIpKeyExtractor` — which believed
/// the *leftmost* `X-Forwarded-For` entry, i.e. let a client pick whose
/// bucket it drained.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClientIpKey;

impl KeyExtractor for ClientIpKey {
	type Key = IpAddr;

	fn extract<T>(&self, req: &Request<T>) -> Result<Self::Key, GovernorError> {
		let peer = req
			.extensions()
			.get::<ConnectInfo<SocketAddr>>()
			.map(|v| v.0.ip());
		resolve(req.headers(), peer).ok_or(GovernorError::UnableToExtractKey)
	}
}

#[cfg(test)]
mod tests {
	use std::net::Ipv4Addr;

	use super::*;

	fn headers(pairs: &[(&'static str, &str)]) -> HeaderMap {
		let mut h = HeaderMap::new();
		for (k, v) in pairs {
			h.append(*k, v.parse().unwrap());
		}
		h
	}

	fn ip(s: &str) -> IpAddr { s.parse().unwrap() }

	#[test]
	fn a_direct_client_is_itself_and_its_headers_are_claims() {
		let h = headers(&[("x-forwarded-for", "8.8.8.8"), ("x-real-ip", "8.8.8.8")]);
		assert_eq!(
			resolve(&h, Some(ip("93.184.216.34"))),
			Some(ip("93.184.216.34"))
		);
	}

	#[test]
	fn behind_nginx_the_stamp_wins_over_the_loopback_peer() {
		let h = headers(&[("x-forwarded-for", "1.2.3.4"), ("x-real-ip", "1.2.3.4")]);
		assert_eq!(resolve(&h, Some(ip("127.0.0.1"))), Some(ip("1.2.3.4")));
	}

	#[test]
	fn a_chain_of_local_doors_keeps_the_client() {
		// nginx → the node's door → a slepau: every hop after the first is
		// loopback, and the client stays the client.
		let h = headers(&[
			("x-forwarded-for", "1.2.3.4, 127.0.0.1"),
			("x-real-ip", "127.0.0.1"),
		]);
		assert_eq!(resolve(&h, Some(ip("::1"))), Some(ip("1.2.3.4")));
	}

	#[test]
	fn a_spoofed_prefix_never_beats_the_entry_our_door_wrote() {
		// The client sent its own `X-Forwarded-For: 8.8.8.8`; nginx appended
		// who actually connected. Rightmost-non-loopback reads nginx's word.
		let h = headers(&[("x-forwarded-for", "8.8.8.8, 93.184.216.34")]);
		assert_eq!(
			resolve(&h, Some(ip("127.0.0.1"))),
			Some(ip("93.184.216.34"))
		);
	}

	#[test]
	fn dev_is_honestly_loopback() {
		let h = headers(&[("x-forwarded-for", "127.0.0.1"), ("x-real-ip", "127.0.0.1")]);
		assert_eq!(resolve(&h, Some(ip("127.0.0.1"))), Some(ip("127.0.0.1")));
	}

	#[test]
	fn v4_mapped_v6_reads_as_its_v4_self() {
		let h = HeaderMap::new();
		assert_eq!(
			resolve(&h, Some(ip("::ffff:9.9.9.9"))),
			Some(IpAddr::V4(Ipv4Addr::new(9, 9, 9, 9)))
		);
	}

	#[test]
	fn a_bare_loopback_peer_is_still_an_answer() {
		assert_eq!(resolve(&HeaderMap::new(), Some(ip("::1"))), Some(ip("::1")));
		assert_eq!(resolve(&HeaderMap::new(), None), None);
	}

	#[test]
	fn a_service_speaking_for_itself_says_so() {
		// chunk's claims poster: no forwarded chain, one honest header.
		let h = headers(&[("x-real-ip", "127.0.0.1")]);
		assert_eq!(resolve(&h, None), Some(ip("127.0.0.1")));
	}
}
