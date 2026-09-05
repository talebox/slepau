//! **M5's accept flow, end to end** (docs/lanli.md "Proposals", docs/
//! anchor.md M5): a real box, a real lanli beside it, a real ingest — then
//! the whole filing-room loop exactly as `web/apps/media/filing.js` runs
//! it, front door and all:
//!
//! 1. lanli derives proposals from real judgments over the fixture (tier-1
//!    dates: EXIF and name — zero model tokens);
//! 2. the user accepts via lanli's door (`POST /lanli/proposals/accept`)
//!    and gets ops back — **lanli executes nothing**;
//! 3. THIS test runs those ops against media's `tree/` doors with the
//!    user's own token, like the inbox UI does;
//! 4. the files gain names under `tree/` — and keep their `hosts/` spots,
//!    because provenance never moves;
//! 5. `POST /media/tree/undo {seqs}` puts the tree back whole;
//! 6. `POST /lanli/proposals/undone` — and the librarian never proposes
//!    the same thing again, sweep after sweep.
//!
//! Every call crosses the **front door** — which is the routing decision
//! this wave made (config/routes.toml: lanli in `[front].slepau`) proven
//! live, not just rendered.

use std::{fs, time::Duration};

use serde_json::{Value, json};

use crate::{
	ingest::{dacru_at, hostname, put, sign_in},
	lanli::{JPEG, ask, lanli_at, magic, tiff_with_taken},
	mount_hosts::door_config,
	node::{self, Node, Spawn, json as body_of, poll, request},
	tmp::TmpDir,
};

/// The pipeline's settle bound — ingest, probe pass, a sweep or two.
const SETTLE: Duration = Duration::from_secs(120);

/// One authenticated call at the box's front door.
fn front(
	box_: &Node,
	method: &str,
	path: &str,
	body: Option<&str>,
	cookie: &str,
) -> (u16, String) {
	request(box_.ports.web, method, path, body, Some(cookie))
}

/// Walks `/`-separated components down media's tree through the front
/// door, the way the mount does. `None` when any step isn't there.
fn tree_walk(
	rt: &tokio::runtime::Runtime,
	box_: &Node,
	cookie: &str,
	comps: &[&str],
) -> Option<client::hosts::Row> {
	let token = node::token_of(cookie);
	let cfg = door_config(box_);
	let mut row: Option<client::hosts::Row> = None;
	for comp in comps {
		let parent = row
			.as_ref()
			.map(|r| r.id.clone())
			.unwrap_or_else(|| client::hosts::ROOT.into());
		row = rt
			.block_on(client::hosts::lookup(&cfg, Some(token), &parent, comp))
			.expect("the node answers");
		row.as_ref()?;
	}
	row
}

#[test]
fn an_accepted_proposal_files_undoes_and_never_returns() {
	// The librarian's socket is allocated first, so the box's front door
	// can be told where /lanli/* lives before it boots
	let lanli_port = node::free_port();
	let box_ = Spawn::new("filing", "accept")
		.env("LANLI_SOCKET", format!("127.0.0.1:{lanli_port}"))
		.start();
	let cookie = node::super_cookie(&box_);
	let scratch = TmpDir::new("filing", "accept_home");
	// The hand path is the lane: with receipts on, the librarian would file
	// the dates itself before anyone could accept them
	let mut librarian = lanli_at(&box_, &scratch.join("librarian"), lanli_port, &[(
		"LANLI_FILE",
		"0".into(),
	)]);

	// Two photos only a real judgment can date: EXIF says 2019-07, the
	// name says 2021-06 — mtime says today for both
	let root = scratch.join("home");
	fs::create_dir_all(&root).unwrap();
	let tif = tiff_with_taken("2019:07:04 12:30:00");
	put(&root, "camera/shot.tif", &tif);
	let wa = magic(JPEG, "whatsapp_filing");
	put(&root, "camera/IMG-20210613-WA0001.jpg", &wa);
	let root = root.canonicalize().unwrap();

	let data = scratch.join("dacru");
	sign_in(&data, &box_, &cookie);
	let (ok, out) = dacru_at(&data, &root).wait_out();
	assert!(ok, "the ingest finishes clean:\n{out}");

	let rt = tokio::runtime::Builder::new_multi_thread()
		.enable_all()
		.build()
		.unwrap();

	// 1. Real judgments become one answerable group — read through the
	// front door, like the inbox does
	let groups = poll(SETTLE, Duration::from_millis(500), || {
		let (status, res) = front(&box_, "GET", "/lanli/proposals", None, &cookie);
		if status != 200 {
			return None;
		}
		let groups = body_of(&res);
		let dates = groups
			.as_array()?
			.iter()
			.find(|g| g["batch"] == json!("dates"))?
			.clone();
		(dates["count"] == json!(2)).then_some(dates)
	});
	let Some(dates) = groups else {
		librarian.child.kill().ok();
		panic!(
			"the dates group never derived.\n— lanli said —\n{}\n— the box said —\n{}",
			librarian.out.lock().unwrap(),
			box_.output()
		);
	};
	assert_eq!(
		dates["why"],
		json!("Filed by the day they were taken."),
		"an inbox row is answerable: {dates}"
	);

	// 2. Accept the group — lanli flips state and answers ops, moves nothing
	let (status, res) = front(
		&box_,
		"POST",
		"/lanli/proposals/accept",
		Some(&json!({ "batch": "dates" }).to_string()),
		&cookie,
	);
	assert_eq!(status, 200, "the accept door answers:\n{res}");
	let accepted = body_of(&res);
	assert_eq!(accepted["count"], json!(2));
	let ids: Vec<String> = accepted["ids"]
		.as_array()
		.unwrap()
		.iter()
		.map(|v| v.as_str().unwrap().to_owned())
		.collect();
	// …and nothing moved yet: accepting is a state flip, not an action
	assert!(
		tree_walk(&rt, &box_, &cookie, &["tree", "photos"]).is_none(),
		"lanli never executes — the tree is untouched until the user's ops run"
	);

	// 3. The caller (this test, the way filing.js does) runs the ops with
	// the user's own token; every door answers the seqs the undo takes
	let mut seqs: Vec<u64> = Vec::new();
	for op in accepted["ops"].as_array().unwrap() {
		let door = op["door"].as_str().unwrap();
		let (status, res) = front(
			&box_,
			"POST",
			&format!("/media/tree/{door}"),
			Some(&op["body"].to_string()),
			&cookie,
		);
		if door == "mkdir" && status == 409 {
			continue; // the folder existing is the goal, not the act
		}
		assert_eq!(status, 200, "{door} {}:\n{res}", op["body"]);
		seqs.extend(
			body_of(&res)["seqs"]
				.as_array()
				.into_iter()
				.flatten()
				.filter_map(Value::as_u64),
		);
	}
	assert!(
		!seqs.is_empty(),
		"the ops journaled — the undo has a handle"
	);

	// 4. The files sit under tree/, named by their dates…
	let shot = tree_walk(&rt, &box_, &cookie, &[
		"tree", "photos", "2019", "07", "shot.tif",
	])
	.expect("the EXIF date filed the photo under tree/photos/2019/07");
	assert_eq!(
		shot.blake3.as_deref(),
		Some(blake3::hash(&tif).to_hex().as_str()),
		"the link names the exact content"
	);
	assert!(
		tree_walk(&rt, &box_, &cookie, &[
			"tree",
			"photos",
			"2021",
			"06",
			"IMG-20210613-WA0001.jpg"
		],)
		.is_some(),
		"the name date filed the phone photo under 2021/06"
	);
	// …and still under hosts/ — provenance never moves
	let mut hosts_path = vec!["hosts".to_string(), hostname()];
	hosts_path.extend(root.components().filter_map(|c| match c {
		std::path::Component::Normal(v) => Some(v.to_string_lossy().into_owned()),
		_ => None,
	}));
	hosts_path.extend(["camera".into(), "shot.tif".into()]);
	let comps: Vec<&str> = hosts_path.iter().map(String::as_str).collect();
	assert!(
		tree_walk(&rt, &box_, &cookie, &comps).is_some(),
		"hosts/ still holds the machine's own record of the file"
	);

	// 5. The undo: one POST with the very seqs the ops answered
	let (status, res) = front(
		&box_,
		"POST",
		"/media/tree/undo",
		Some(&json!({ "seqs": seqs }).to_string()),
		&cookie,
	);
	assert_eq!(status, 200, "the undo takes the batch whole:\n{res}");
	assert!(
		tree_walk(&rt, &box_, &cookie, &["tree", "photos"]).is_none(),
		"the tree is restored — the links and their folders came back out"
	);
	assert!(
		tree_walk(&rt, &box_, &cookie, &comps).is_some(),
		"…and hosts/ never flinched"
	);

	// 6. Tell the librarian it was wrong, and hold it to remembering that
	let (status, res) = front(
		&box_,
		"POST",
		"/lanli/proposals/undone",
		Some(&json!({ "ids": ids }).to_string()),
		&cookie,
	);
	assert_eq!(status, 200, "the undone door flips the rows:\n{res}");
	let (status, res) = front(
		&box_,
		"GET",
		&format!("/lanli/proposals/{}", ids[0]),
		None,
		&cookie,
	);
	assert_eq!(status, 200, "{res}");
	assert_eq!(
		body_of(&res)["state"],
		json!("undone"),
		"the row remembers the human said wrong"
	);

	// Never re-proposed: wait out a whole fresh sweep + pass (the files
	// are back out of tree/, so the derivation *would* re-state them if
	// the undone rows didn't hold), then look again
	let before = ask(&rt, librarian.port, &cookie, "status").unwrap()["last_sweep"]["when"]
		.as_u64()
		.unwrap();
	poll(SETTLE, Duration::from_millis(500), || {
		let status = ask(&rt, librarian.port, &cookie, "status").ok()?;
		(status["last_sweep"]["when"].as_u64()? > before).then_some(())
	})
	.expect("another sweep comes around");
	let (status, res) = front(&box_, "GET", "/lanli/proposals", None, &cookie);
	assert_eq!(status, 200);
	assert!(
		!body_of(&res)
			.as_array()
			.unwrap()
			.iter()
			.any(|g| g["batch"] == json!("dates")),
		"an undone proposal is never re-proposed:\n{res}"
	);
}
