//! vreji, as a library.
//!
//! Everything that used to live in `main.rs` between the greeting and the
//! signal handler. `main.rs` is a shim over [`build`] and the `talebox`
//! bin calls the same function, so there is one copy of vreji's wiring.

use std::time::Duration;

use auth::validate::KP;
use axum::{Router, error_handling::HandleErrorLayer, routing::get};
use common::{
	conf::Conf,
	knobs,
	node::Slepau,
	sonnerie::{
		maintenance_service,
		retention::{Policy, Sweep},
	},
};
use hyper::StatusCode;
use tokio::sync::watch;
use tower_http::timeout::TimeoutLayer;

use crate::{ends, pulse, safety};

pub const SERVICE: &str = "vreji";
pub const GREETING: &str = "\
	Hi, I'm Vreji (record in Lojban) !\n\
	I log every activity.\n\
	\n\
	I'm a rusty HTTP slepau\n\
	that aims to be self contained.\n\
	\n\
	";

/// vreji's slice of the environment: `VREJI_SOCKET`, else `SOCKET`, …
///
/// It has no DB of its own; the records are sonnerie's, under the shared
/// `DB_PATH_LOG` — one log for the box, which is what the safety screen
/// needs it to be.
pub fn conf() -> &'static Conf { Conf::of(SERVICE) }

/// The knob the log's window sits on.
const LOG_KEEP: &str = "storage.log_keep";

/// How far back the log goes (docs/persistence.md, "Retention"):
/// `storage.log_keep`, where **zero is forever** — the default, because
/// old records are the ones people go looking for.
pub fn retention() -> Sweep { Sweep::vreji(keeping(knobs::secs(LOG_KEEP))) }

/// [`retention`]'s rule over a number of seconds, so the one conversion
/// worth getting right is pinned by a test rather than by a running box.
///
/// **The knob is seconds; the old spelling was days.** `LOG_RETENTION_DAYS`
/// lives on only as this knob's installer alias, so a box that says `90`
/// there now means ninety *seconds* — which the sweep floors at a day
/// ([`Policy::Window`]) rather than hiding the whole log between two
/// compactions. Nothing in `config/` ships that spelling set; a box that
/// does wants `storage.log_keep` in seconds instead.
fn keeping(secs: u64) -> Policy {
	match secs {
		0 => Policy::Keep,
		keep => Policy::Window {
			keep: Duration::from_secs(keep),
		},
	}
}

/// vreji's routes, with no listener behind them.
///
/// Split out of [`build`] so the layer stack that actually serves is the
/// one the tests drive — and here that stack *is* the feature: three of
/// these four doors are supers-only and the fourth deliberately is not,
/// which is a fact about where one `.layer` sits in this expression and
/// about nothing else. A second router written for the tests would agree
/// with this one right up until it didn't.
///
/// No state and no extensions: vreji keeps no DB of its own (the records
/// are sonnerie's, reached through `common::sonnerie::db`) and every
/// handler here wants only who is asking, which is a per-request value
/// and stays an extension. The `shutdown_rx` this used to layer in was
/// read by nobody.
pub fn router() -> Router {
	// Four endpoints, each pulling real weight (`docs/ui/vreji.md`):
	// `query` and `series` share the one window/group/period grammar
	// (counted vs aggregated), `records` is the raw feed with its `before`
	// cursor, `safety` the verdict.
	Router::new()
		.route("/query", get(ends::query))
		.route("/series", get(ends::series))
		.route("/records", get(ends::records))
		.layer(axum::middleware::from_fn(auth::validate::flow::only_supers))
		// Deliberately outside `only_supers`: the safety screen is gated on
		// the `status:read` capability instead, so the read-only status
		// account can render the front door's one question without being an
		// admin. Admins short-circuit `can()`, so they still see it.
		.route("/safety", get(safety::safety))
		.layer(axum::middleware::from_fn(auth::validate::authenticate))
		.layer(TimeoutLayer::with_status_code(
			StatusCode::REQUEST_TIMEOUT,
			Duration::from_secs(30),
		))
		.layer(
			tower::ServiceBuilder::new()
				.layer(HandleErrorLayer::new(|_| async {
					StatusCode::SERVICE_UNAVAILABLE
				}))
				.concurrency_limit(100),
		)
}

pub async fn build(shutdown_rx: watch::Receiver<()>) -> Slepau {
	let conf = conf();
	common::sonnerie::init();

	{
		// Check that keys exist
		lazy_static::initialize(&KP);
	}

	let app = router();

	// `retention`, not `retention()`: the sweep is asked at every upkeep, so
	// a keeper shortening how long the log is kept is obeyed within two
	// hours rather than at the next restart.
	let compact = tokio::spawn(maintenance_service(retention, shutdown_rx.clone()));
	// The disk trend. vreji writes no records about other people's work —
	// but this one is nobody else's: it is the box's own free space, and
	// the screen that asks "am I running out" is the only thing that reads
	// it.
	let disk = tokio::spawn(safety::disk_service(shutdown_rx.clone()));
	// The pulse. `read` answers the safety question when somebody asks;
	// this is the task that keeps asking, so a pool that turns red at three
	// in the morning is told rather than merely true (docs/notifications.md).
	let pulse = tokio::spawn(pulse::service(pulse::Clock::new(), shutdown_rx.clone()));

	Slepau::bind(conf, app, vec![compact, disk, pulse], Box::new(|| {})).await
}

#[cfg(test)]
mod tests {
	use std::collections::BTreeMap;

	use axum::body::Body;
	use common::utils::SECS_IN_DAY;
	use hyper::Request;
	use tower::ServiceExt;

	use super::*;

	fn req(method: &str, uri: &str) -> Request<Body> {
		Request::builder()
			.method(method)
			.uri(uri)
			.body(Body::empty())
			.unwrap()
	}

	/// **Where the `only_supers` layer sits is the whole feature**, and it
	/// is invisible: three routes are registered above it and `/safety`
	/// below, so moving that one line takes the front door's safety strip
	/// away from the read-only status account — silently, on a box nobody
	/// notices until a keeper looks for the question that stopped
	/// rendering.
	///
	/// Told apart by the method router, which is the only thing that can:
	/// both gates refuse the public with the same 403, but a POST reaches
	/// the router's own 405 *only* where no middleware refused it first.
	#[tokio::test]
	async fn the_safety_screen_is_the_one_door_outside_only_supers() {
		let status = |method: &'static str, uri: &'static str| async move {
			router().oneshot(req(method, uri)).await.unwrap().status()
		};
		for uri in ["/query", "/series", "/records"] {
			assert_eq!(
				status("GET", uri).await,
				StatusCode::FORBIDDEN,
				"{uri} is a keeper's door"
			);
			assert_eq!(
				status("POST", uri).await,
				StatusCode::FORBIDDEN,
				"{uri} is refused before the method router is asked, which is \
				 what being under `only_supers` looks like from out here"
			);
		}
		assert_eq!(
			status("POST", "/safety").await,
			StatusCode::METHOD_NOT_ALLOWED,
			"nothing wrapped `/safety` on the way in — it answers for itself"
		);
		assert_eq!(
			status("GET", "/safety").await,
			StatusCode::FORBIDDEN,
			"and what it answers the public with is its own `status:read` \
			 check, not a super's gate"
		);
	}

	/// Nobody has said anything: the log keeps everything, which is what a
	/// box has always done and what people expect of a record.
	#[test]
	fn nothing_said_keeps_every_record_forever() {
		let (value, origin) = knobs::resolve_from(LOG_KEEP, &BTreeMap::new(), |_| None);
		assert_eq!(value, serde_json::json!(0), "the table's own answer");
		assert_eq!(origin, knobs::Origin::Default);
		assert_eq!(keeping(0), Policy::Keep);
	}

	/// **Seconds in, seconds out.** The knob used to be a number of days
	/// and is now a number of seconds; a slip here doesn't fail loudly, it
	/// quietly eats the activity log — so it is pinned rather than trusted.
	#[test]
	fn a_window_is_seconds_not_days() {
		let window = |secs| Policy::Window {
			keep: Duration::from_secs(secs),
		};
		assert_eq!(keeping(90 * SECS_IN_DAY), window(7_776_000), "90 days");
		assert_eq!(keeping(365 * SECS_IN_DAY), window(31_536_000), "a year");
		assert_eq!(keeping(SECS_IN_DAY), window(86_400), "a day");
	}

	/// The installer's old spelling is an alias now, and it is read as
	/// **seconds**: a box that ships `LOG_RETENTION_DAYS=90` means a minute
	/// and a half by it, not three months. Nothing in `config/` sets it —
	/// this pins what a box that did would get, so the day it bites nobody
	/// has to guess. A window that short is floored at a day by the sweep
	/// (`Policy::Window`), which is the only thing between the alias and a
	/// very bad afternoon.
	#[test]
	/// **The old spelling counted days and this counts seconds**, so it is
	/// deliberately not an alias: reading it would turn an installer's
	/// "keep ninety days" into "keep ninety seconds" and eat the log. A box
	/// that still sets it keeps everything — this knob's own default, and
	/// the safe direction to fail in.
	fn the_old_days_spelling_is_not_read_as_seconds() {
		let (value, origin) = knobs::resolve_from(LOG_KEEP, &BTreeMap::new(), |asked| {
			(asked == "LOG_RETENTION_DAYS").then(|| "90".to_string())
		});
		assert_eq!(value, serde_json::json!(0), "not ninety of anything");
		assert_eq!(origin, knobs::Origin::Default);
		assert_eq!(keeping(0), Policy::Keep, "so the log is kept whole");
	}
}
