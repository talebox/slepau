// The household's guard is a process-global lock and it is held across the
// awaits below on purpose: it is what serializes these async tests against
// each other. Dropping it before the await — what the lint asks — is what
// would let two of them race over one fixture's worth of facts.
#![allow(
	clippy::await_holding_lock,
	reason = "the fixture's process-global guard is the test isolation; holding it across the await is the point"
)]

use axum::{
	Json, Router, body::Body, extract::Extension, http::Request, middleware, routing::get,
};
use common::utils::get_secs;
use hyper::StatusCode;
use pasetors::{
	claims::Claims,
	keys::{Generate, SymmetricKey},
	local,
	version4::V4,
};
use serde_json::json;
use time::{OffsetDateTime, format_description::well_known::Rfc3339};
use tower::ServiceExt;

use super::authenticate;
use crate::{
	CAP_STATUS_READ, TOKEN_MAX_AGE_CAP, UserClaims, revoke, test_env, token_max_age,
	user::Role,
};

fn app() -> Router {
	Router::new()
		.route(
			"/",
			get(|Extension(claims): Extension<UserClaims>| async move { Json(claims) }),
		)
		.layer(middleware::from_fn(authenticate))
}

fn rfc3339(secs: u64) -> String {
	OffsetDateTime::from_unix_timestamp(secs.try_into().unwrap())
		.unwrap()
		.format(&Rfc3339)
		.unwrap()
}

/// Builds the same claims `ends::login` does: the box's own name as the
/// issuer, and the session domain added by [`test_env::signer`]'s sign.
fn claims(user: &str, audience: &str, max_age: usize) -> Claims {
	claims_full(user, audience, max_age, Role::Super, &[], get_secs())
}

fn claims_full(
	user: &str,
	audience: &str,
	max_age: usize,
	role: Role,
	caps: &[&str],
	at: u64,
) -> Claims {
	let mut claims = Claims::new().unwrap();
	claims.issuer(&test_env::signer().name).unwrap();
	claims.audience(audience).unwrap();
	claims.add_additional("user", user).unwrap();
	if !role.is_member() {
		claims.add_additional("role", role.name()).unwrap();
	}
	if !caps.is_empty() {
		claims.add_additional("caps", json!(caps)).unwrap();
	}

	let iat = rfc3339(at);
	claims.not_before(&iat).unwrap();
	claims.issued_at(&iat).unwrap();
	claims.expiration(&rfc3339(at + max_age as u64)).unwrap();

	claims
}

/// Mints the way we mint today: the box's own node key, under the session
/// domain — the one signature [`crate::session::resolve`] accepts.
fn mint(user: &str, audience: &str, max_age: usize) -> String {
	test_env::signer()
		.sign(&claims(user, audience, max_age))
		.unwrap()
}

/// A plain member, no roles, carrying `caps`.
fn mint_caps(user: &str, caps: &[&str]) -> String {
	let claims = claims_full(user, "talebox", 60 * 60, Role::Member, caps, get_secs());
	test_env::signer().sign(&claims).unwrap()
}

/// A token that says it was issued `age` seconds ago.
fn mint_aged(user: &str, age: u64) -> String {
	let claims = claims_full(
		user,
		"talebox",
		60 * 60 * 24,
		Role::Super,
		&[],
		get_secs() - age,
	);
	test_env::signer().sign(&claims).unwrap()
}

/// Mints a cookie this box cannot verify: encrypted with a symmetric key,
/// not a JWT this box's key signed.
fn mint_local(user: &str, audience: &str, max_age: usize) -> String {
	test_env::init();
	let kpr = SymmetricKey::<V4>::generate().unwrap();
	local::encrypt(&kpr, &claims(user, audience, max_age), None, None).unwrap()
}

/// A token carrying `extra` on top of a plain member's claims — the shape
/// an admin's box settings put there, signed the way we sign. Good for a
/// day, so one issued an hour ago is a revocation question, not an expiry.
fn mint_shaped(user: &str, at: u64, extra: &[(&str, serde_json::Value)]) -> String {
	let mut claims = claims_full(user, "talebox", 60 * 60 * 24, Role::Member, &[], at);
	for (k, v) in extra {
		claims.add_additional(k, v.clone()).unwrap();
	}
	test_env::signer().sign(&claims).unwrap()
}

/// Runs a request through `authenticate` and returns the raw answer.
async fn call(cookie: Option<&str>) -> axum::response::Response {
	let mut req = Request::builder().uri("/").header("Host", "chunk.local");
	if let Some(cookie) = cookie {
		req = req.header("Cookie", format!("auth={cookie}"));
	}
	app()
		.oneshot(req.body(Body::empty()).unwrap())
		.await
		.unwrap()
}

async fn body_text(res: axum::response::Response) -> String {
	let body = axum::body::to_bytes(res.into_body(), usize::MAX)
		.await
		.unwrap();
	String::from_utf8(body.to_vec()).unwrap()
}

/// Runs a request through `authenticate` and returns the claims it resolved.
async fn resolve(cookie: Option<&str>) -> UserClaims {
	let res = call(cookie).await;
	assert_eq!(res.status(), StatusCode::OK);
	serde_json::from_str(&body_text(res).await).unwrap()
}

#[tokio::test]
async fn no_cookie_is_public() {
	assert_eq!(resolve(None).await.user, "public");
}

#[tokio::test]
async fn missing_host_header_is_fine() {
	let res = app()
		.oneshot(Request::builder().uri("/").body(Body::empty()).unwrap())
		.await
		.unwrap();

	assert_eq!(
		res.status(),
		StatusCode::OK,
		"Validation no longer reads Host, so a missing one isn't a 400"
	);
}

#[tokio::test]
async fn mint_verify_round_trip() {
	// The read half: this token must be accepted, so no other test may be
	// mid-publish of a watermark naming john12.
	let _unrevoked = test_env::unrevoked_guard();
	let token = mint("john12", "talebox", 60 * 60);
	let claims = resolve(Some(&token)).await;

	assert_eq!(claims.user, "john12");
	assert!(
		claims.role.is_super(),
		"Additional claims survive the round trip"
	);
	assert!(!claims.exp.is_empty());
}

#[tokio::test]
async fn an_unverifiable_cookie_downgrades_to_public() {
	let token = mint_local("john12", "talebox", 60 * 60);

	assert_eq!(
		resolve(Some(&token)).await.user,
		"public",
		"a cookie this box can't verify is public, not a 401"
	);
}

#[tokio::test]
async fn host_shaped_audience_is_refused() {
	let token = mint("john12", "chunk.local", 60 * 60);

	assert_eq!(
		resolve(Some(&token)).await.user,
		"public",
		"Audience is pinned to the literal 'talebox', never the host"
	);
}

#[tokio::test]
async fn caps_round_trip() {
	let _unrevoked = test_env::unrevoked_guard();
	let claims = resolve(Some(&mint_caps("nina", &[
		CAP_STATUS_READ,
		"tavla:tool:ls",
	])))
	.await;

	assert_eq!(claims.user, "nina");
	assert!(claims.role.is_member());
	assert!(
		claims.can(CAP_STATUS_READ),
		"A cap survives mint -> verify -> UserClaims"
	);
	assert!(claims.can("tavla:tool:ls"));
	assert!(!claims.can("lanli:read"), "and only the caps granted");
}

#[tokio::test]
async fn caps_default_to_empty() {
	// A member with no grants carries no `caps` claim at all.
	let claims = resolve(Some(&mint_caps("nina", &[]))).await;

	assert!(claims.caps.is_empty());
	assert!(!claims.can(CAP_STATUS_READ));

	assert!(
		resolve(None).await.caps.is_empty(),
		"and so does the public non-token"
	);
}

/// **A grant is a grant, and only the keeper of the box holds them all**
/// (docs/auth_super.md, Decision 2). An admin runs the people; anything a
/// grant opens on the machine, a shell opens anyway — so the short-circuit
/// belongs to super and to nobody else.
#[tokio::test]
async fn only_supers_can_anything() {
	let _unrevoked = test_env::unrevoked_guard();
	// The round trip a real login makes: `mint` writes the word, the verify
	// door reads it back.
	let claims = resolve(Some(&mint("john12", "talebox", 60 * 60))).await;
	assert!(claims.role.is_super() && claims.caps.is_empty());
	assert!(claims.can(CAP_STATUS_READ), "supers short-circuit true");

	let admin = UserClaims {
		role: Role::Admin,
		..Default::default()
	};
	assert!(
		!admin.can(CAP_STATUS_READ),
		"an admin holds exactly the grants somebody wrote down"
	);
	assert!(admin.is_admin() && !admin.is_super());

	let mut granted = admin.clone();
	granted.caps = [CAP_STATUS_READ.to_string()].into();
	assert!(granted.can(CAP_STATUS_READ), "…and those, it holds");
}

/// **A token with no role claim reads as a member.** The mint path skips
/// `member` — it is the default — so the commonest token in the tree
/// carries no standing word at all, and the reader has to supply it.
#[test]
fn a_token_without_a_role_reads_as_a_member() {
	let bare: UserClaims = serde_json::from_value(json!({
		"user": "john12",
		"iat": "2026-01-01T00:00:00Z",
		"exp": "2026-01-08T00:00:00Z",
	}))
	.expect("a token without the word still reads");

	assert!(bare.role.is_member());
	assert!(!bare.is_admin() && !bare.is_super());
	assert!(!bare.can(CAP_STATUS_READ));
}

#[test]
fn a_sparse_token_still_deserializes() {
	// A token carries only what it sets: every field is defaulted on the way
	// in and skipped when it holds the default on the way out.
	let bare = r#"{"user":"nina","exp":"2030-01-01T00:00:00Z"}"#;
	let claims: UserClaims = serde_json::from_str(bare).unwrap();

	assert_eq!(claims.user, "nina");
	assert!(claims.caps.is_empty());
	assert!(claims.iat.is_empty());
	assert!(!claims.can(CAP_STATUS_READ));

	// And an empty set doesn't grow the token on the way back out.
	let out = serde_json::to_string(&claims).unwrap();
	assert!(!out.contains("caps"), "{out}");
}

#[tokio::test]
async fn revoked_before_the_watermark_stops_authenticating() {
	let _guard = test_env::revoked_guard();

	let old = mint_aged("grandma", 60 * 60);
	let fresh = mint("grandma", "talebox", 60 * 60);
	assert_eq!(resolve(Some(&old)).await.user, "grandma");

	// Watermark lands between the two.
	seed_revoked(json!({ "grandma": get_secs() - 60 }));
	revoke::refresh();

	assert_eq!(
		resolve(Some(&old)).await.user,
		"public",
		"An hour-old token falls behind the watermark and stops authenticating"
	);
	assert_eq!(
		resolve(Some(&fresh)).await.user,
		"grandma",
		"A token issued after it still works, so re-login is the remedy"
	);
	assert_eq!(
		resolve(Some(&mint_aged("john12", 60 * 60))).await.user,
		"john12",
		"and nobody else is touched"
	);

	// Publishing an empty table lifts it again.
	revoke::publish(Default::default());
	assert_eq!(resolve(Some(&old)).await.user, "grandma");
}

/// **The same question, asked by a socket that is already open.**
///
/// A websocket authenticates once, at upgrade, and then holds. Without a
/// check it can outlive its credential by the whole TTL, which is a revoked
/// phone that keeps streaming. `SocketOpts::valid` asks this on every ping
/// tick, so what it has to be is [`authenticate`]'s answer and not a second
/// opinion.
#[tokio::test]
async fn a_live_connections_own_check_is_the_one_the_door_uses() {
	let _guard = test_env::revoked_guard();
	revoke::publish(Default::default());

	let old = resolve(Some(&mint_aged("grandma", 60 * 60))).await;
	let fresh = resolve(Some(&mint("grandma", "talebox", 60 * 60))).await;
	let bystander = resolve(Some(&mint_aged("john12", 60 * 60))).await;
	let (old, fresh, bystander) = (
		revoke::still_valid(&old),
		revoke::still_valid(&fresh),
		revoke::still_valid(&bystander),
	);
	assert!(old() && fresh() && bystander(), "nothing is revoked yet");

	// The closure is a live question, not a snapshot: these were built before
	// the watermark existed, and they have to notice it.
	seed_revoked(json!({ "grandma": get_secs() - 60 }));
	revoke::refresh();

	assert!(!old(), "a revoked member's socket has to close");
	assert!(
		fresh(),
		"a token issued after the watermark keeps its socket"
	);
	assert!(
		bystander(),
		"and nobody else's, or the help desk resetting one password logs the \
		 whole family out"
	);

	revoke::publish(Default::default());
	assert!(old(), "lifting the watermark lifts this too");
}

#[tokio::test]
async fn ttl_is_capped() {
	let _unrevoked = test_env::unrevoked_guard();
	assert_eq!(TOKEN_MAX_AGE_CAP, 60 * 60 * 24 * 7);
	assert_eq!(
		token_max_age(60 * 60),
		60 * 60,
		"Shorter sites are left alone"
	);
	assert_eq!(
		token_max_age(60 * 60 * 24 * 30),
		TOKEN_MAX_AGE_CAP,
		"No site mints a month-long token"
	);

	// And the capped lifetime is one a real token verifies with.
	let token = mint("john12", "talebox", token_max_age(60 * 60 * 24 * 30));
	let claims = resolve(Some(&token)).await;

	assert_eq!(claims.user, "john12");
	let exp = OffsetDateTime::parse(&claims.exp, &Rfc3339)
		.unwrap()
		.unix_timestamp();
	assert!(
		exp as u64 <= get_secs() + TOKEN_MAX_AGE_CAP as u64,
		"exp never lands past the cap"
	);
}

/// **A token this box can't read is a 401 with a sentence, not a dead door.**
///
/// `UserClaims` is what every slepau's middleware reads a verified token
/// into. A claim of the wrong shape in it — `photo: 5`, from an admin's
/// hand-edited box settings — used to die inside that read: in every
/// service, on every request, for up to the whole TTL, and no revocation
/// could reach it (AUTH-1). Now it is answered, the claim is named, and
/// the next request finds the door standing.
#[tokio::test]
async fn a_token_the_box_cant_read_is_a_401_not_a_panic() {
	let _unrevoked = test_env::unrevoked_guard();
	let bad = mint_shaped("grandma", get_secs(), &[("photo", json!(5))]);

	let res = call(Some(&bad)).await;
	assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
	let why = body_text(res).await;
	assert!(why.contains("photo"), "the sentence names the claim: {why}");

	assert_eq!(
		resolve(Some(&mint("grandma", "talebox", 60 * 60)))
			.await
			.user,
		"grandma",
		"and the door is still standing"
	);
}

/// **The watermark is asked before the shape.** A revoked member holding a
/// token this box can't read gets `public`, exactly as any revoked token
/// does — never a diagnosis of a login they no longer have.
#[tokio::test]
async fn a_revoked_token_is_public_before_its_shape_is_read() {
	let _guard = test_env::revoked_guard();
	let bad = mint_shaped("grandma", get_secs() - 60 * 60, &[("photo", json!(5))]);

	seed_revoked(json!({ "grandma": get_secs() - 60 }));
	revoke::refresh();
	assert_eq!(
		resolve(Some(&bad)).await.user,
		"public",
		"revoked first: the shape of what they held is nobody's business now"
	);

	revoke::publish(Default::default());
	assert_eq!(
		call(Some(&bad)).await.status(),
		StatusCode::UNAUTHORIZED,
		"and with the watermark lifted, the shape is what refuses it"
	);
}

/// The table as every other slepau on the box reads it.
fn revoked_on_disk() -> std::collections::BTreeMap<String, u64> { on_disk().table }

/// The whole file, counter included.
fn on_disk() -> common::gossip::Revoked {
	common::gossip::Revoked::read(std::path::Path::new(revoke::REVOKED_PATH.as_str()))
		.unwrap()
}

/// Seeds `revoked.json` in **today's shape** — the register's counter beside
/// the table. The pre-counter bare table is not read (the compatibility
/// rule, `docs/timeline.md`), so a seed that means "this table is in force"
/// has to spell the counter.
fn seed_revoked(table: serde_json::Value) {
	std::fs::write(
		revoke::REVOKED_PATH.as_str(),
		json!({ "counter": get_secs(), "table": table }).to_string(),
	)
	.unwrap();
}

/// **Every write that changes the table is a new register**, whatever the
/// clock says — two in one second included — and a boot fold that moves
/// nothing is not one, so a restart never churns every carrier's slot
/// (FED-10).
#[tokio::test]
async fn a_publish_in_the_same_second_is_a_new_register_and_an_idle_boot_is_not() {
	let _guard = test_env::revoked_guard();
	let mark = get_secs() - 60;

	revoke::publish([("grandma".to_owned(), mark)].into());
	let first = on_disk().counter;
	revoke::publish([("grandma".to_owned(), mark), ("john12".to_owned(), mark)].into());
	assert_eq!(on_disk().counter, first + 1, "one second, two registers");

	// Boot, with nothing the file didn't already know: the register stays.
	revoke::merge([("grandma".to_owned(), mark - 100)].into());
	assert_eq!(on_disk().counter, first + 1, "a fold that moved nothing");
	assert_eq!(
		revoked_on_disk().get("grandma"),
		Some(&mark),
		"and moved nothing"
	);

	// …and one that does move a mark is a register like any other.
	revoke::merge([("grandma".to_owned(), mark + 1)].into());
	assert_eq!(on_disk().counter, first + 2);
	assert_eq!(revoked_on_disk().get("grandma"), Some(&(mark + 1)));

	revoke::publish(Default::default());
}

/// Puts a readable, empty table back when the test ends, panicked or not:
/// a test that swaps the file for a directory must not leave it there for
/// the next holder of the guard to trip on.
struct Tidy;
impl Drop for Tidy {
	fn drop(&mut self) {
		let path = revoke::REVOKED_PATH.as_str();
		if std::fs::metadata(path).map(|m| m.is_dir()).unwrap_or(false) {
			std::fs::remove_dir(path).ok();
		}
		revoke::publish(Default::default());
	}
}

/// **A watermark only gossip delivered survives a boot.** On a box that
/// isn't auth's pen, `common::gossip::absorb_watermark` max-merges carried
/// marks into `revoked.json`, and the DB learns of the same revocation only
/// when the head carrying it lands. Boot used to republish the DB's table
/// over the file — every restart un-revoked whoever gossip alone had
/// refused, until the pen signed a newer watermark (AUTH-2).
#[tokio::test]
async fn a_watermark_only_gossip_delivered_survives_a_boot_republish() {
	let _guard = test_env::revoked_guard();
	let mark = get_secs() - 60;
	let old = mint_aged("grandma", 60 * 60);

	// What gossip leaves behind: the same map, written by another process.
	seed_revoked(json!({ "grandma": mark }));
	revoke::refresh();
	assert_eq!(resolve(Some(&old)).await.user, "public");

	// Boot, on a replica whose DB has never heard of it — and knows one
	// revocation of its own.
	revoke::merge([("john12".to_owned(), mark)].into());

	assert_eq!(
		revoked_on_disk().get("grandma"),
		Some(&mark),
		"the carried watermark is still in the file every slepau reads"
	);
	assert_eq!(
		revoked_on_disk().get("john12"),
		Some(&mark),
		"beside the DB's own"
	);
	assert_eq!(
		resolve(Some(&old)).await.user,
		"public",
		"and grandma's old token is as refused after the boot as before it"
	);

	revoke::publish(Default::default());
}

/// **The max is the merge.** A boot's own newer mark still moves the file
/// forward, and an older one never moves it back: a watermark only ever
/// advances, so the file's copy and the DB's can disagree only by one of
/// them being behind.
#[tokio::test]
async fn a_boots_own_newer_watermark_still_wins_the_max() {
	let _guard = test_env::revoked_guard();
	let now = get_secs();

	seed_revoked(json!({ "grandma": now - 600 }));
	revoke::merge([("grandma".to_owned(), now - 60)].into());
	assert_eq!(
		revoked_on_disk().get("grandma"),
		Some(&(now - 60)),
		"newer in the DB: the file moves forward"
	);
	assert_eq!(
		revoke::revoked_at("grandma"),
		now - 60,
		"and this process sees it at once"
	);

	revoke::merge([("grandma".to_owned(), now - 3600)].into());
	assert_eq!(
		revoked_on_disk().get("grandma"),
		Some(&(now - 60)),
		"older in the DB: the file never moves back"
	);

	revoke::publish(Default::default());
}

/// **An unreadable file keeps the last set in force.** Every slepau on the
/// box reads the file, at most once a second; one it suddenly can't read —
/// a sudo'd restore's permissions, a dying disk — used to read as "nothing
/// revoked", and every revoked token walked back in. Now the table already
/// in force stays, with one loud line in the log, until the file can be
/// read again: unreadable is not absent (P1).
#[tokio::test]
async fn an_unreadable_revoked_file_keeps_the_last_set_in_force() {
	let _guard = test_env::revoked_guard();
	let _tidy = Tidy;
	let path = revoke::REVOKED_PATH.as_str();
	let mark = get_secs() - 60;
	let old = mint_aged("grandma", 60 * 60);
	let bystander = mint_aged("john12", 60 * 60);

	revoke::publish([("grandma".to_owned(), mark)].into());
	assert_eq!(resolve(Some(&old)).await.user, "public");

	// A directory where the file was: `read` fails for every uid (a chmod
	// is a no-op for root, and a test shouldn't care who runs it), and it
	// isn't `NotFound` — the one error that may mean "nothing revoked".
	std::fs::remove_file(path).unwrap();
	std::fs::create_dir(path).unwrap();
	revoke::refresh();

	assert_eq!(
		revoke::revoked_at("grandma"),
		mark,
		"the last table read is the one in force"
	);
	assert_eq!(
		resolve(Some(&old)).await.user,
		"public",
		"so grandma's old token stays refused"
	);
	assert_eq!(
		resolve(Some(&bystander)).await.user,
		"john12",
		"and nobody else is touched"
	);

	std::fs::remove_dir(path).unwrap();
	revoke::publish(Default::default());
	assert_eq!(
		resolve(Some(&old)).await.user,
		"grandma",
		"a readable empty table lifts it, as ever"
	);
}

/// **A deleted file un-revokes nobody.** `revoked.json` goes missing under
/// a table already in force — someone tidied `keys/`, a restore didn't
/// carry it — and the table stays. Only a box that never had the file
/// reads its absence as "nothing revoked": that is the fresh-box case,
/// and it is quiet.
#[tokio::test]
async fn a_deleted_revoked_file_un_revokes_nobody() {
	let _guard = test_env::revoked_guard();
	let path = revoke::REVOKED_PATH.as_str();
	let mark = get_secs() - 60;
	let old = mint_aged("grandma", 60 * 60);

	revoke::publish([("grandma".to_owned(), mark)].into());
	assert_eq!(resolve(Some(&old)).await.user, "public");

	std::fs::remove_file(path).unwrap();
	revoke::refresh();
	assert_eq!(revoke::revoked_at("grandma"), mark, "gone is not empty");
	assert_eq!(
		resolve(Some(&old)).await.user,
		"public",
		"grandma's old token stays refused"
	);

	// The file coming back is what lifts it — auth's next boot writes it.
	revoke::publish(Default::default());
	assert_eq!(resolve(Some(&old)).await.user, "grandma");
}

/// **Boot doesn't write over a file it can't read.** The bytes may be
/// perfect and merely not ours — a root-owned restore — and a rename over
/// them would drop whatever gossip carried in, the very loss the merge
/// exists to end. So the file is left for a human, named in the log, and
/// this process refuses what the DB says is revoked meanwhile.
#[tokio::test]
async fn a_boot_leaves_an_unreadable_file_alone_and_still_honours_the_db() {
	let _guard = test_env::revoked_guard();
	let _tidy = Tidy;
	let path = revoke::REVOKED_PATH.as_str();
	let mark = get_secs() - 60;
	let old = mint_aged("grandma", 60 * 60);

	revoke::publish(Default::default());
	std::fs::remove_file(path).unwrap();
	std::fs::create_dir(path).unwrap();

	revoke::merge([("grandma".to_owned(), mark)].into());
	assert!(
		std::fs::metadata(path).unwrap().is_dir(),
		"what was there is still there"
	);
	assert_eq!(
		resolve(Some(&old)).await.user,
		"public",
		"and the DB's word holds at this door"
	);

	std::fs::remove_dir(path).unwrap();
	revoke::publish(Default::default());
	assert_eq!(resolve(Some(&old)).await.user, "grandma");
}

/// **A file that comes back readable is read again.** The reload is keyed
/// on the file's stat so an unchanged file costs one `stat` a second and
/// no parse — but a `chmod` (or a restore that swaps the inode and keeps
/// the timestamp) changes only the *ctime*, and a stamp taken off the
/// mtime alone would never re-read: the box would keep refusing a table
/// the file no longer holds, or keep admitting one it now does (FED-10).
///
/// Deterministic and root-safe: a directory stands in for the unreadable
/// stretch, and the file that replaces it is given the directory's exact
/// mtime before it is renamed into place, so the only thing that moves is
/// the ctime.
#[tokio::test]
async fn a_file_that_comes_back_readable_under_the_same_mtime_is_read_again() {
	let _guard = test_env::revoked_guard();
	let _tidy = Tidy;
	let path = revoke::REVOKED_PATH.as_str();
	let mark = get_secs() - 60;

	revoke::publish([("grandma".to_owned(), mark)].into());
	assert_eq!(revoke::revoked_at("grandma"), mark);

	// The unreadable stretch, stamped: the cache remembers this stat.
	std::fs::remove_file(path).unwrap();
	std::fs::create_dir(path).unwrap();
	revoke::refresh();
	assert_eq!(
		revoke::revoked_at("grandma"),
		mark,
		"kept in force meanwhile"
	);
	let stamped = std::fs::metadata(path).unwrap().modified().unwrap();

	// Readable again, under the very same mtime: nobody is revoked now.
	std::fs::remove_dir(path).unwrap();
	let tmp = format!("{path}.swap");
	std::fs::write(
		&tmp,
		json!({ "counter": get_secs(), "table": {} }).to_string(),
	)
	.unwrap();
	std::fs::File::options()
		.write(true)
		.open(&tmp)
		.unwrap()
		.set_modified(stamped)
		.unwrap();
	std::fs::rename(&tmp, path).unwrap();
	assert_eq!(
		std::fs::metadata(path).unwrap().modified().unwrap(),
		stamped,
		"the swap kept the mtime, so only the ctime says anything changed"
	);

	// Past the once-a-second throttle, without forcing: the ordinary path
	// is the one that has to notice.
	let second = get_secs();
	while get_secs() == second {
		std::thread::sleep(std::time::Duration::from_millis(20));
	}
	assert_eq!(
		revoke::revoked_at("grandma"),
		0,
		"the file came back and says nobody is revoked; a stamp keyed on the \
		 mtime alone would never have read it"
	);
}
