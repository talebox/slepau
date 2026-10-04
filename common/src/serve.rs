//! **The skeleton every slepau's `serve.rs` repeats** — the one thing in it
//! that was byte-identical across services and had no reason to be local.
//!
//! Each service's `router()` ends with the same request shed: a bounded
//! number of requests in flight, and the ones past it answered `503`
//! rather than queued until the client gives up. Two services carry the
//! [`Fence`] inside that shed as a request extension, because the shared
//! middleware that reads it (`crate::fenced::fence_writes`) can only reach
//! a request extension — so the shed has one place that takes an optional
//! fence, and the services hand the very field their socket half reads.
//!
//! A service's `serve.rs` is not the place for this (audit §12): a copy
//! per service is a place the limit, the status, or the fence's position
//! in the stack can drift.

use axum::{Extension, Router, http::StatusCode};
use tower::ServiceBuilder;

use crate::fenced::Fence;

/// **The one shed layer.** Answer `503` to a request that finds the limit
/// full, with [`Fence`] riding inside when a service has one.
///
/// The layer stack, in order, is what every service mounted before this
/// existed: `HandleErrorLayer` maps the concurrency limit's rejection to
/// `SERVICE_UNAVAILABLE` (its own default would be a bare `500`), and the
/// fence extension is added last — innermost, where the routes read it.
///
/// Applied to a `Router` whose state is already resolved, so the caller
/// can keep its own `.layer()` chain exactly as it stands and hand this
/// the result.
pub fn shed(router: Router, fence: Option<Extension<Fence>>) -> Router {
	let stack = ServiceBuilder::new()
		.layer(axum::error_handling::HandleErrorLayer::new(|_| async {
			StatusCode::SERVICE_UNAVAILABLE
		}))
		.concurrency_limit(100);
	match fence {
		Some(extension) => router.layer(stack.layer(extension)),
		None => router.layer(stack),
	}
}
