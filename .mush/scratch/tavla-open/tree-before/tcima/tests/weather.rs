//! The shim, driven in-process against a local echo. Every port is a
//! kernel-picked 127.0.0.1:0 — nothing here may collide with a dev lane.

use std::{
	collections::BTreeMap,
	sync::Arc,
	time::{Duration, Instant},
};

use tcima::{Config, LinkConfig, Patch, Shim, WeatherSpec, router};
use tokio::{
	io::{AsyncReadExt, AsyncWriteExt},
	net::{TcpListener, TcpStream},
	time::{sleep, timeout},
};

/// An echo server on a fresh port; returns its address.
async fn echo() -> std::net::SocketAddr {
	let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
	let addr = listener.local_addr().unwrap();
	tokio::spawn(async move {
		loop {
			let Ok((mut s, _)) = listener.accept().await else {
				break;
			};
			tokio::spawn(async move {
				let mut buf = [0u8; 4096];
				while let Ok(n) = s.read(&mut buf).await {
					if n == 0 || s.write_all(&buf[..n]).await.is_err() {
						break;
					}
				}
			});
		}
	});
	addr
}

/// One link in front of an echo, starting with the given weather.
async fn shim_over_echo(weather: &str) -> (Arc<Shim>, std::net::SocketAddr) {
	let upstream = echo().await;
	let mut links = BTreeMap::new();
	links.insert("door".to_string(), LinkConfig {
		listen: "127.0.0.1:0".into(),
		upstream: upstream.to_string(),
		to_upstream: Some(WeatherSpec::Name(weather.into())),
		to_client: Some(WeatherSpec::Name(weather.into())),
	});
	let shim = Shim::start(links).await.unwrap();
	let addr = shim.addr("door").unwrap();
	(shim, addr)
}

fn both(weather: &str) -> Patch {
	Patch {
		both: Some(WeatherSpec::Name(weather.into())),
		..Default::default()
	}
}

async fn round_trip(s: &mut TcpStream, msg: &[u8]) -> Vec<u8> {
	s.write_all(msg).await.unwrap();
	let mut buf = vec![0u8; msg.len()];
	s.read_exact(&mut buf).await.unwrap();
	buf
}

#[tokio::test]
async fn clear_passes_bytes_both_ways() {
	let (_shim, addr) = shim_over_echo("clear").await;
	let mut s = TcpStream::connect(addr).await.unwrap();
	assert_eq!(round_trip(&mut s, b"hello door").await, b"hello door");
	assert_eq!(round_trip(&mut s, b"and again").await, b"and again");
}

#[tokio::test]
async fn latency_delays_the_round_trip() {
	let (shim, addr) = shim_over_echo("clear").await;
	// 50 ms each way, no jitter, no loss — the trip must cost >= 100 ms
	let slow = Patch {
		both: Some(WeatherSpec::Fields(
			serde_json::from_value(serde_json::json!({"latency_ms": 50})).unwrap(),
		)),
		..Default::default()
	};
	shim.set("door", &slow).unwrap();
	let mut s = TcpStream::connect(addr).await.unwrap();
	let start = Instant::now();
	assert_eq!(round_trip(&mut s, b"tick").await, b"tick");
	assert!(
		start.elapsed() >= Duration::from_millis(100),
		"round trip took only {:?}",
		start.elapsed()
	);
}

#[tokio::test]
async fn silent_stalls_without_closing() {
	let (_shim, addr) = shim_over_echo("silent").await;
	let mut s = TcpStream::connect(addr).await.unwrap();
	s.write_all(b"anyone home?").await.unwrap();
	let mut buf = [0u8; 16];
	// nothing comes back, and the connection does not close (read would
	// return Ok(0) on a close — it must time out instead)
	let heard = timeout(Duration::from_millis(300), s.read(&mut buf)).await;
	assert!(heard.is_err(), "silent link delivered or closed: {heard:?}");
}

#[tokio::test]
async fn refuse_closes_the_door_and_clear_reopens_it() {
	let (shim, addr) = shim_over_echo("clear").await;
	let mut live = TcpStream::connect(addr).await.unwrap();
	assert_eq!(round_trip(&mut live, b"pre-storm").await, b"pre-storm");
	shim.set("door", &both("refuse")).unwrap();
	// the live connection dies...
	let mut buf = [0u8; 16];
	let end = timeout(Duration::from_secs(2), live.read(&mut buf)).await;
	assert!(
		matches!(end, Ok(Ok(0)) | Ok(Err(_))),
		"live connection survived: {end:?}"
	);
	// ...and new ones are refused (a beat for the listener to drop)
	sleep(Duration::from_millis(100)).await;
	assert!(
		TcpStream::connect(addr).await.is_err(),
		"refused door accepted"
	);
	// back to clear: the door opens again
	shim.set("door", &both("clear")).unwrap();
	let mut s = None;
	for _ in 0..50 {
		if let Ok(c) = TcpStream::connect(addr).await {
			s = Some(c);
			break;
		}
		sleep(Duration::from_millis(50)).await;
	}
	let mut s = s.expect("door never reopened");
	assert_eq!(
		round_trip(&mut s, b"after the rain").await,
		b"after the rain"
	);
}

#[tokio::test]
async fn weather_reaches_a_live_connection() {
	let (shim, addr) = shim_over_echo("clear").await;
	let mut s = TcpStream::connect(addr).await.unwrap();
	assert_eq!(round_trip(&mut s, b"sunny").await, b"sunny");
	// flip to silent mid-session: same connection, bytes stop
	shim.set("door", &both("silent")).unwrap();
	sleep(Duration::from_millis(50)).await;
	s.write_all(b"hello?").await.unwrap();
	let mut buf = [0u8; 16];
	let heard = timeout(Duration::from_millis(300), s.read(&mut buf)).await;
	assert!(
		heard.is_err(),
		"silent flip missed a live connection: {heard:?}"
	);
	// and back to clear: the same connection speaks again
	shim.set("door", &both("clear")).unwrap();
	// the stalled "hello?" was eaten by the silence, by design; new bytes flow
	assert_eq!(round_trip(&mut s, b"there you are").await, b"there you are");
}

#[tokio::test]
async fn control_api_sets_reads_and_404s() {
	let (shim, _addr) = shim_over_echo("clear").await;
	let control = TcpListener::bind("127.0.0.1:0").await.unwrap();
	let control_addr = control.local_addr().unwrap();
	tokio::spawn(axum::serve(control, router(shim)).into_future());

	// POST changes state...
	let client = || async move { TcpStream::connect(control_addr).await.unwrap() };
	let post = http(
		client().await,
		"POST /link/door HTTP/1.1\r\nhost: x\r\ncontent-type: application/json\r\ncontent-length: 17\r\n\r\n{\"both\": \"storm\"}",
	)
	.await;
	assert!(post.starts_with("HTTP/1.1 200"), "POST failed: {post}");
	assert!(
		post.contains("\"to_upstream\":\"storm\""),
		"state not applied: {post}"
	);

	// ...GET reads it back...
	let get = http(client().await, "GET /links HTTP/1.1\r\nhost: x\r\n\r\n").await;
	assert!(get.starts_with("HTTP/1.1 200"), "GET failed: {get}");
	assert!(get.contains("\"door\""), "link missing: {get}");
	assert!(
		get.contains("\"to_client\":\"storm\""),
		"weather missing: {get}"
	);

	// ...an unknown link is 404, an unknown profile 400
	let lost = http(
		client().await,
		"POST /link/nowhere HTTP/1.1\r\nhost: x\r\ncontent-type: application/json\r\ncontent-length: 17\r\n\r\n{\"both\": \"storm\"}",
	)
	.await;
	assert!(
		lost.starts_with("HTTP/1.1 404"),
		"unknown link not 404: {lost}"
	);
	let odd = http(
		client().await,
		"POST /link/door HTTP/1.1\r\nhost: x\r\ncontent-type: application/json\r\ncontent-length: 16\r\n\r\n{\"both\": \"soup\"}",
	)
	.await;
	assert!(
		odd.starts_with("HTTP/1.1 400"),
		"unknown profile not 400: {odd}"
	);
}

/// The smallest possible HTTP client: send a request, read to close or a
/// short quiet, return the whole reply as text.
async fn http(mut s: TcpStream, req: &str) -> String {
	s.write_all(req.as_bytes()).await.unwrap();
	let mut out = Vec::new();
	let mut buf = [0u8; 4096];
	loop {
		match timeout(Duration::from_millis(500), s.read(&mut buf)).await {
			Ok(Ok(0)) | Err(_) => break,
			Ok(Ok(n)) => out.extend_from_slice(&buf[..n]),
			Ok(Err(_)) => break,
		}
	}
	String::from_utf8_lossy(&out).into_owned()
}

// keep Config in the public surface honest: the file form parses
#[test]
fn config_parses_the_documented_form() {
	let conf: Config = toml::from_str(
		r#"
control = 7710

[links.south_north]
listen = "127.0.0.1:8150"
upstream = "127.0.0.1:8140"
to_upstream = "clear"
to_client = "storm"
"#,
	)
	.unwrap();
	assert_eq!(conf.control, Some(7710));
	assert!(conf.links.contains_key("south_north"));
}
