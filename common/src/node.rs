//! One slepau, wired but not yet running.
//!
//! Every service used to spell its own `main` out: greet, load keys, build
//! a router, spawn background tasks, bind [`Conf::socket`], serve with a
//! graceful shutdown, wait for a signal, join, save. Six copies of the
//! same twenty lines, which was fine while a process was a service.
//!
//! The `talebox` bin runs several services in one process, so that tail
//! had to become a function. It is this one. A service's `main.rs` is now
//! a shim over [`solo`], and `talebox` calls the same [`Slepau::run`] once
//! per carried service — there is exactly one copy of the wiring, and the
//! dev loop's binaries and the release artifact cannot drift apart.
//!
//! ## Shutdown
//!
//! [`solo`] owns the signal handler for one service; `talebox` owns one
//! for all of them and fans it out over the same `watch` channel. Either
//! way each service does the same three things, in this order:
//!
//! 1. the listener stops accepting and in-flight requests finish
//!    (axum's `with_graceful_shutdown`);
//! 1. its background tasks are joined — which is where
//!    [`crate::init::backup::backup_service`] takes its **final seal**, of
//!    the live DB, so it covers every write the server just accepted;
//! 1. [`Slepau::finish`] runs: the DB file and the cache are written.
//!
//! Seal before save is deliberate. Both read the same in-memory DB, so
//! both are complete; doing the seal first means a kill during the save
//! still leaves the snapshot in the pool.

use std::future::{Future, IntoFuture};

use axum::Router;
use env_logger::Env;
use log::{error, info};
use tokio::{net::TcpListener, sync::watch, task::JoinHandle};

use crate::{conf::Conf, utils::wait_terminate};

/// Run at shutdown, after every task has stopped: save the DB, flush the
/// cache. Boxed because each service saves a different type.
pub type Finish = Box<dyn FnOnce() + Send>;

/// A service with its port already bound and its tasks already spawned.
///
/// Binding in [`Slepau::bind`] rather than in [`Slepau::run`] is what lets
/// `talebox` fail on a port collision *before* any service starts serving.
pub struct Slepau {
	pub conf: &'static Conf,
	listener: TcpListener,
	router: Router,
	tasks: Vec<JoinHandle<()>>,
	finish: Finish,
}

impl Slepau {
	/// Binds [`Conf::socket`]. Panics on a taken port, as every service's
	/// `main` always has.
	pub async fn bind(
		conf: &'static Conf,
		router: Router,
		tasks: Vec<JoinHandle<()>>,
		finish: Finish,
	) -> Self {
		let listener = TcpListener::bind(conf.socket).await.unwrap_or_else(|err| {
			panic!("{} couldn't bind {}: {err}", conf.service, conf.socket)
		});
		info!("[{}] Listening on '{}'.", conf.service, conf.socket);
		info!("[{}] Public url is on '{}'.", conf.service, conf.url);
		Self {
			conf,
			listener,
			router,
			tasks,
			finish,
		}
	}

	/// Serves until `shutdown_rx` fires, then joins, then finishes. See
	/// the module docs for why the order is seal-then-save.
	pub async fn run(self, mut shutdown_rx: watch::Receiver<()>) {
		let Self {
			conf,
			listener,
			router,
			tasks,
			finish,
		} = self;
		let service = conf.service;
		let server = axum::serve(
			listener,
			router.into_make_service_with_connect_info::<std::net::SocketAddr>(),
		)
		.with_graceful_shutdown(async move {
			if let Err(err) = shutdown_rx.changed().await {
				error!("[{service}] Error receiving shutdown {err:?}");
			} else {
				info!("[{service}] Http server shutting down gracefully");
			}
		});

		if let Err(err) = server.into_future().await {
			error!("[{service}] Server stopped: {err}");
		}
		info!("[{service}] Waiting for everyone to shutdown.");
		for task in tasks {
			if let Err(err) = task.await {
				error!("[{service}] A task went down: {err}");
			}
		}
		info!("[{service}] Everyone's shut down!");
		finish();
	}
}

/// One service, alone in its process — what every `run_*` script starts.
///
/// Sets up logging, prints the greeting, builds the service, serves it,
/// and shuts it down on SIGINT/SIGTERM.
pub async fn solo<F, Fut>(greeting: &str, build: F)
where
	F: FnOnce(watch::Receiver<()>) -> Fut,
	Fut: Future<Output = Slepau>,
{
	let env = Env::default()
		.filter_or("LOG_LEVEL", "info")
		.write_style_or("LOG_STYLE", "auto");
	env_logger::init_from_env(env);
	crate::utils::log_env();
	print!("{greeting}");

	let (shutdown_tx, shutdown_rx) = watch::channel(());
	let slepau = build(shutdown_rx.clone()).await;
	let run = tokio::spawn(slepau.run(shutdown_rx));

	wait_terminate().await;
	info!("Telling everyone to shutdown.");
	shutdown_tx.send(()).ok();
	run.await.ok();
}
