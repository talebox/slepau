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

use node::{founded, json, request, until, Node, Spawn, CEREMONY};
use serde_json::json as j;

mod node;
mod tmp;

/// north: a founding box, past its own first boot, with an admin to click
/// with. The gate is on because the doc it signs at epoch 1 is what the whole
/// ceremony is a diff against, and the founding ceremony is what signs it.
fn north(test: &str) -> Node { founded("join", test, &[]) }

fn admin_cookie(box_: &Node) -> String { node::super_admin(box_, "john12", "john12") }

/// Mints a node invite the way the admin screen does, and hands back the blob
/// `NodeInviteLink.svelte` would put in the QR code — the five fields, built
/// here exactly as that component builds them, so the shape under test is the
/// one a human really pastes.
fn invite(box_: &Node, cookie: &str, tier: &str, household: &str) -> String {
	let (status, res) = request(
		box_.ports.auth,
		"POST",
		"/fed/invites",
		Some(&j!({"grant": {"tier": tier, "household": household}}).to_string()),
		Some(cookie),
	);
	assert_eq!(status, 200, "minting a node invite:\n{res}");
	let mint = json(&res);
	// `addrs` comes from this box's own doc entry, and `Doc::bootstrap` writes
	// none — so a founding box always mints an invite with an empty `addrs`,
	// and the browser's `location.origin` fallback is not a fallback, it is the
	// only source. That is worth asserting rather than working around.
	assert!(
		mint["addrs"]
			.as_array()
			.map(|v| v.is_empty())
			.unwrap_or(true),
		"a founding box has no address in its own doc entry, so the invite \
		 cannot carry one: {mint}"
	);
	j!({
		"addr": box_.door(),
		"root": mint["root"],
		"id": mint["id"],
		"secret": mint["secret"],
		"tier": mint["grant"]["tier"],
	})
	.to_string()
}

/// The joining box: first-boot gate on, `2` for "join an existing household",
/// then the invite. Returns as soon as the join is booked, so the test can go
/// be the admin.
fn joiner(test: &str, invite: &str, extra: &[(&str, &str)]) -> Node {
	let mut spawn = Spawn::new("join", test).first_boot(true).interactive();
	for (key, value) in extra {
		spawn = spawn.env(key, value);
	}
	let mut box_ = spawn.start();
	box_.wait_for_line("Type 1, 2, or 3", CEREMONY);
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

// ── the ceremony ───────────────────────────────────────────────────────

#[test]
fn a_pasted_invite_and_one_click_enrol_a_second_box() {
	let mut north = north("enrol");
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
	assert_eq!(approved["household"], "south");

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
}

/// The other half of promise 13: logging in is light. The same box that took a
/// ceremony to join takes nothing to log into — and a member's login is not a
/// ceremony door.
#[test]
fn a_member_logs_in_without_a_ceremony() {
	let mut north = north("light");
	let cookie = admin_cookie(&north);
	let (status, res) =
		request(north.ports.auth, "GET", "/fed/invites", None, Some(&cookie));
	assert_eq!(status, 200, "an admin reaches the ceremony list:\n{res}");

	// A capless member: one POST, no approval, no signature, no epoch.
	let site = node::site_id(&north, &cookie);
	node::new_member(&north, &cookie, &site, "grandma", "grandma's pass");
	let before = north.epoch();
	let (status, res) = request(
		north.ports.auth,
		"POST",
		"/login",
		Some(&j!({"user": "grandma", "pass": "grandma's pass"}).to_string()),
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

// ── the unhappy paths, which are what a polling client cannot tell apart ──

/// A joiner whose approval never lands must say so and stop, not hang. The
/// timeout exists so the failure is a sentence instead of a spinner — the plan
/// puts "nobody stares at a first-boot spinner" in the notification table.
#[test]
fn an_unapproved_join_gives_up_with_a_sentence_and_keeps_its_place() {
	let mut north = north("unapproved");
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
	let mut north = north("resume");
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
	let mut north = north("stranger");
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

/// An invite that has already been redeemed is a 404, and the joiner has to
/// treat it as fatal rather than as "not yet". The two are the same status code
/// on `/fed/doc` and must not be the same status code here.
#[test]
fn a_burned_invite_is_fatal_and_not_something_to_wait_through() {
	let mut north = north("burned");
	let cookie = admin_cookie(&north);
	let link = invite(&north, &cookie, "member", "south");

	let mut first = joiner("burned_first", &link, &[("TALEBOX_JOIN_TIMEOUT_SECS", "5")]);
	first.stop_talking();
	first.wait_out();

	// A second box, the same invite. The secret burned on the first redemption.
	let mut second = joiner("burned_second", &link, &[(
		"TALEBOX_JOIN_TIMEOUT_SECS",
		"120",
	)]);
	second.stop_talking();
	let (ok, out) = second.wait_out();
	assert!(!ok, "a burned invite cannot enrol a box");
	assert!(
		out.contains("refused") || out.contains("invite"),
		"a spent invite must be refused by name, in well under the poll timeout, \
		 or a human waits out a ceremony that already failed:\n{out}"
	);
}

/// A declined join. The admin's "no" is as real as their "yes", and the joiner
/// currently has no way to hear it — this pins what it must do rather than
/// what it does.
#[test]
fn a_declined_join_stops_the_joiner_instead_of_polling_forever() {
	let mut north = north("declined");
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

/// Two boxes redeeming two invites at once end up as two nodes with two names.
/// `Doc::node_name` reads the key's first bytes, so a collision is a real
/// possibility and a silent one: the second enrolment would overwrite the
/// first's entry.
#[test]
fn two_boxes_joining_at_once_become_two_nodes() {
	let mut north = north("concurrent");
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

/// The tier the human offered is the tier the doc granted. The invite carries
/// it, the screen shows it, and until something compares the two a downgrade
/// between the offer and the signature is invisible to the box being enrolled.
#[test]
fn the_tier_in_the_invite_is_the_tier_the_doc_grants() {
	let mut north = north("tier");
	let cookie = admin_cookie(&north);
	for (tier, test) in [("blind", "tier_blind"), ("member", "tier_member")] {
		let link = invite(&north, &cookie, tier, "south");
		let parsed: serde_json::Value = serde_json::from_str(&link).unwrap();
		assert_eq!(parsed["tier"], tier, "the invite carries the offered tier");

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
			.split(&format!("[nodes.{name}]"))
			.nth(1)
			.unwrap_or_else(|| panic!("the doc should carry an entry for {name}: {body}"));
		let caps = entry.lines().find(|l| l.trim_start().starts_with("caps"));
		match tier {
			"blind" => assert!(
				caps.map(|c| !c.contains("member")).unwrap_or(true),
				"a blind holder must not be granted member caps: {entry}"
			),
			_ => assert!(
				caps.map(|c| c.contains("member")).unwrap_or(false),
				"a member's entry has to carry the member cap: {entry}"
			),
		}
	}
}

/// Promise 5's other half: *"custody is key possession, chosen at invite
/// time"*. The doc says which tier a node is; the keys for that tier have to
/// actually arrive, and `Approved::keys` is the list of what still has to
/// travel. A member that never receives the family key is a member that can
/// read nothing — the doc would say otherwise.
#[test]
fn an_enrolled_member_ends_up_holding_the_keys_its_tier_promises() {
	let mut north = north("keys");
	let cookie = admin_cookie(&north);
	let link = invite(&north, &cookie, "member", "south");
	let mut south = joiner("keys_joiner", &link, &[]);
	south.wait_for_line("needs to approve", CEREMONY);

	let approved = approve(&north, &cookie);
	// The screen's promise, as data: what has to travel, and by what means.
	let owed = approved["keys"].as_array().cloned().unwrap_or_default();
	assert!(
		!owed.is_empty(),
		"a member is owed at least the family key: {approved}"
	);
	assert!(
		until(CEREMONY, || south.epoch().is_some()),
		"the joiner takes the doc"
	);

	for key in &owed {
		let what = key["key"].as_str().unwrap_or_default();
		let file = match what {
			"family.k" => south.file("family.k"),
			"root.pub" => south.file("root.pub"),
			other => south.file(other),
		};
		assert!(
			file.is_file(),
			"the doc enrolled this box as a member and '{what}' never arrived. \
			 `Approved::keys` names it as owed, and nothing delivers it: \
			 `Ceremony::with_wire` has no production caller, so `delivered` is \
			 always false and the admin screen always says 'copy it by hand'"
		);
	}
}
