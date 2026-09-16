//! Blind cells — the offline contract, asserted by an author fenced off
//! from the implementation.
//!
//! Written under the blind rule (AGENTS.md): the author read the docs
//! (`docs/offline.md`, `docs/promises.toml`, the federation/family/roles
//! docs), the driver harness beside this file, and the `client` crate's
//! public signatures — and none of the bodies these cells exercise.
//! Every assertion is the promise as the docs state it. **A red cell
//! here is a finding, not a mistake**: bug-vs-wrong-expectation is
//! decided red-first by a separate pass, and no assertion may be flipped
//! to match observed behavior.
//!
//! What these hunt, by promise:
//! - the stance (docs/offline.md): journal-first writes, honest reads,
//!   drains on reunion — promises 1 and 2;
//! - exactly-once across a lost ack and across a backup round-trip;
//! - promise 6: a stale base lands beside the note, never on it;
//! - promise 12: the grey check is fed by the journal and cleared only
//!   by the owner's word;
//! - promise 17: revocation is honest — the next dial and the live
//!   socket alike;
//! - tokens and strangers: a dead session strands nothing, and nobody's
//!   words land under someone else's name.

use std::{
	sync::RwLock,
	time::{SystemTime, UNIX_EPOCH},
};

use chunk::db::DB as ChunkDB;
use client::{
	conn::{Event, Handle, Status},
	journal::Outcome,
	proto::mint_op,
};
use common::{test_env::free_port, utils::LockedAtomic};
use tokio::{net::TcpListener, sync::mpsc};

use super::{
	conn_driver::{
		Door, acked, bootstrap, copied, core_at, core_with_token, door, door_at, online,
		plucked, restored, signer, stopped, token, value_at,
	},
	*,
};

/// Waits the driver keeps no helper for still get this long before a
/// cell calls the wire lost.
const PATIENCE: Duration = Duration::from_secs(20);

fn fresh_db() -> LockedAtomic<ChunkDB> { Arc::new(RwLock::new(ChunkDB::default())) }

/// A loopback address with nobody home: a leased port nothing has bound
/// yet, so the dial is refused until a cell brings a door up at the very
/// same address. (Not bind-`:0`-and-drop: two cells race that release, and
/// a parallel `cargo test` run races it too — `common::test_env::free_port`.)
async fn vacant() -> SocketAddr { SocketAddr::from(([127, 0, 0, 1], free_port())) }

/// A create's resource, exactly as the app mints one: a fresh 32-bit
/// proquint under `chunks/<id>/value`, written with no base, and a value
/// whose block names that same id ([`noted_at`]).
/// (docs/offline.md, "Creates — client-minted, journaled".)
fn minted() -> String { format!("chunks/{}/value", mint_op()) }

/// The value a write carries: the words as the note's line 1, and the claim
/// in its block — every stored note names its own id, and the owner refuses
/// a value that doesn't (`docs/notes.md`, §Identity). These cells are about
/// words rather than titles, so the words are line 1.
fn noted(id: &str, words: &str) -> String { format!("# {words}\n\nid: {id}\n") }

/// The same value, for a cell holding the resource rather than the id: the
/// id is read out of the resource, where the id lives.
fn noted_at(resource: &str, words: &str) -> String {
	noted(resource.split('/').nth(1).unwrap_or_default(), words)
}

/// The next `Pending` event — the grey check's feed — everything else
/// passing by.
async fn pending(rx: &mut mpsc::UnboundedReceiver<Event>) -> (usize, Vec<String>) {
	plucked(rx, "a pending count", |e| match e {
		Event::Pending { count, resources } => Some((count, resources)),
		_ => None,
	})
	.await
}

/// Waits until the queue count reads `n`, letting other counts pass.
async fn pending_reaches(
	rx: &mut mpsc::UnboundedReceiver<Event>,
	n: usize,
) -> Vec<String> {
	loop {
		let (count, resources) = pending(rx).await;
		if count == n {
			return resources;
		}
	}
}

/// One full ack, the conflict copy included: `(outcome, id, conflict_id)`.
async fn acked_fully(
	rx: &mut mpsc::UnboundedReceiver<Event>,
) -> (Outcome, Option<String>, Option<String>) {
	plucked(rx, "an ack", |e| match e {
		Event::Acked {
			outcome,
			id,
			conflict_id,
			..
		} => Some((outcome, id, conflict_id)),
		_ => None,
	})
	.await
}

/// Digs `value_hash` out of a view, wherever the shape holds it.
fn find_hash(v: &serde_json::Value) -> Option<String> {
	match v {
		serde_json::Value::Object(map) => {
			if let Some(h) = map.get("value_hash").and_then(|h| h.as_str()) {
				return Some(h.to_owned());
			}
			map.values().find_map(find_hash)
		},
		serde_json::Value::Array(items) => items.iter().find_map(find_hash),
		_ => None,
	}
}

/// The read half of the read-modify-write handshake: the view's
/// `value_hash`, which an edit's `base` is made against.
async fn hash_of(handle: &Handle, id: &str) -> String {
	let view = handle
		.request(&format!("chunks/{id}"), None)
		.await
		.expect("the owner to answer the view")
		.expect("a view to exist");
	let view: serde_json::Value = serde_json::from_str(&view).expect("the view to be JSON");
	find_hash(&view).expect("the view to carry value_hash")
}

/// Revocation state is process-global (one watermark file, one cache)
/// Waits for `SignedOut`, poking the wire along. Coming `Online` instead
/// is the failure: the whole point is that this session must be refused.
async fn signed_out(handle: &Handle, rx: &mut mpsc::UnboundedReceiver<Event>) {
	let deadline = time::Instant::now() + PATIENCE;
	loop {
		handle.poke();
		match time::timeout(Duration::from_millis(200), rx.recv()).await {
			Ok(Some(Event::Status(Status::SignedOut))) => return,
			Ok(Some(Event::Status(Status::Online))) => {
				panic!("came online on a session the contract says is dead")
			},
			Ok(Some(_)) => {},
			Ok(None) => panic!("the core stopped while being refused"),
			Err(_) if time::Instant::now() < deadline => {},
			Err(_) => panic!("timed out waiting to be signed out"),
		}
	}
}

fn now_secs() -> u64 {
	SystemTime::now()
		.duration_since(UNIX_EPOCH)
		.unwrap()
		.as_secs()
}

/// Revocation state is process-global (one watermark file, one cache)
/// and `publish` replaces the whole table — so the two revocation cells
/// take turns instead of clobbering each other's watermark mid-flight.
static REVOKE_TURN: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// An hour-of-life session whose clock already ran out: signature good,
/// `exp` far in the past — the token a phone finds in its pocket after
/// a long winter.
fn expired_token(user: &str) -> String {
	use pasetors::claims::Claims;
	let signer = signer();
	let mut claims = Claims::new().unwrap();
	claims.issuer(&signer.name).unwrap();
	claims.audience(auth::session::AUDIENCE).unwrap();
	claims.expiration("2001-01-01T00:00:00Z").unwrap();
	claims.add_additional("user", user.to_owned()).unwrap();
	signer.sign(&claims).expect("an expired session to sign")
}

/// One create queued with nobody home, its journal copied byte-for-byte
/// (the lost-ack snapshot — acks are the only thing a drain ever writes
/// back into the files), then the door comes up, the create drains, and
/// the note moves on to a second draft. What comes back is the world the
/// stale phone wakes up into: the live door, the landed id, and the
/// copied journal directory.
async fn drained_past_a_lost_ack(tmp: &TmpDir) -> (Door, String, PathBuf) {
	let addr = vacant().await;
	let (ja, jb) = (tmp.0.join("ja"), tmp.0.join("jb"));
	let (handle, mut rx) = core_at(&format!("http://{addr}"), &ja, "anna");
	let first = minted();
	handle.write(&first, &noted_at(&first, "the first draft"), None);
	pending_reaches(&mut rx, 1).await;
	stopped(&handle, &mut rx).await;
	copied(&ja, &jb);
	let listener = TcpListener::bind(addr)
		.await
		.expect("the vacated port back");
	let d = door_at(listener, Fence::solo("blind", "chunk"), fresh_db()).await;
	let (handle, mut rx) = core_at(&d.node, &ja, "anna");
	online(&handle, &mut rx).await;
	let (_, _, id) = acked(&mut rx, 1).await.remove(0);
	let id = id.expect("the first draft to land");
	let base = hash_of(&handle, &id).await;
	handle.write(
		&format!("chunks/{id}/value"),
		&noted(&id, "the second draft"),
		Some(&base),
	);
	let (_, outcome, _) = acked(&mut rx, 1).await.remove(0);
	assert!(
		matches!(outcome, Outcome::Applied),
		"the fresh edit should fast-forward, got {outcome:?}"
	);
	stopped(&handle, &mut rx).await;
	(d, id, jb)
}

// ── the cells ────────────────────────────────────────────────────────────

/// **A write made with nobody home lands on reunion.** The stance's
/// first sentence — "never lose a write" — and promise 1's
/// capture-then-drain, through the real door: queue against a dead
/// address, then bring the door up at that very address and watch the
/// note land under the client-minted id. (docs/offline.md, "The
/// stance"; promises.toml n=1.)
#[tokio::test]
async fn a_write_made_with_nobody_home_lands_on_reunion() {
	bootstrap();
	let tmp = TmpDir::new("blind_reunion");
	let addr = vacant().await;
	let (handle, mut rx) = core_at(&format!("http://{addr}"), &tmp.0.join("j"), "anna");
	let resource = minted();
	handle.write(
		&resource,
		&noted_at(&resource, "a note with nobody home"),
		None,
	);
	// the grey check counts it while nobody is home
	pending_reaches(&mut rx, 1).await;
	// the door comes up at the very address the phone has been dialing
	let db = fresh_db();
	let listener = TcpListener::bind(addr)
		.await
		.expect("the vacated port back");
	let _door = door_at(listener, Fence::solo("blind", "chunk"), db.clone()).await;
	online(&handle, &mut rx).await;
	let (_, outcome, id) = acked(&mut rx, 1).await.remove(0);
	assert!(
		matches!(outcome, Outcome::Created),
		"a drained create should land as a create, got {outcome:?}"
	);
	let id = id.expect("the ack to name where the note landed");
	assert_eq!(
		value_at(&db, &id).as_deref(),
		Some(noted(&id, "a note with nobody home").as_str()),
		"the note the phone queued is not what the owner holds"
	);
	pending_reaches(&mut rx, 0).await;
	stopped(&handle, &mut rx).await;
}

/// **The grey check clears on the owner's word — never before.**
/// Promise 12's core: the pending count may only fall to zero *after*
/// the ack arrives. A count that clears on send would be hope, not
/// honesty. (promises.toml n=12: "the pending count a client badges
/// comes from the box and not from hope".)
#[tokio::test]
async fn the_grey_check_clears_on_the_owners_word_and_never_before() {
	bootstrap();
	let tmp = TmpDir::new("blind_grey_check");
	let db = fresh_db();
	let d = door(Fence::solo("blind", "chunk"), db.clone()).await;
	let (handle, mut rx) = core_at(&d.node, &tmp.0.join("j"), "anna");
	online(&handle, &mut rx).await;
	let resource = minted();
	handle.write(
		&resource,
		&noted_at(&resource, "words wearing the grey check"),
		None,
	);
	// up it goes: the write is journaled first, online or not (a stale
	// startup count of 0, published before this write existed, may still
	// be in the channel — the climb to 1 is what the write promises)
	pending_reaches(&mut rx, 1).await;
	// and it may only come down after the owner spoke
	let mut owner_spoke = false;
	loop {
		let event = plucked(&mut rx, "the ack, then the cleared check", |e| match e {
			Event::Acked { .. } => Some(None),
			Event::Pending { count, .. } => Some(Some(count)),
			_ => None,
		})
		.await;
		match event {
			None => owner_spoke = true,
			Some(0) => {
				assert!(owner_spoke, "the grey check cleared before the owner spoke");
				break;
			},
			Some(_) => {},
		}
	}
	stopped(&handle, &mut rx).await;
}

/// **A phone that never heard the ack replays without double-applying.**
/// Promise 2's lost-ack story: the journal is copied byte-for-byte
/// before the drain (the state of a phone whose session died before any
/// ack came home), the original drains and the note moves on — and the
/// stale phone's replay must be *recognized* (`Duplicate`), never roll
/// the note back, never mint a phantom copy; the entry just leaves its
/// queue. (promises.toml n=2; the driver's `copied`/`restored` docs.)
#[tokio::test]
async fn a_phone_that_never_heard_the_ack_replays_without_double_applying() {
	bootstrap();
	let tmp = TmpDir::new("blind_replay");
	let (d, id, jb) = drained_past_a_lost_ack(&tmp).await;
	// the phone that never heard the ack goes again, same door
	let (handle, mut rx) = core_at(&d.node, &jb, "anna");
	online(&handle, &mut rx).await;
	let (outcome, _, copy) = acked_fully(&mut rx).await;
	assert!(
		matches!(outcome, Outcome::Duplicate),
		"a replayed op must be recognized as already applied, got {outcome:?}"
	);
	assert!(copy.is_none(), "a replay minted a copy: {copy:?}");
	pending_reaches(&mut rx, 0).await;
	assert_eq!(
		value_at(&d.db, &id).as_deref(),
		Some(noted(&id, "the second draft").as_str()),
		"the replay rolled the note back to a draft the owner already applied"
	);
	stopped(&handle, &mut rx).await;
}

/// **A restored owner still refuses the replay.** The same lost-ack
/// phone, but between the drain and the replay the owner's DB makes the
/// backup round-trip — ring included ("a restored owner still refuses
/// to double-apply", the driver's `restored` doc) — and comes back up
/// as a new door. (promises.toml n=2.)
#[tokio::test]
async fn a_restored_owner_still_refuses_the_replay() {
	bootstrap();
	let tmp = TmpDir::new("blind_restore_replay");
	let (d, id, jb) = drained_past_a_lost_ack(&tmp).await;
	let db = restored(&d.db);
	drop(d);
	let d2 = door(Fence::solo("blind", "chunk"), db.clone()).await;
	let (handle, mut rx) = core_at(&d2.node, &jb, "anna");
	online(&handle, &mut rx).await;
	let (outcome, _, copy) = acked_fully(&mut rx).await;
	assert!(
		matches!(outcome, Outcome::Duplicate),
		"a restored owner must recognize the replay, got {outcome:?}"
	);
	assert!(copy.is_none(), "the restored owner minted a copy: {copy:?}");
	pending_reaches(&mut rx, 0).await;
	assert_eq!(
		value_at(&db, &id).as_deref(),
		Some(noted(&id, "the second draft").as_str()),
		"the restore forgot the op ring and double-applied"
	);
	stopped(&handle, &mut rx).await;
}

/// **A stale base lands beside the note, never on it.** Promise 6: no
/// machine merges your words — an edit made against a version the world
/// moved past comes back as a *named copy*, the original keeps the words
/// that won, and nothing is silently lost. (promises.toml n=6;
/// docs/offline.md, "What still needs the node": a copy is made at the
/// owner.)
#[tokio::test]
async fn a_stale_base_lands_beside_the_note_never_on_it() {
	bootstrap();
	let tmp = TmpDir::new("blind_stale_base");
	let db = fresh_db();
	let d = door(Fence::solo("blind", "chunk"), db.clone()).await;
	let (handle, mut rx) = core_at(&d.node, &tmp.0.join("j"), "anna");
	online(&handle, &mut rx).await;
	let resource = minted();
	handle.write(&resource, &noted_at(&resource, "the original words"), None);
	let (_, _, id) = acked(&mut rx, 1).await.remove(0);
	let id = id.expect("the create to land");
	let stale = hash_of(&handle, &id).await;
	// the world moves…
	handle.write(
		&format!("chunks/{id}/value"),
		&noted(&id, "the words that won"),
		Some(&stale),
	);
	let (outcome, _, _) = acked_fully(&mut rx).await;
	assert!(matches!(outcome, Outcome::Applied), "got {outcome:?}");
	// …and the edit still holding yesterday's base comes home
	handle.write(
		&format!("chunks/{id}/value"),
		&noted(&id, "the words made against yesterday"),
		Some(&stale),
	);
	let (outcome, _, copy) = acked_fully(&mut rx).await;
	assert!(
		matches!(outcome, Outcome::Conflict),
		"a stale base must conflict, got {outcome:?}"
	);
	let copy = copy.expect("the conflict to name the copy it landed in");
	assert_eq!(
		value_at(&db, &id).as_deref(),
		Some(noted(&id, "the words that won").as_str()),
		"a stale base must never land on the note"
	);
	// the copy is *named* — a title carrying the conflict's op is where
	// `proto::mint_op`'s short ids end up — so the promise is the words
	// surviving inside it, not being its only contents
	let copied_words = value_at(&db, &copy).expect("the named copy to exist");
	assert!(
		copied_words.contains("the words made against yesterday"),
		"the conflicting words must survive in the named copy, got: {copied_words}"
	);
	stopped(&handle, &mut rx).await;
}

/// **A taken id is re-minted and both notes survive.** Creates are
/// conflict-free by construction: a second device minting an id the
/// world already holds gets a fresh one, and neither note lands on the
/// other. (docs/offline.md, "Creates — client-minted, journaled": "A
/// taken id is re-minted by the core, conflict-free.")
#[tokio::test]
async fn a_taken_id_is_reminted_and_both_notes_survive() {
	bootstrap();
	let tmp = TmpDir::new("blind_remint");
	let db = fresh_db();
	let d = door(Fence::solo("blind", "chunk"), db.clone()).await;
	let (first, mut rx1) = core_at(&d.node, &tmp.0.join("j1"), "anna");
	online(&first, &mut rx1).await;
	let resource = minted();
	first.write(
		&resource,
		&noted_at(&resource, "the first device's note"),
		None,
	);
	let (_, _, taken) = acked(&mut rx1, 1).await.remove(0);
	let taken = taken.expect("the first create to land");
	// the second device, by cosmic bad luck, mints the very same id
	let (second, mut rx2) = core_at(&d.node, &tmp.0.join("j2"), "anna");
	online(&second, &mut rx2).await;
	second.write(
		&format!("chunks/{taken}/value"),
		&noted(&taken, "the second device's note"),
		None,
	);
	let (from, to) = plucked(&mut rx2, "the remint", |e| match e {
		Event::Reminted { from, to } => Some((from, to)),
		_ => None,
	})
	.await;
	assert_ne!(from, to, "a remint must actually change the id");
	// the reminted create must still land — poked along, as a resumed app
	// would poke — under a fresh id, conflict-free
	// RED: offline.md says "a taken id is re-minted by the core,
	// conflict-free", but the re-queued create never drains on the live
	// socket (no ack within patience, pokes included) — the note sits
	// queued until some later reconnect nothing here promises will come.
	let deadline = time::Instant::now() + PATIENCE;
	let landed = loop {
		second.poke();
		match time::timeout(Duration::from_millis(200), rx2.recv()).await {
			Ok(Some(Event::Acked {
				outcome: Outcome::Created,
				id,
				..
			})) => break id.expect("the reminted create to land somewhere"),
			Ok(Some(_)) => {},
			Ok(None) => panic!("the core stopped while re-queuing the reminted create"),
			Err(_) if time::Instant::now() < deadline => {},
			Err(_) => panic!("timed out waiting for the reminted create's ack"),
		}
	};
	assert_ne!(landed, taken, "the reminted note landed on the taken id");
	assert_eq!(
		value_at(&db, &taken).as_deref(),
		Some(noted(&taken, "the first device's note").as_str()),
		"the first device's note was clobbered by a colliding create"
	);
	// The re-mint moved the path and the note's own `id:` line in the same
	// breath (`docs/notes.md` §Identity): what landed under the fresh id is
	// the second device's words, claiming the id they landed under.
	assert_eq!(
		value_at(&db, &landed).as_deref(),
		Some(noted(&landed, "the second device's note").as_str())
	);
	stopped(&first, &mut rx1).await;
	stopped(&second, &mut rx2).await;
}

/// **A garbage token signs you out, and the journal waits.** The
/// contract's words on `Status::SignedOut`: "The journal keeps
/// everything and waits for a re-login — 'signed out — tap to sync',
/// never a spinner." A refused dial must neither strand nor drop the
/// queue; a re-login drains it. (client::conn::Status doc;
/// docs/offline.md, "The honesty state".)
#[tokio::test]
async fn a_garbage_token_signs_you_out_and_the_journal_waits() {
	bootstrap();
	let tmp = TmpDir::new("blind_garbage_token");
	let db = fresh_db();
	let d = door(Fence::solo("blind", "chunk"), db.clone()).await;
	let (handle, mut rx) =
		core_with_token(&d.node, &tmp.0.join("j"), Some("v4.public.garbage".into()));
	let resource = minted();
	handle.write(
		&resource,
		&noted_at(&resource, "words made under a dead session"),
		None,
	);
	pending_reaches(&mut rx, 1).await;
	// RED: the contract says a stale token is `SignedOut` ("the journal
	// keeps everything and waits for a re-login"), but the core came
	// *Online* on a garbage token — the door admitted the session, so the
	// launcher would never say "signed out — tap to sync".
	signed_out(&handle, &mut rx).await;
	// a fresh login is all it takes: nothing was dropped in the meantime
	handle.set_token(Some(token("anna")));
	online(&handle, &mut rx).await;
	let (_, _, id) = acked(&mut rx, 1).await.remove(0);
	let id = id.expect("the create to land after the re-login");
	assert_eq!(
		value_at(&db, &id).as_deref(),
		Some(noted(&id, "words made under a dead session").as_str()),
		"the words queued under the dead session did not survive it"
	);
	pending_reaches(&mut rx, 0).await;
	stopped(&handle, &mut rx).await;
}

/// **An expired token is a sign-out, not a spinner.** Same promise as
/// the garbage token, through the other door: a well-signed session
/// whose clock ran out. The core's honest state is `SignedOut` — not an
/// endless offline retry — and the journal keeps everything for the
/// re-login. (client::conn::Status doc; promises.toml n=17's tail: "a
/// stolen token dies at its TTL" — dead is dead, and the door says so.)
#[tokio::test]
async fn an_expired_token_is_a_sign_out_not_a_spinner() {
	bootstrap();
	let tmp = TmpDir::new("blind_expired_token");
	let db = fresh_db();
	let d = door(Fence::solo("blind", "chunk"), db.clone()).await;
	let (handle, mut rx) =
		core_with_token(&d.node, &tmp.0.join("j"), Some(expired_token("hana")));
	let resource = minted();
	handle.write(
		&resource,
		&noted_at(&resource, "words from a long winter"),
		None,
	);
	pending_reaches(&mut rx, 1).await;
	// RED: an expired, well-signed token also came *Online* instead of
	// `SignedOut` — "a stolen token dies at its TTL" (promise 17), yet a
	// token past its TTL still opened a session at the door.
	signed_out(&handle, &mut rx).await;
	handle.set_token(Some(token("hana")));
	online(&handle, &mut rx).await;
	let (_, _, id) = acked(&mut rx, 1).await.remove(0);
	let id = id.expect("the note to land after the re-login");
	assert_eq!(
		value_at(&db, &id).as_deref(),
		Some(noted(&id, "words from a long winter").as_str())
	);
	stopped(&handle, &mut rx).await;
}

/// **A revoked user's next dial is refused — but their words survive.**
/// Promise 17: "revocation is honest". The watermark
/// (`auth::revoke::accepts`) refuses any session minted at or before
/// the revocation second; the queue on the phone is the user's own and
/// must outlive the dead session, then drain under a session minted
/// after the watermark. (promises.toml n=17; docs/auth_roles.md,
/// Decision 4: "the token must die with the standing".)
#[tokio::test]
async fn a_revoked_users_dial_is_refused_but_their_words_survive() {
	let _turn = REVOKE_TURN.lock().await;
	bootstrap();
	let tmp = TmpDir::new("blind_revoked_dial");
	let user = "blind_rev_dial";
	let stale = token(user); // minted now, revoked below
	let addr = vacant().await;
	let (handle, mut rx) =
		core_with_token(&format!("http://{addr}"), &tmp.0.join("j"), Some(stale));
	let resource = minted();
	handle.write(
		&resource,
		&noted_at(&resource, "words from before the fall"),
		None,
	);
	pending_reaches(&mut rx, 1).await;
	// the standing dies: a watermark at a second at-or-after the iat
	time::sleep(Duration::from_millis(1200)).await;
	auth::revoke::publish([(user.to_owned(), now_secs())].into());
	auth::revoke::refresh();
	// the door comes up; the dial must be refused, not served
	// RED: the dial under the pre-watermark token came *Online* — the
	// door served a session the box's own revocation table says is dead
	// (promise 17 "revocation is honest"; auth_roles Decision 4: "the
	// token must die with the standing").
	let db = fresh_db();
	let listener = TcpListener::bind(addr)
		.await
		.expect("the vacated port back");
	let _door = door_at(listener, Fence::solo("blind", "chunk"), db.clone()).await;
	signed_out(&handle, &mut rx).await;
	// a session minted after the watermark is a person logging back in
	time::sleep(Duration::from_millis(1200)).await;
	handle.set_token(Some(token(user)));
	online(&handle, &mut rx).await;
	let (_, _, id) = acked(&mut rx, 1).await.remove(0);
	let id = id.expect("the queued words to land after the re-login");
	assert_eq!(
		value_at(&db, &id).as_deref(),
		Some(noted(&id, "words from before the fall").as_str()),
		"the revocation took the user's own words with it"
	);
	stopped(&handle, &mut rx).await;
	auth::revoke::publish(BTreeMap::new());
	auth::revoke::refresh();
}

/// **A revoked user writes no more — even on a live socket.** Promise
/// 17's sharper half: "live sockets drop on the wire's word". Once this
/// box's own revocation table says the standing died, a write from the
/// already-connected session must not land: the door refuses it or
/// drops the session on the spot, and the words stay journaled — the
/// user's, waiting for a living session. (promises.toml n=17;
/// docs/auth_roles.md, Decision 5: "watermark published, sockets
/// closed".)
#[tokio::test]
async fn a_revoked_user_writes_no_more_even_on_a_live_socket() {
	let _turn = REVOKE_TURN.lock().await;
	bootstrap();
	let tmp = TmpDir::new("blind_revoked_live");
	let user = "blind_rev_live";
	let db = fresh_db();
	let d = door(Fence::solo("blind", "chunk"), db.clone()).await;
	let (handle, mut rx) = core_at(&d.node, &tmp.0.join("j"), user);
	online(&handle, &mut rx).await;
	// the living session works: the control write lands
	let resource = minted();
	handle.write(
		&resource,
		&noted_at(&resource, "written in good standing"),
		None,
	);
	let (_, _, id) = acked(&mut rx, 1).await.remove(0);
	let id = id.expect("the control write to land");
	let base = hash_of(&handle, &id).await;
	// the standing dies under the live socket
	time::sleep(Duration::from_millis(1200)).await;
	auth::revoke::publish([(user.to_owned(), now_secs())].into());
	auth::revoke::refresh();
	handle.write(
		&format!("chunks/{id}/value"),
		&noted(&id, "written after the fall"),
		Some(&base),
	);
	// the door's answer: a refusal or a dropped session — never a landing,
	// and never silence (a socket the wire's word cannot reach is the
	// pending half of promise 17, and this box holds the word itself)
	// RED: the write was answered `Applied` — the live socket outlived
	// the box's own watermark and kept applying the revoked user's writes
	// (promise 17: "live sockets drop on the wire's word"; auth_roles
	// Decision 5: "watermark published, sockets closed").
	let deadline = time::Instant::now() + Duration::from_secs(25);
	loop {
		let event = time::timeout_at(deadline, rx.recv())
			.await
			.unwrap_or_else(|_| {
				panic!("nobody answered the revoked write: the live socket never dropped")
			})
			.expect("the core stopped");
		match event {
			Event::Acked { outcome, .. } => panic!(
				"the revoked session's write was answered ({outcome:?}) — \
				 promise 17 says the standing died with the watermark"
			),
			Event::Refused { .. } => break,
			Event::Status(Status::SignedOut) | Event::Status(Status::Offline(_)) => break,
			_ => {},
		}
	}
	assert_eq!(
		value_at(&db, &id).as_deref(),
		Some(noted(&id, "written in good standing").as_str()),
		"words written after revocation landed anyway"
	);
	auth::revoke::publish(BTreeMap::new());
	auth::revoke::refresh();
}

/// **The queue survives a restart and says so before anyone asks the
/// node.** Promise 12 at cold start: the badge's count comes from the
/// journal on disk, and the core must tell the app what it holds
/// *without* a connection — three writes queued, the app restarted,
/// still three. Then the drain empties it the only honest way: acks.
/// (promises.toml n=12; docs/offline.md, "The honesty state": the queue
/// count lives in the launcher, offline is a standing state.)
#[tokio::test]
async fn the_queue_survives_a_restart_and_says_so_before_anyone_asks_the_node() {
	bootstrap();
	let tmp = TmpDir::new("blind_restart_count");
	let addr = vacant().await;
	let journal = tmp.0.join("j");
	let (handle, mut rx) = core_at(&format!("http://{addr}"), &journal, "mira");
	for i in 0..3 {
		let resource = minted();
		handle.write(&resource, &noted_at(&resource, &format!("note {i}")), None);
	}
	pending_reaches(&mut rx, 3).await;
	stopped(&handle, &mut rx).await;
	// the app restarts, still offline — the disk remembers, the badge must too
	// RED: the reopened core says nothing until a connection: no Pending
	// event arrives while offline, so a restarted app cannot badge the
	// three queued notes — the grey check would read 0 (or nothing) while
	// the journal holds 3, which is exactly the lie promise 12 forbids.
	let (handle, mut rx) = core_at(&format!("http://{addr}"), &journal, "mira");
	let resources = pending_reaches(&mut rx, 3).await;
	assert_eq!(
		resources.len(),
		3,
		"three queued notes should badge three resources"
	);
	// reunion drains all three
	let db = fresh_db();
	let listener = TcpListener::bind(addr)
		.await
		.expect("the vacated port back");
	let _door = door_at(listener, Fence::solo("blind", "chunk"), db.clone()).await;
	online(&handle, &mut rx).await;
	for (_, outcome, id) in acked(&mut rx, 3).await {
		assert!(matches!(outcome, Outcome::Created), "got {outcome:?}");
		let id = id.expect("each note to land");
		assert!(value_at(&db, &id).is_some(), "a drained note is missing");
	}
	pending_reaches(&mut rx, 0).await;
	stopped(&handle, &mut rx).await;
}

/// **A read with nobody home fails honestly.** The stance: "reads the
/// cache can't answer fail honestly" — the core's answer to a read it
/// cannot serve is an error the caller falls back from, never an
/// invented value and never a hang. Positive control: the same door,
/// once home, answers with the real words. (docs/offline.md, "The
/// stance"; promises.toml n=12.)
#[tokio::test]
async fn a_read_with_nobody_home_fails_honestly() {
	bootstrap();
	let tmp = TmpDir::new("blind_honest_read");
	let addr = vacant().await;
	let (handle, mut rx) = core_at(&format!("http://{addr}"), &tmp.0.join("j"), "anna");
	let answer = time::timeout(
		PATIENCE,
		handle.request(&format!("chunks/{}", mint_op()), None),
	)
	.await
	.expect("an offline read must answer, not hang");
	assert!(answer.is_err(), "an offline read answered {answer:?}");
	// somebody home: the same door answers with the real value
	let db = fresh_db();
	let listener = TcpListener::bind(addr)
		.await
		.expect("the vacated port back");
	let _door = door_at(listener, Fence::solo("blind", "chunk"), db.clone()).await;
	online(&handle, &mut rx).await;
	let resource = minted();
	handle.write(&resource, &noted_at(&resource, "the readable words"), None);
	let (_, _, id) = acked(&mut rx, 1).await.remove(0);
	let id = id.expect("the create to land");
	let read = handle
		.request(&format!("chunks/{id}/value"), None)
		.await
		.expect("the owner to answer")
		.expect("the note to have a value");
	// the socket answers values JSON-encoded; the promise is the words
	let read = serde_json::from_str::<String>(&read).unwrap_or(read);
	assert_eq!(read, noted(&id, "the readable words"));
	stopped(&handle, &mut rx).await;
}

/// **Offline edits to one note coalesce, and the newest words land.**
/// The journal's own promise ("coalescing with a pending, not-yet-sent
/// entry for the same resource", `Journal::push`) joined to promise 2:
/// rewriting a queued note keeps ONE grey check and drains ONE write —
/// carrying the second thoughts, never the superseded draft.
#[tokio::test]
async fn offline_edits_to_one_note_coalesce_and_the_newest_words_land() {
	bootstrap();
	let tmp = TmpDir::new("blind_coalesce");
	let addr = vacant().await;
	let (handle, mut rx) = core_at(&format!("http://{addr}"), &tmp.0.join("j"), "anna");
	let resource = minted();
	handle.write(&resource, &noted_at(&resource, "the first draft"), None);
	// the climb to 1 (a startup `Pending{0}` — the badge saying what the
	// disk held before this write existed — may pass first, as in cell 2)
	pending_reaches(&mut rx, 1).await;
	handle.write(&resource, &noted_at(&resource, "the second thoughts"), None);
	let (count, _) = pending(&mut rx).await;
	assert_eq!(count, 1, "rewriting a queued note must coalesce, not stack");
	let db = fresh_db();
	let listener = TcpListener::bind(addr)
		.await
		.expect("the vacated port back");
	let _door = door_at(listener, Fence::solo("blind", "chunk"), db.clone()).await;
	online(&handle, &mut rx).await;
	let (_, outcome, id) = acked(&mut rx, 1).await.remove(0);
	assert!(matches!(outcome, Outcome::Created), "got {outcome:?}");
	let id = id.expect("the note to land");
	assert_eq!(
		value_at(&db, &id).as_deref(),
		Some(noted(&id, "the second thoughts").as_str()),
		"the newest words are the ones that must land"
	);
	pending_reaches(&mut rx, 0).await;
	stopped(&handle, &mut rx).await;
}

/// **A stranger's words never land on your note.** The token names the
/// user and the note has an owner; another member pushing an edit at
/// your note — even holding a stolen `value_hash` — must be refused,
/// and your words must still be yours after. The read is probed too: a
/// note nobody shared must not be served to a stranger.
/// (docs/auth_roles.md, the standings table — a member's things are
/// their own; docs/offline.md names chunk's refusal in so many words:
/// "not yours". Positive control: the stranger's own note works fine.)
#[tokio::test]
async fn a_strangers_words_never_land_on_your_note() {
	bootstrap();
	let tmp = TmpDir::new("blind_stranger");
	let db = fresh_db();
	let d = door(Fence::solo("blind", "chunk"), db.clone()).await;
	let (anna, mut rx_a) = core_at(&d.node, &tmp.0.join("ja"), "anna");
	online(&anna, &mut rx_a).await;
	let resource = minted();
	anna.write(&resource, &noted_at(&resource, "annas own words"), None);
	let (_, _, id) = acked(&mut rx_a, 1).await.remove(0);
	let id = id.expect("annas note to land");
	let annas = noted(&id, "annas own words");
	let stolen = hash_of(&anna, &id).await;
	// bela: same door, own token, annas note in the crosshairs
	let (bela, mut rx_b) = core_at(&d.node, &tmp.0.join("jb"), "bela");
	online(&bela, &mut rx_b).await;
	// the read: annas words must not be served to a stranger
	let peeked = bela.request(&format!("chunks/{id}/value"), None).await;
	assert!(
		!matches!(&peeked, Ok(Some(v)) if v == &annas),
		"a stranger read annas words: {peeked:?}"
	);
	// the write: refused, and annas words untouched
	bela.write(
		&format!("chunks/{id}/value"),
		&noted(&id, "belas words"),
		Some(&stolen),
	);
	let answer = plucked(
		&mut rx_b,
		"the door's answer to the stranger",
		|e| match e {
			Event::Refused { reason, .. } => Some(Ok(reason)),
			Event::Acked {
				outcome,
				id,
				conflict_id,
				..
			} => Some(Err((outcome, id, conflict_id))),
			_ => None,
		},
	)
	.await;
	if let Err((outcome, landed, copy)) = answer {
		panic!(
			"the stranger's write was accepted ({outcome:?}, landed {landed:?}, \
			 copy {copy:?}) instead of refused"
		);
	}
	assert_eq!(
		value_at(&db, &id).as_deref(),
		Some(annas.as_str()),
		"annas note changed under a stranger's pen"
	);
	// positive control: belas own note is belas to write — and one refused
	// entry must not dam the queue behind it
	let belas = minted();
	bela.write(&belas, &noted_at(&belas, "belas own note"), None);
	let landed = plucked(&mut rx_b, "belas own create", |e| match e {
		Event::Acked {
			outcome: Outcome::Created,
			id,
			..
		} => Some(id),
		_ => None,
	})
	.await
	.expect("belas own note to land");
	assert_eq!(
		value_at(&db, &landed).as_deref(),
		Some(noted(&landed, "belas own note").as_str())
	);
	stopped(&anna, &mut rx_a).await;
	stopped(&bela, &mut rx_b).await;
}
