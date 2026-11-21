//! **A zbus *blocking* call from a tokio worker does not panic** — the class
//! bug the doorbell hit (the owner's running dev log, thread
//! `tokio-rt-worker`: "Cannot start a runtime from within a runtime").
//!
//! notify-rust's sync `show()` on Linux rides `zbus::blocking`, which is
//! `zbus::block_on`. With zbus's `tokio` feature on, `block_on` builds a
//! *second* multi-thread tokio runtime and `block_on`s it — from inside a
//! tokio worker, which panics exactly as the owner saw. That feature reached
//! zbus only through ksni's default flavour; `app/src-tauri/Cargo.toml` now
//! asks for `async-io` instead (`cargo tree -e features -i zbus` shows no
//! `zbus feature "tokio"`), so this call parks its own thread instead.
//!
//! Needs **no D-Bus session**: with no bus it is an `Err`, which is all this
//! test looks at. It is `#[ignore]`d because with a bus it would ring the
//! desktop of whoever ran the suite — run it by hand when the dependency graph
//! moves: `cargo test --test zbus_runtime -- --ignored`.
#![cfg(all(unix, not(target_os = "macos")))]

/// Red first: on the tree before the ksni flavour change this panicked with
/// "Cannot start a runtime from within a runtime" on the tokio worker.
#[test]
#[ignore = "rings a real desktop when one has a session bus"]
fn a_zbus_blocking_call_from_a_tokio_worker_does_not_panic() {
	let rt = tokio::runtime::Builder::new_multi_thread()
		.worker_threads(2)
		.enable_all()
		.build()
		.unwrap();
	rt.block_on(async {
		tokio::spawn(async {
			let _ = notify_rust::Notification::new()
				.appname("Talebox")
				.summary("the zbus flavour probe")
				.show();
		})
		.await
		.expect("no second runtime, no panic");
	});
}
