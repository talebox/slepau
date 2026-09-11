//! **The join ceremony, end to end.** Promise 13: *"Joining is rare and
//! heavy; logging in is routine and light."*
//!
//! Two real boxes and one real admin: north founds a household, an admin mints
//! a node invite through auth's door, south is booted with the first-boot gate
//! on and the invite pasted into its stdin, the admin approves, and south ends
//! up enrolled in north's doc — verified against the root key it pinned from
//! the invite and nothing else.
//!
//! Nothing in the tree tested this. Every piece was covered:
//! `ends/fed/tests.rs` drives the doors through `Router::oneshot`,
//! `federation/tests.rs` proves a doc verifies, `src/fed/tests.rs` proves an
//! enrolled peer handshakes. What no test spanned is the *sequence*, and the
//! sequence is where the contracts live: the invite's JSON shape (a Svelte
//! writer and a Rust reader), the path the joiner dials (a route table, an
//! nginx render and a `&str` literal), the status codes it polls through
//! (404 means "keep waiting", so a misrouted URL is indistinguishable from an
//! admin who hasn't clicked), and the delivery seam itself.
//!
//! Slow on purpose: an approval is a human act, so every assertion here is an
//! eventually. See `docs/talebox_plan.md`, "First boot — a ceremony, once".

use std::time::Duration;

use serde_json::json as j;

use crate::node::{self, CEREMONY, Node, Spawn, founded, json, request, until};

/// north: a founding box, past its own first boot, with an admin to click
/// with. The gate is on because the doc it signs at epoch 1 is what the whole
/// ceremony is a diff against, and the founding ceremony is what signs it.
fn north(test: &str) -> Node { founded("join", test, &[]) }

fn admin_cookie(box_: &Node) -> String { node::login_super(box_) }

/// `POST /fed/invites` as the admin screen does: the mint, whole.
fn mint(box_: &Node, cookie: &str, tier: &str, household: &str) -> serde_json::Value {
	let (status, res) = request(
		box_.ports.auth,
		"POST",
		"/fed/invites",
		Some(&j!({"grant": {"tier": tier, "household": household}}).to_string()),
		Some(cookie),
	);
	assert_eq!(status, 200, "minting a node invite:\n{res}");
	json(&res)
}

/// The blob `NodeInviteLink.svelte` would put in the QR code — the three
/// fields, built here exactly as that component builds them, so the shape
/// under test is the one a human really pastes: `{root, secret, at}` (W5).
///
/// `at` comes from this box's own doc entry, which first boot fills from
/// the door the box is bound to (FED-11) — so the invite carries the address
/// a peer will dial, and the screen's `share_origin()` is the fallback for a
/// box that knows none, not the only source there is. The `tier` and
/// `household` still mint the grant; they are shown on the screen and never
/// written into the paste line.
fn invite(box_: &Node, cookie: &str, tier: &str, household: &str) -> String {
	let mint = mint(box_, cookie, tier, household);
	assert_eq!(
		mint["addrs"][0],
		box_.door(),
		"the invite carries the address the doc lists \u{2014} the door this box is \
		 bound to: {mint}"
	);
	j!({
		"root": mint["root"],
		"secret": mint["secret"],
		"at": mint["addrs"][0],
	})
	.to_string()
}

/// The joining box: first-boot gate on, `2` for "join an existing household",
/// then the invite. Returns as soon as the join is booked, so the test can go
/// be the admin.
///
/// `POOL_HOUSEHOLD` is set per joiner rather than inherited: the test process
/// carries the dev shell's env (`agent test` loads `config/dev.toml`), and a
/// household that leaks in from the shell is one the assertion below cannot
/// tell apart from the box's own word. `extra` carries the directory road's
/// `TALEBOX_DIRECTORY` and the shortened timeouts.
fn joiner(test: &str, invite: &str, extra: &[(&str, &str)]) -> Node {
	let mut spawn = Spawn::new("join", test)
		.first_boot(true)
		.interactive()
		.env("POOL_HOUSEHOLD", "south");
	for (key, value) in extra {
		spawn = spawn.env(key, value);
	}
	let mut box_ = spawn.start();
	box_.wait_for_line("What do we do?", CEREMONY);
	box_.say("2");
	box_.wait_for_line("Invite:", CEREMONY);
	box_.say(invite);
	box_
}

/// What is waiting on a human. `GET /fed/joins` answers a bare `Vec<Join>` —
/// not the `DataSlice` every *other* admin listing answers with, which is a
/// difference worth reading off the handler rather than guessing at, and worth
/// asserting rather than falling back over.
fn joins(box_: &Node, cookie: &str) -> Vec<serde_json::Value> {
	let (status, res) = request(box_.ports.auth, "GET", "/fed/joins", None, Some(cookie));
	assert_eq!(status, 200, "listing joins:\n{res}");
	json(&res)
		.as_array()
		.cloned()
		.unwrap_or_else(|| panic!("/fed/joins answers an array of joins:\n{res}"))
}

fn approve(box_: &Node, cookie: &str) -> serde_json::Value {
	let waiting = joins(box_, cookie)
		.into_iter()
		.next()
		.expect("nothing is waiting on a human");
	let id = waiting["id"].as_str().expect("a join carries its id");
	let (status, res) = request(
		box_.ports.auth,
		"POST",
		&format!("/fed/joins/{id}/approve"),
		None,
		Some(cookie),
	);
	assert_eq!(status, 200, "approving {id}:\n{res}");
	json(&res)
}

/// A box's entry in the signed record, **parsed and checked** rather than
/// string-matched: `Doc::from_toml` runs `Doc::check`, so asking this
/// question also asks whether the ceremony signed a record it would then
/// refuse — a blind root, an empty household, nobody dialable.
fn entry(box_: &Node, name: &str) -> common::federation::BoxEntry {
	let body = box_.signed_doc().unwrap()["doc"]
		.as_str()
		.expect("the envelope carries the record's TOML")
		.to_owned();
	common::federation::Doc::from_toml(&body)
		.expect("the signed record parses and passes its own checks")
		.node(name)
		.expect("the record names the box")
		.clone()
}

// ── the ceremony ───────────────────────────────────────────────────────

#[test]
fn a_pasted_invite_and_one_click_enrol_a_second_box() {
	let north = north("enrol");
	let cookie = admin_cookie(&north);
	assert_eq!(north.epoch(), Some(1), "the founding box signs epoch 1");

	let link = invite(&north, &cookie, "member", "south");
	let mut south = joiner("enrol_joiner", &link, &[]);

	// The joiner pins the root key *before* it posts anything: a doc it can't
	// verify is a doc it must refuse, and it has one chance to learn which key
	// to trust.
	assert!(
		until(CEREMONY, || south.file("root.pub").is_file()),
		"the joiner pins the root fingerprint from the invite"
	);
	// …and it does not mint the root secret. Only the root household holds the
	// pen (assumption 4), and a joiner that minted one would be a second family.
	assert!(
		!south.file("root.k").is_file(),
		"a joining box must never hold a root secret"
	);

	// It booked a request and nothing more: redeeming enrols nothing.
	south.wait_for_line("needs to approve", CEREMONY);
	assert_eq!(
		north.epoch(),
		Some(1),
		"redeeming an invite must not move the doc \u{2014} a human signs, not a POST"
	);
	assert!(
		south.file("join.pending").is_file(),
		"the join is on disk, so a reboot resumes instead of re-asking"
	);
	assert!(
		south.epoch().is_none(),
		"a joiner has no doc until the click lands"
	);

	// The click *is* the signature.
	let approved = approve(&north, &cookie);
	assert_eq!(
		north.epoch(),
		Some(2),
		"approving signs exactly one epoch: {approved}"
	);
	assert_eq!(
		approved["tier"], "member",
		"the tier rode inside the invite"
	);
	assert_eq!(
		approved["household"], "south",
		"the box posted its own word, and this one is `south`"
	);

	// And the joiner takes the doc over HTTP, because the wire's handshake
	// wants a doc on both sides and this is the box that has none.
	assert!(
		until(CEREMONY, || south.epoch() == Some(2)),
		"the joiner never received the doc the click signed"
	);
	assert!(
		!south.file("join.pending").is_file(),
		"a completed join clears its own pending file"
	);

	// The doc it accepted is north's, byte for byte, and it names south.
	let (mine, theirs) = (south.signed_doc().unwrap(), north.signed_doc().unwrap());
	assert_eq!(mine["doc"], theirs["doc"], "one doc, not two");
	assert_eq!(
		mine["root"], theirs["root"],
		"the root fingerprint the joiner pinned is the one that signed"
	);
	let body = mine["doc"].as_str().unwrap();
	let name = approved["node"].as_str().unwrap();
	assert!(
		body.contains(name),
		"the doc has to name the box it enrolled: {body}"
	);

	// The record the ceremony wrote: caps as booleans, a share from the
	// grant, the household the box posted, and the door the join carried
	// (FED-11). `entry` parses with `check`, so this also proves the
	// ceremony could not sign a record it would then refuse.
	let enrolled = entry(&south, name);
	assert_eq!(enrolled.household, "south", "the posted word, as carried");
	assert_eq!(
		enrolled.at,
		vec![south.door()],
		"the join posted this box's own door"
	);
	assert!(
		!enrolled.root && !enrolled.blind && !enrolled.mobile,
		"a member grant is neither root nor blind, and rides no flags"
	);
	assert_eq!(enrolled.share, 1, "the grant's weight is the entry's share");

	// And a wire forms with no operator's hand (FED-11): the doc names north's
	// door, so south dials it, and beacons flow both ways from there.
	assert!(
		until(CEREMONY, || {
			north.output().contains(&format!("Wired to {name}"))
				&& south.output().contains("Wired to")
		}),
		"no wire formed after the join \u{2014} nobody had an address to dial, so \
		 nothing that rides the wire will ever arrive:\n{}",
		north.output()
	);
}

/// The other half of promise 13: logging in is light. The same box that took a
/// ceremony to join takes nothing to log into — and a member's login is not a
/// ceremony door.
#[test]
fn a_member_logs_in_without_a_ceremony() {
	let north = north("light");
	let cookie = admin_cookie(&north);
	let (status, res) =
		request(north.ports.auth, "GET", "/fed/invites", None, Some(&cookie));
	assert_eq!(status, 200, "an admin reaches the ceremony list:\n{res}");

	// A capless member: one POST, no approval, no signature, no epoch.
	node::new_member(&north, &cookie, node::GRANDMA.0, node::GRANDMA.1);
	let before = north.epoch();
	let (status, res) = request(
		north.ports.auth,
		"POST",
		"/login",
		Some(&j!({"user": node::GRANDMA.0, "pass": node::GRANDMA.1}).to_string()),
		None,
	);
	assert_eq!(status, 200, "a routine login:\n{res}");
	assert_eq!(
		north.epoch(),
		before,
		"logging in must never touch the doc \u{2014} that is the whole difference \
		 between a ceremony and a login"
	);
}

/// **The household in the record is the joining box's own word.** The admin
/// minted the link saying `south`, because that is where they thought the box
/// would live; the box says `cousins`. The box knows where it lives, so the
/// approval signs `cousins` — and the doc's own `check` is what says the
/// record is still a record.
#[test]
fn the_household_is_the_joiners_own_word_not_the_invites() {
	let north = north("household");
	let cookie = admin_cookie(&north);
	let link = invite(&north, &cookie, "member", "south");

	let mut south = joiner("household_joiner", &link, &[("POOL_HOUSEHOLD", "cousins")]);
	south.wait_for_line("needs to approve", CEREMONY);
	// The approval screen reads `grant.household` off the queue; what it
	// displays has to be what the click signs.
	let waiting = joins(&north, &cookie);
	assert_eq!(
		waiting[0]["grant"]["household"], "cousins",
		"the screen shows the box's own word, not the invite's suggestion: {waiting:?}"
	);
	let approved = approve(&north, &cookie);
	assert_eq!(
		approved["household"], "cousins",
		"the posted household is what the click signed: {approved}"
	);
	assert!(
		until(CEREMONY, || south.epoch() == Some(2)),
		"the joiner takes the record"
	);
	let name = approved["node"].as_str().unwrap();
	assert_eq!(
		entry(&south, name).household,
		"cousins",
		"and the record carries it"
	);
}

/// **The record's invite is three fields, and a box that pasted one joins.**
/// `{root, secret, at?}` has no id, so the root box finds the link by its
/// secret; the booking's id comes back in the join reply, which is what lets
/// the live wait tell a decline from an admin who hasn't clicked. This is the
/// shape `docs/family.md` names, end to end.
#[test]
fn a_three_field_invite_joins_without_an_id() {
	let north = north("spec_blob");
	let cookie = admin_cookie(&north);
	let mint = mint(&north, &cookie, "member", "south");
	let link = j!({
		"root": mint["root"],
		"secret": mint["secret"],
		"at": mint["addrs"][0],
	})
	.to_string();

	let mut south = joiner("spec_blob_joiner", &link, &[]);
	south.wait_for_line("needs to approve", CEREMONY);
	let waiting = joins(&north, &cookie);
	assert_eq!(
		waiting.len(),
		1,
		"the bare secret booked the join: {waiting:?}"
	);
	assert!(
		waiting[0]["id"].as_str().is_some_and(|id| !id.is_empty()),
		"the booking is keyed under the link's real id, never the absent one: {waiting:?}"
	);
	let approved = approve(&north, &cookie);
	assert_eq!(approved["tier"], "member");
	assert!(
		until(CEREMONY, || south.epoch() == Some(2)),
		"a joiner with no id still takes the record by polling /fed/doc:\n{}",
		south.output()
	);
	assert!(!south.file("join.pending").is_file());
}

/// **An address-less invite with no directory says so honestly.** `at?` is
/// optional, and with no directory answering there is nowhere to ask yet:
/// the sentence is `family_client.md`'s, the pending file keeps the secret
/// (so a later run resumes the search instead of asking for the paste a
/// second time), and nothing is booked at the box.
#[test]
fn an_invite_without_an_address_and_no_directory_books_nothing() {
	let north = north("no_addr_invite");
	let cookie = admin_cookie(&north);
	let mint = mint(&north, &cookie, "member", "south");
	// The record's invite, minus the optional address.
	let link = j!({"root": mint["root"], "secret": mint["secret"]}).to_string();

	let mut south = joiner("no_addr_joiner", &link, &[("TALEBOX_DIRECTORY", "0")]);
	let (ok, out) = south.wait_out();
	assert!(
		!ok,
		"there is nowhere to post, so this box must not pretend to join:\n{out}"
	);
	assert!(
		out.contains("nowhere to ask"),
		"the honest sentence is the contract (docs/family_client.md):\n{out}"
	);
	assert!(
		south.file("join.pending").is_file(),
		"the secret has to survive, or the directory road can never resume"
	);
	assert!(
		joins(&north, &cookie).is_empty(),
		"a box with nothing to call booked nothing"
	);
}

/// **A key alone is enough.** The paste carries no address; the joiner asks
/// the directory — this box's own door, which answers `/f/<root>` from the
/// record in force (W1) — verifies the record against the root the invite
/// pinned, and posts to the box it names. No address in the invite, one real
/// join out the far end.
#[test]
fn an_invite_without_an_address_joins_through_a_directory_this_box_serves() {
	let north = north("dir_road");
	let cookie = admin_cookie(&north);
	let mint = mint(&north, &cookie, "member", "south");
	// The record's invite, minus the optional address.
	let link = j!({"root": mint["root"], "secret": mint["secret"]}).to_string();

	let door = north.door();
	let mut south = joiner("dir_road_joiner", &link, &[(
		"TALEBOX_DIRECTORY",
		door.as_str(),
	)]);
	south.wait_for_line("needs to approve", CEREMONY);
	approve(&north, &cookie);
	assert!(
		until(CEREMONY, || south.epoch() == Some(2)),
		"a joiner with no address joins over the directory road:\n{}",
		south.output()
	);
	assert!(!south.file("join.pending").is_file());
}

/// **A join with no address resumes from its pending file.** First run: no
/// address, no directory — the honest sentence, and `join.pending` keeps
/// `{root, secret}`. Second run: the same box, no invite pasted (the secret
/// is the only copy the box needs), the directory now answering; it resolves
/// the record, books, and enrols.
#[test]
fn a_join_with_no_address_resumes_from_its_pending_file() {
	let north = north("resume_dir");
	let cookie = admin_cookie(&north);
	let mint = mint(&north, &cookie, "member", "south");
	let link = j!({"root": mint["root"], "secret": mint["secret"]}).to_string();

	let mut first = joiner("resume_dir_first", &link, &[("TALEBOX_DIRECTORY", "0")]);
	let (ok, out) = first.wait_out();
	assert!(!ok, "nowhere to ask yet, so this run cannot join:\n{out}");
	assert!(out.contains("nowhere to ask"), "{out}");
	assert!(first.file("join.pending").is_file());

	// The directory is reachable now — it was the network, or the box came
	// up — and the paste is behind us: the pending secret is what posts.
	let door = north.door();
	let mut second = Spawn::again(&first)
		.first_boot(true)
		.env("TALEBOX_DIRECTORY", door.as_str())
		.start();
	second.wait_for_line("Resuming your join", CEREMONY);
	second.wait_for_line("needs to approve", CEREMONY);
	approve(&north, &cookie);
	assert!(
		until(CEREMONY, || second.epoch() == Some(2)),
		"the resumed join has to finish without the invite:\n{}",
		second.output()
	);
	assert!(!second.file("join.pending").is_file());
}

// ── the unhappy paths, which are what a polling client cannot tell apart ──

/// A joiner whose approval never lands must say so and stop, not hang. The
/// timeout exists so the failure is a sentence instead of a spinner — the plan
/// puts "nobody stares at a first-boot spinner" in the notification table.
#[test]
fn an_unapproved_join_gives_up_with_a_sentence_and_keeps_its_place() {
	let north = north("unapproved");
	let cookie = admin_cookie(&north);
	let link = invite(&north, &cookie, "blind", "south");

	let mut south = joiner("unapproved_joiner", &link, &[(
		"TALEBOX_JOIN_TIMEOUT_SECS",
		"10",
	)]);
	south.stop_talking();
	let (ok, out) = south.wait_out();
	assert!(!ok, "an unapproved join is a refusal, not a boot");
	assert!(
		out.contains("re-run") || out.contains("Re-run"),
		"the refusal has to say what to do next:\n{out}"
	);
	assert!(
		south.file("join.pending").is_file(),
		"nothing is lost: the next run resumes rather than burning a second invite"
	);
	assert!(
		south.file("root.pub").is_file(),
		"the pinned root survives the timeout too"
	);
}

/// The resumed run, which is the state a human comes back to. It must not
/// re-ask the question, must not need the invite again (the secret is burned),
/// and must re-pin nothing it already has.
#[test]
fn a_reboot_mid_join_resumes_and_still_enrols() {
	let north = north("resume");
	let cookie = admin_cookie(&north);
	let link = invite(&north, &cookie, "member", "south");

	let mut first = joiner("resume_joiner", &link, &[(
		"TALEBOX_JOIN_TIMEOUT_SECS",
		"10",
	)]);
	first.stop_talking();
	first.wait_out();

	// The admin clicks while the box is off, which is the ordinary case.
	approve(&north, &cookie);
	assert_eq!(north.epoch(), Some(2));

	// The same box, a fresh process, no invite pasted — and no question asked,
	// because `join.pending` is on disk.
	let second = Spawn::again(&first).first_boot(true).start();
	assert!(
		until(CEREMONY, || second.epoch() == Some(2)),
		"a resumed join has to finish without the invite, which is single-use:\n{}",
		second.output()
	);
	assert!(
		!second.file("join.pending").exists(),
		"the resumed run clears the pending file it consumed"
	);
}

/// A doc signed by a **different family** is refused by the joiner, not by the
/// door. That is the security property the public `/fed/doc` rests on: the
/// signature is the authentication, so serving a routing table to a stranger
/// is safe and taking one from a stranger is not.
#[test]
fn a_doc_from_a_stranger_is_refused_by_the_box_that_pinned_a_root() {
	let north = north("stranger");
	let cookie = admin_cookie(&north);
	let mut link: serde_json::Value =
		serde_json::from_str(&invite(&north, &cookie, "member", "south")).unwrap();

	// Same invite, a root fingerprint that isn't north's. The secret is still
	// valid, so the *join* is booked and the *doc* is what must be refused —
	// which is the only ordering that proves the signature did the work.
	link["root"] = j!("00".repeat(32));
	let mut south = joiner("stranger_joiner", &link.to_string(), &[(
		"TALEBOX_JOIN_TIMEOUT_SECS",
		"20",
	)]);
	// The redemption has to land before there is anything to approve; the
	// joiner says so itself.
	south.wait_for_line("needs to approve", CEREMONY);
	approve(&north, &cookie);
	south.stop_talking();
	let (ok, out) = south.wait_out();
	assert!(!ok, "a doc that doesn't verify must not boot a box");
	assert!(
		out.contains("verify") || out.contains("root key"),
		"the refusal has to name the pinned key as the thing that said no, or a \
		 family debugs it as a network problem:\n{out}"
	);
	assert!(
		south.epoch().is_none(),
		"nothing from a stranger's doc may reach disk"
	);
}

/// An invite that a box already claimed is a refusal for the next box — the
/// secret named someone, and a register does not hand the name back (W6).
/// The refusal reaches the second box at once, so it never waits out a
/// ceremony that already failed.
#[test]
fn a_claimed_invite_lets_no_second_box_in() {
	let north = north("burned");
	let cookie = admin_cookie(&north);
	let link = invite(&north, &cookie, "member", "south");

	let mut first = joiner("burned_first", &link, &[("TALEBOX_JOIN_TIMEOUT_SECS", "5")]);
	first.stop_talking();
	first.wait_out();

	// A second box, the same invite. The first box's key is the one the
	// secret names now.
	let mut second = joiner("burned_second", &link, &[(
		"TALEBOX_JOIN_TIMEOUT_SECS",
		"120",
	)]);
	second.stop_talking();
	let (ok, out) = second.wait_out();
	assert!(!ok, "a claimed invite cannot enrol a second box");
	assert!(
		out.contains("refused") || out.contains("invite"),
		"a claimed invite must be refused by name, in well under the poll timeout, \
		 or a human waits out a ceremony that already failed:\n{out}"
	);
}

/// A declined join. The admin's "no" is as real as their "yes", and the joiner
/// currently has no way to hear it — this pins what it must do rather than
/// what it does.
#[test]
fn a_declined_join_stops_the_joiner_instead_of_polling_forever() {
	let north = north("declined");
	let cookie = admin_cookie(&north);
	let link = invite(&north, &cookie, "member", "south");
	let mut south = joiner("declined_joiner", &link, &[(
		"TALEBOX_JOIN_TIMEOUT_SECS",
		"120",
	)]);
	south.wait_for_line("needs to approve", CEREMONY);

	let id = joins(&north, &cookie)[0]["id"]
		.as_str()
		.expect("a join to decline")
		.to_owned();
	let (status, res) = request(
		north.ports.auth,
		"DELETE",
		&format!("/fed/joins/{id}"),
		None,
		Some(&cookie),
	);
	assert_eq!(status, 200, "declining {id}:\n{res}");

	south.stop_talking();
	let (ok, out) = south.wait_out();
	assert!(!ok, "a declined box must not boot federated");
	// Honest: "refused" was dropped because it matches the poll timeout's
	// `PoolError::Refused` and chunk's `warn!("Stage journal refused …")` log
	// line \u{2014} neither is a decline reaching the box. A real decline has
	// to say so by name, well inside the poll timeout, or 'no' and 'not yet'
	// are the same event to a human staring at the screen.
	assert!(
		out.contains("declin") || out.contains("no longer"),
		"a decline has to reach the box that is waiting on it, well inside the \
		 poll timeout \u{2014} otherwise 'no' and 'not yet' are the same event:\n{out}"
	);
	assert!(
		!out.contains("hasn't approved this node yet"),
		"the timeout fired \u{2014} the box waited out the poll instead of hearing \
		 the decline. 'no' and 'not yet' are the same event to this box:\n{out}"
	);
}

/// **A join posted at a box that did not mint the link is approved at the
/// root box** (W6: the invite is a pending fact, the claim is a fact, and
/// both ride the live union receiver — no return trip, no coupon to race).
/// The paste points at `south`; `south` claims it; `north` — which minted
/// the link and holds the pen — sees the booking arrive over the wire and
/// signs it.
///
/// **Pending, by the plan's own words** ("printed pending until the live
/// receiver"). Two lane facts keep this from being provable today, both
/// named in `docs/family_directory.md`'s W6 note:
///
/// - a first boot's roster is import-time rows, now also facts (W6), but
/// - C3's seal trims the facts behind its checkpoint when no peer has
///   published liveness (`floor: None`, docs/family_cutover.md §5), so
///   north's founder fact is gone before a joiner could ask for it and
///   north's own union receiver rebuilds a blank founder.
///
/// The in-process half is proven: matrix cell `invite_any_box`, and auth's
/// union cells. W8's `test fed` is the cell that runs this when the trim
/// gate keeps what a joiner needs; `--ignored` runs it by hand meanwhile.
#[test]
#[ignore = "W6's live leg: a box's first seal trims the facts behind its checkpoint \
            with no live floor, so a later joiner cannot receive the founder's \
            roster and the root box cannot list the booking. Re-run once \
            C3's trim keeps what a joiner needs; see docs/family_directory.md."]
fn a_join_posted_at_south_is_approved_at_north() {
	// Three boxes, two unions and a beacon cadence: the honest clock here is
	// minutes, not the one-hop 30s `CEREMONY`.
	const ANY_BOX: Duration = Duration::from_secs(120);
	let north = north("any_box");
	let cookie = admin_cookie(&north);

	// South first joins the ordinary way, so it is a member box that can
	// hold the invite fact — and so the wire is up before the interesting
	// half starts.
	let first = invite(&north, &cookie, "member", "south");
	let mut south = joiner("any_box_south", &first, &[]);
	south.wait_for_line("needs to approve", CEREMONY);
	approve(&north, &cookie);
	assert!(
		until(ANY_BOX, || south.epoch() == Some(2)),
		"south never took the doc that enrolled it:\n{}",
		south.output()
	);

	// The keeper mints east's link, and the paste points at **south**: any
	// box that has folded the invite can claim it.
	let minted = mint(&north, &cookie, "member", "east");
	let link = j!({
		"root": minted["root"],
		"secret": minted["secret"],
		"at": south.door(),
	})
	.to_string();

	// Wait for the live receiver to carry the invite to south before
	// starting east, or east's post would fall through to north and the
	// whole point evaporates. North's own union line is the wire's report:
	// count what it has said, then wait for a *fresh* tick — the invite was
	// minted before this count, so any new cargo carries it.
	//
	// (A login probe at south is not available to wait on: the founder's
	// record is import-time rows, never a `UserNew` fact, so it does not
	// fold there yet. That is a named finding in `docs/family_directory.md`,
	// not this test's subject.)
	let seen = north.output().matches("[union] auth").count();
	assert!(
		until(ANY_BOX, || north.output().matches("[union] auth").count()
			> seen),
		"the live receiver never carried the invite to south:\n{}",
		north.output()
	);

	// East pastes the link, and it lands at south.
	let mut east = joiner("any_box_east", &link, &[]);
	east.wait_for_line("needs to approve", CEREMONY);

	// North learns the booking over the wire — that is the any-box promise.
	let arrived = until(ANY_BOX, || !joins(&north, &cookie).is_empty());
	assert!(
		arrived,
		"the join posted at south never reached north's queue \u{2014} the live \
		 receiver is what carries it"
	);
	assert_eq!(
		north.epoch(),
		Some(2),
		"booking a join moves no epoch: the click is the signature"
	);

	let approved = approve(&north, &cookie);
	assert_eq!(approved["tier"], "member");
	assert_eq!(north.epoch(), Some(3));
	let name = approved["node"].as_str().unwrap();

	// East takes the doc north signed, from the box it posted at.
	assert!(
		until(ANY_BOX, || east.epoch() == Some(3)),
		"east never received the doc the click signed \u{2014} it polls south:\n{}",
		east.output()
	);
	assert!(!east.file("join.pending").is_file());
	assert_eq!(entry(&east, name).household, "south");
}

/// Two boxes redeeming two invites at once end up as two nodes with two names.
/// `Doc::node_name` reads the key's first bytes, so a collision is a real
/// possibility and a silent one: the second enrolment would overwrite the
/// first's entry.
#[test]
fn two_boxes_joining_at_once_become_two_nodes() {
	let north = north("concurrent");
	let cookie = admin_cookie(&north);
	let one = invite(&north, &cookie, "member", "south");
	let two = invite(&north, &cookie, "blind", "east");

	let mut a = joiner("concurrent_a", &one, &[]);
	let mut b = joiner("concurrent_b", &two, &[]);
	a.wait_for_line("needs to approve", CEREMONY);
	b.wait_for_line("needs to approve", CEREMONY);

	let items = joins(&north, &cookie);
	assert_eq!(items.len(), 2, "both redemptions booked: {items:?}");
	let names: Vec<_> = items.iter().map(|v| v["name"].clone()).collect();
	assert_ne!(names[0], names[1], "two boxes must not share a node name");

	approve(&north, &cookie);
	approve(&north, &cookie);
	assert_eq!(
		north.epoch(),
		Some(3),
		"two approvals are two epochs \u{2014} one signature each, never a batch"
	);
	assert!(
		until(CEREMONY, || a.epoch() == Some(3) && b.epoch() == Some(3)),
		"both joiners converge on the doc that enrolled them"
	);
}

/// The tier the human offered is the tier the doc granted. The paste line
/// doesn't carry it (W5 — the grant stays behind the secret, and the joiner
/// learns its tier from the signed record), so the offer is read off the mint
/// the admin's screen received, and then compared with the entry the click
/// signed. A downgrade between offer and signature stays invisible to the box
/// being enrolled unless something compares the two.
#[test]
fn the_tier_the_screen_offers_is_the_tier_the_doc_grants() {
	let north = north("tier");
	let cookie = admin_cookie(&north);
	for (tier, test) in [("blind", "tier_blind"), ("member", "tier_member")] {
		let minted = mint(&north, &cookie, tier, "south");
		assert_eq!(
			minted["grant"]["tier"], tier,
			"the screen shows the tier the human offered: {minted}"
		);
		let link = j!({
			"root": minted["root"],
			"secret": minted["secret"],
			"at": minted["addrs"][0],
		})
		.to_string();

		let mut south = joiner(test, &link, &[]);
		south.wait_for_line("needs to approve", CEREMONY);
		let approved = approve(&north, &cookie);
		assert_eq!(
			approved["tier"], tier,
			"the click has to grant what the invite promised"
		);
		assert!(
			until(CEREMONY, || south.epoch().is_some()),
			"the joiner takes the doc"
		);
		let body = south.signed_doc().unwrap()["doc"]
			.as_str()
			.unwrap()
			.to_owned();
		let name = approved["node"].as_str().unwrap();
		let entry = body
			.split("[boxes.")
			.find(|s| s.starts_with(&format!("{name}]")))
			.unwrap_or_else(|| panic!("the doc should carry an entry for {name}: {body}"));
		let blind = entry.lines().any(|l| l.trim() == "blind = true");
		match tier {
			"blind" => assert!(blind, "a blind holder's entry says so: {entry}"),
			_ => assert!(!blind, "a member's entry isn't blind: {entry}"),
		}
	}
}

fn key_file(box_: &Node) -> Option<Vec<u8>> { std::fs::read(box_.file("family.k")).ok() }

/// Promise 5's other half: *"custody is key possession, chosen at invite
/// time"*. The doc says which tier a node is; the key for that tier has to
/// actually arrive — **the household's key, byte for byte**, not a file of
/// the right name. `ensure_pool` mints a throwaway `family.k` on every joiner
/// before the join, so `is_file()` was true of the wrong key and the
/// member/blind distinction had no teeth (robustness 2026-09-06, FED-1 / P9).
///
/// The key rides the wire sealed to the joiner's node key, and it lands on
/// the joiner's *beacon*: at approval the joiner has no doc, so it is not on
/// the wire yet, and the pen re-sends to any member- or root-tier peer whose
/// beacon shows a different key. A blind holder never gets one — no message
/// is built for it — so its minted key stays what it was.
///
/// No operator signs an address in first: the road the key takes is the one
/// the join itself wrote (FED-11) — north's entry carries its door from first
/// boot, south's carries the one it posted with the join.
#[test]
fn an_enrolled_member_ends_up_holding_the_keys_its_tier_promises() {
	let north = north("keys");
	let cookie = admin_cookie(&north);
	let root_key = key_file(&north).expect("the founding box holds the family key");

	// ── a member ────────────────────────────────────────────────────────
	let link = invite(&north, &cookie, "member", "south");
	let mut south = joiner("keys_joiner", &link, &[]);
	south.wait_for_line("needs to approve", CEREMONY);

	let approved = approve(&north, &cookie);
	// The screen's promise, as data: the family key is named, and it names
	// the wire as the road — not a human with a USB stick (P10).
	let owed = approved["keys"].as_array().cloned().unwrap_or_default();
	let family = owed
		.iter()
		.find(|k| k["key"] == "family.k")
		.unwrap_or_else(|| panic!("a member is owed the family key: {approved}"));
	let how = family["how"].as_str().unwrap_or_default();
	assert!(
		how.contains("wire") && !how.contains("by hand"),
		"the screen has to describe what actually happens: {how}"
	);
	assert!(
		until(CEREMONY, || south.epoch() == Some(2)),
		"the joiner takes the doc"
	);
	assert!(
		key_file(&south).is_some_and(|k| k != root_key),
		"before the wire, a joiner holds the throwaway key first boot minted"
	);
	assert!(
		until(CEREMONY, || key_file(&south).as_deref()
			== Some(&root_key[..])),
		"the doc enrolled this box as a member and the household's family key \
		 never arrived: its family.k is not north's. Nothing it seals can be \
		 read by the family and nothing of the family's can be read here.\n\
		 \u{2014} south \u{2014}\n{}\n\u{2014} north \u{2014}\n{}",
		south.output(),
		north.output()
	);
	assert!(
		south.file("family.k.retired").is_file(),
		"the key it minted is kept beside the household's, so nothing sealed \
		 under it in the meantime went dark"
	);

	// ── a blind holder ──────────────────────────────────────────────────
	let link = invite(&north, &cookie, "blind", "east");
	let mut east = joiner("keys_blind", &link, &[]);
	east.wait_for_line("needs to approve", CEREMONY);
	let approved = approve(&north, &cookie);
	assert!(
		approved["keys"]
			.as_array()
			.is_some_and(|keys| keys.iter().all(|k| k["key"] != "family.k")),
		"a blind holder is promised no family key: {approved}"
	);
	assert!(
		until(CEREMONY, || east.epoch() == Some(3)),
		"the blind joiner takes the doc"
	);
	// Its wire is up for as long as the member's took, and the key still
	// never comes: the message is gated on the tier the signed doc records,
	// so for a blind holder it is never even built.
	assert!(
		!until(std::time::Duration::from_secs(15), || {
			key_file(&east).as_deref() == Some(&root_key[..])
		}),
		"a blind holder received the household's family key \u{2014} it can read \
		 everything it was invited to hold blind"
	);
	assert!(
		key_file(&east).is_some_and(|k| k != root_key),
		"a blind holder keeps the throwaway key it minted"
	);
	assert!(
		!east.file("family.k.retired").is_file(),
		"and never retired it"
	);
}

/// A founder with no road is refused, and no household forms.
///
/// The old shape of this test founded a box told `TALEBOX_ADDR=` (empty:
/// *I have none*), enrolled a joiner that said the same, and watched the
/// wire fail to form: two boxes with no address anywhere used to be a
/// legal — if dark — family (FED-11). The record's `check` no longer allows
/// it: a record needs one box anyone can dial, so the refusal has moved to
/// the genesis, and the sentence names the knob that fixes it.
#[test]
fn a_founder_with_no_address_is_refused_before_a_household_forms() {
	let mut box_ = Spawn::new("join", "no_addr")
		.first_boot(true)
		.interactive()
		.env("TALEBOX_ADDR", "")
		.start();
	box_.wait_for_line("What do we do?", CEREMONY);
	box_.say("1");
	let (ok, text) = box_.wait_out();
	assert!(
		!ok,
		"a record nobody dials is a family nobody reaches, so this boot must \
		 refuse:\n{text}"
	);
	assert!(
		text.contains("[talebox] First boot failed"),
		"the refusal is the last word, not a stack trace:\n{text}"
	);
	assert!(
		text.contains("one box anyone can dial") && text.contains("TALEBOX_ADDR"),
		"and it says what to set, not just what broke:\n{text}"
	);
	assert!(
		!box_.file("pool/fed/doc.json").is_file(),
		"nothing was signed: no record, no fence, no household"
	);
}
