//! The doorbell, and the phone's end of it.
//!
//! A sleeping device is woken by an empty POST to an address it registered
//! (`common::push`). There is nothing in the wake to read — no title, no
//! sender, no count — so everything a person ends up hearing is composed
//! right here, out of the views the node answers with once we're awake.
//! That is the whole privacy promise: not a discipline to audit, just a
//! sender with no body parameter (docs/notifications.md).
//!
//! What the wake does, in order: connect → wait for `Online` → walk the
//! mirror → diff → one sentence per row → sleep. **No foreground service,
//! no sticky notice, no socket held**: the node holds the state, and this
//! is a doorbell, not a wire.
//!
//! Two shapes of process ring it, and both end here:
//!
//! - **Cold** — Android started us only to deliver the push. There is no
//!   window, no `AppHandle`, no runtime; we open the shell ourselves, carry
//!   the one read-only wire the look reads (tavla's sidebar, for a room that
//!   turned unread — `crate::notify::chat_items`), look once, and let it all
//!   drop.
//! - **Warm** — the app is up but the member isn't looking at it. Then the
//!   core is already connected and already keeping a told-set, so we use
//!   *those* ([`crate::core::live`], [`crate::notify::speaker`]): a second
//!   journal over the same file is the one thing this shell may never do.
//!
//! Nothing here speaks. It hands back what would be said, and the OS
//! channel on the other side of the JNI door says it — which is also why
//! `Quiet` is the right deliverer on a phone and always was.

use std::{
	path::{Path, PathBuf},
	sync::Arc,
	time::Duration,
};

use client::secret::TokenStore;
use log::{debug, info};
use serde::{Deserialize, Serialize};

use crate::{
	core::Shell,
	notify::{Item, Kind, Notice, Notify, Quiet},
};

/// The lane we speak: UnifiedPush, the de-googled one. `webpush` and
/// `apns` are named in the design and are not built.
pub const UNIFIEDPUSH: &str = "unifiedpush";

/// How long a doorbell waits for the node before giving up on it.
///
/// A wake that can't reach home says nothing: the next open is the truth,
/// which is exactly the floor this whole feature sits on. Ten seconds
/// because that is roughly what a phone will give a push before it stops
/// caring — the distributor's own wake lock is ten, `Doorbell` takes a
/// longer one of its own for the walk that follows, and neither is worth
/// spending on a node that is plainly not there.
pub const PATIENCE: Duration = Duration::from_secs(10);

/// Where this device asked to be woken.
///
/// A capability URL and the distributor that minted it, which is the same
/// pair auth keeps against the device entry. Anyone holding the URL can
/// ring this phone and do nothing else with it, since the wake carries
/// nothing.
///
/// It lives at the root of the data dir, beside `device.key` and not under
/// `nodes/`: one distributor rings one phone, whichever household that
/// phone happens to be pointed at.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Registration {
	pub kind: String,
	pub endpoint: String,
}

fn path(data: &Path) -> PathBuf { data.join("push.json") }

/// What this device last registered, if anything. Nothing is not a
/// failure: no distributor installed is the ordinary case, and it means
/// the phone catches up on open exactly as it did before any of this.
pub fn registered(data: &Path) -> Option<Registration> {
	let text = std::fs::read_to_string(path(data)).ok()?;
	serde_json::from_str(&text).ok()
}

/// Remembers a wake-up address, or forgets it (`None`).
///
/// Forgetting is half the feature: enrolment happens at every login and
/// sends `push: null` when there is nothing here, so a distributor that
/// was uninstalled turns the wakes off by itself
/// (docs/notifications.md, "Endpoints ride device enrollment").
pub fn register(data: &Path, registration: Option<&Registration>) {
	let path = path(data);
	let wrote = match registration {
		Some(reg) => serde_json::to_string(reg)
			.map_err(|err| err.to_string())
			.and_then(|text| {
				std::fs::create_dir_all(data)
					.and_then(|()| std::fs::write(&path, text))
					.map_err(|err| err.to_string())
			}),
		None => match std::fs::remove_file(&path) {
			Err(err) if err.kind() != std::io::ErrorKind::NotFound => Err(err.to_string()),
			_ => Ok(()),
		},
	};
	if let Err(err) = wrote {
		// Best-effort like everything else on this path: the cost is a
		// phone that isn't rung, never a note.
		debug!("Couldn't keep this device's wake-up address: {err}");
	}
}

/// A distributor handed this phone an address, or took one away.
///
/// Enrolment is a login's job, and a login is a long way off for somebody
/// who is already signed in — so when there is a session in hand, the node
/// is told at once. Cold, there is nobody to tell it with, and the next
/// time the app opens carries it.
pub async fn remember(data: PathBuf, kind: String, endpoint: String) {
	crate::init_logging();
	let registration =
		(!endpoint.is_empty() && !kind.is_empty()).then_some(Registration { kind, endpoint });
	register(&data, registration.as_ref());
	let Some(shell) = crate::core::live() else {
		return;
	};
	let Some(token) = shell.token().get() else {
		return;
	};
	crate::http::enroll(shell, token).await;
}

/// One pass: connect, look, and hand back what is worth saying.
///
/// `in_front` is the member actually looking at the app — the phone's
/// answer to [`crate::notify::in_front`], which only a window can answer
/// and a wake has none. In front means the told-set still moves and
/// nothing is said, because they already know.
///
/// The returned notices are **not** delivered here. On a phone the
/// deliverer is `Quiet` by design: the OS channel speaks, and it lives on
/// the other side of the JNI door.
pub async fn once(data: PathBuf, in_front: bool) -> Vec<Notice> {
	// A cold wake runs neither `run()` nor anything else that installs a
	// logger, so this does: the `info!` lines below are the phone-side
	// half's only witness, and on Android they land in logcat
	// (`crate::init_logging`).
	crate::init_logging();
	// The same one TLS stack the rest of the app dials with. A cold wake
	// has run none of `run()`'s setup, and rustls refuses to guess.
	rustls::crypto::ring::default_provider()
		.install_default()
		.ok();

	let (shell, ours) = match crate::core::live() {
		Some(shell) => (shell, false),
		None => (Arc::new(Shell::open(data)), true),
	};
	// A doorbell's own account of itself, at `info` because it is the only
	// witness a phone-side silence has (see `notify::chat_items`).
	info!(
		"Doorbell: a {} look, in front: {}.",
		if ours { "cold" } else { "warm" },
		in_front
	);
	// Signed out says nothing at all — the budget's first rule, and there
	// is nothing a signed-out device could be told about anyway.
	if shell.token().get().is_none() {
		return Vec::new();
	}
	// Warm, the wire may be counting out a backoff that grew while the
	// phone was frozen; a doorbell is a good reason to try again now.
	if !ours {
		for handle in shell.handles() {
			handle.poke();
		}
	}
	if !shell.start_alone(PATIENCE).await {
		// `info`, not `debug`: a wake nobody answered is a phone that was
		// rung and stayed silent, and that is worth being able to read in a
		// log rather than guess at from a phone (owner, 2026-10-05: *why
		// does this feel like a maze*).
		info!("Doorbell: nobody answered the door; the next open will catch up.");
		return Vec::new();
	}

	// One told-set per process or none. A second one over the same
	// `notices.json` would forget what the first remembered, and the member
	// would hear the same sentence twice.
	let notify = match crate::notify::speaker() {
		Some(live) => live,
		None => {
			let notify = Arc::new(Notify::new(Box::new(Quiet)));
			notify.point_at(shell.notices());
			notify
		},
	};

	let mut said = Vec::new();
	// Shared with you. A device that has never walked holds nothing, so
	// everything it finds is "new" — that is a first sync, not news.
	let (fresh, baseline) = crate::core::walk_alone(&shell).await;
	said.extend(budget(&notify, Kind::Shared, fresh, in_front || baseline));
	// The inbox, rise-only.
	let copies = crate::notify::conflict_items(&shell).await;
	said.extend(budget(&notify, Kind::Conflict, copies, in_front));
	// A room that turned unread (`docs/tavla.md` §6). The look itself knows a
	// first look when it sees one — a device that has never looked at a sidebar
	// bubbles nothing — and it reads the row's own memory, so this process's own
	// ping, which said nothing, leaves the wake its news
	// (`crate::notify::Notify::chat_look`).
	let rooms = crate::notify::chat_items(&shell, &notify).await;
	said.extend(budget(&notify, Kind::Chats, rooms, in_front));
	// No wake is ever spent on a release, but a phone that is awake anyway
	// may as well ask (docs/notifications.md).
	let release = crate::notify::update_item(&shell).await;
	said.extend(budget(
		&notify,
		Kind::Update,
		release.into_iter().collect(),
		in_front,
	));

	shell.cache_flush();
	info!("Doorbell: {} notice(s) to say.", said.len());
	// …and sleep. Only ours to close: a warm process's wire belongs to the
	// app, and the app is still using it.
	if ours {
		for handle in shell.handles() {
			handle.shutdown();
		}
	}
	said
}

/// One row through the budget, immediately — a doorbell has no two seconds
/// to hold a window open in, and everything it found arrived at once
/// anyway.
///
/// `quiet` marks told and says nothing: the first sync, and the app sitting
/// in front of the member. Both are cases where they already know, and a
/// told-set that didn't move would say it the moment they looked away.
fn budget(notify: &Notify, kind: Kind, items: Vec<Item>, quiet: bool) -> Option<Notice> {
	if quiet {
		notify.hush(kind, &items);
		return None;
	}
	notify.offer(kind, items);
	// Flushed whatever `offer` answered: a window the running app had open
	// on this row is one more thing to say in the same sentence, not a
	// second bubble behind ours.
	notify.flush(kind)
}

/// What the other side of the door reads: the same JSON line
/// `app_headless` prints, in a list. One shape for every consumer, so the
/// Kotlin and the test lane can never drift into two vocabularies.
pub fn records(said: &[Notice]) -> String {
	let rows: Vec<serde_json::Value> = said.iter().map(Notice::record).collect();
	serde_json::to_string(&rows).unwrap_or_else(|_| "[]".to_owned())
}

/// Android's end of the doorbell.
///
/// Three plain functions, called from `Wake.kt` — no Tauri, no window, no
/// runtime in scope, because the push arrives on a service thread that
/// knows about none of those. Everything above this line is ordinary Rust
/// and tested as such; this is the glue, and it is deliberately the
/// smallest surface Android can be handed.
#[cfg(target_os = "android")]
pub mod android {
	use std::{panic::AssertUnwindSafe, path::PathBuf};

	use tauri::wry::prelude::{JClass, JNIEnv, JString, jboolean, jstring};

	use super::{once, records, remember};

	/// Never lets a panic cross back into Java: unwinding through a JNI
	/// frame is undefined, and a phone aborting because a cache file
	/// wouldn't open is far worse than a doorbell nobody answered.
	fn guarded<T>(f: impl FnOnce() -> T) -> Option<T> {
		std::panic::catch_unwind(AssertUnwindSafe(f)).ok()
	}

	/// A runtime for the length of one wake, and not a moment longer.
	/// Dropping it is what "sleep" means: every wire it spawned goes with
	/// it.
	fn briefly<T>(work: impl std::future::Future<Output = T>) -> Option<T> {
		let runtime = tokio::runtime::Builder::new_current_thread()
			.enable_all()
			.build()
			.ok()?;
		Some(runtime.block_on(work))
	}

	fn text(env: &mut JNIEnv, value: &JString) -> Option<String> {
		env.get_string(value).ok().map(Into::into)
	}

	/// `Wake.pass(dataDir, inFront)` — the doorbell itself. Answers with
	/// the sentences worth saying, as a JSON list; `[]` for every way this
	/// can come to nothing, because failures say nothing, ever.
	#[unsafe(no_mangle)]
	pub extern "system" fn Java_dev_talebox_app_Wake_pass<'a>(
		mut env: JNIEnv<'a>,
		_class: JClass<'a>,
		data: JString<'a>,
		in_front: jboolean,
	) -> jstring {
		let data = text(&mut env, &data);
		let quiet = in_front != 0;
		let said = data
			.and_then(|data| {
				guarded(move || briefly(async move { records(&once(data.into(), quiet).await) }))
			})
			.flatten()
			.unwrap_or_else(|| "[]".to_owned());
		env
			.new_string(said)
			.map(|s| s.into_raw())
			.unwrap_or(std::ptr::null_mut())
	}

	/// `Wake.endpoint(dataDir, kind, endpoint)` — a distributor handed this
	/// phone an address, or took it away (an empty one).
	#[unsafe(no_mangle)]
	pub extern "system" fn Java_dev_talebox_app_Wake_endpoint<'a>(
		mut env: JNIEnv<'a>,
		_class: JClass<'a>,
		data: JString<'a>,
		kind: JString<'a>,
		endpoint: JString<'a>,
	) {
		let (Some(data), Some(kind), Some(endpoint)) = (
			text(&mut env, &data),
			text(&mut env, &kind),
			text(&mut env, &endpoint),
		) else {
			return;
		};
		guarded(move || briefly(remember(PathBuf::from(data), kind, endpoint)));
	}

	/// `Wake.open(path)` — a bubble was tapped. The path is one of the
	/// shell's own; `bridge.js` turns it into an `<a>` click so the
	/// delegator swaps the island as well as the URL.
	#[unsafe(no_mangle)]
	pub extern "system" fn Java_dev_talebox_app_Wake_open<'a>(
		mut env: JNIEnv<'a>,
		_class: JClass<'a>,
		path: JString<'a>,
	) {
		let Some(path) = text(&mut env, &path) else {
			return;
		};
		guarded(move || crate::notify::open(&path));
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn dir(name: &str) -> PathBuf {
		let dir =
			std::env::temp_dir().join(format!("talebox_wake_{name}_{}", std::process::id()));
		std::fs::remove_dir_all(&dir).ok();
		std::fs::create_dir_all(&dir).unwrap();
		dir
	}

	#[test]
	fn an_address_is_remembered_and_can_be_taken_back() {
		let data = dir("address");
		// Nothing registered is the ordinary case, not a failure
		assert!(registered(&data).is_none());

		let reg = Registration {
			kind: UNIFIEDPUSH.to_owned(),
			endpoint: "https://ntfy.example/UPxxxx".to_owned(),
		};
		register(&data, Some(&reg));
		assert_eq!(registered(&data).as_ref(), Some(&reg));

		// The distributor went away: forgetting is what makes the next
		// login withdraw, so it has to leave nothing behind
		register(&data, None);
		assert!(registered(&data).is_none());
		// …and forgetting what was never there is not an error either
		register(&data, None);
		assert!(registered(&data).is_none());
		std::fs::remove_dir_all(&data).ok();
	}

	#[test]
	fn a_wake_up_address_is_the_two_words_auth_stores() {
		// The node reads `{kind, endpoint}` and nothing else
		// (docs/notifications.md, "Endpoints ride device enrollment"); a
		// third word here would be silently dropped there.
		let reg = Registration {
			kind: UNIFIEDPUSH.to_owned(),
			endpoint: "https://ntfy.example/UPxxxx".to_owned(),
		};
		let wire: serde_json::Value =
			serde_json::from_str(&serde_json::to_string(&reg).expect("a registration is json"))
				.unwrap();
		assert_eq!(wire["kind"], "unifiedpush");
		assert_eq!(wire["endpoint"], "https://ntfy.example/UPxxxx");
		assert_eq!(wire.as_object().unwrap().len(), 2);
	}

	fn shared(id: &str, who: &str) -> Item {
		Item {
			key: id.to_owned(),
			what: "Groceries".to_owned(),
			who: Some(who.to_owned()),
			path: crate::notify::note_path(id),
			by_box: false,
			named: true,
		}
	}

	/// One room, a dot.
	const READ: &str =
		r#"[{"id":"c","title":"the kitchen","unread":false,"members":["me","Anna"]}]"#;

	/// The same room with a person's last word in it, unread.
	const WROTE: &str = r#"[{"id":"c","title":"the kitchen","unread":true,
		"members":["me","Anna"],
		"last":{"author":"anna","name":"Anna","preview":"…","at":1}}]"#;

	/// Groceries, a dot — and the box's own last word in it, unread.
	const GROCERIES: &str =
		r#"[{"id":"g","title":"Groceries","unread":false,"members":["me","anna"]}]"#;
	const LYRA: &str = r#"[{"id":"g","title":"Groceries","unread":true,
		"members":["me","anna"],
		"last":{"author":"assistant","name":"Lyra","preview":"…","at":1}}]"#;

	/// Three rooms, dots — and the same three with something new in each.
	const THREE_READ: &str = r#"[
		{"id":"a","title":"Groceries","unread":false,"members":["me","anna"]},
		{"id":"b","title":"the kitchen","unread":false,"members":["me","anna"]},
		{"id":"c","title":"Trip","unread":false,"members":["me","anna"]}
	]"#;
	const THREE_UNREAD: &str = r#"[
		{"id":"a","title":"Groceries","unread":true,"members":["me","anna"],
		 "last":{"author":"assistant","name":"Lyra","preview":"…","at":3}},
		{"id":"b","title":"the kitchen","unread":true,"members":["me","anna"],
		 "last":{"author":"anna","name":"Anna","preview":"…","at":2}},
		{"id":"c","title":"Trip","unread":true,"members":["me","anna"],
		 "last":{"author":"anna","name":"Anna","preview":"…","at":1}}
	]"#;

	/// A budget that has looked once already: a first look is a first sync
	/// (`crate::notify::Notify::chat_look`), so what follows it is a rise.
	fn looked_at(first: &str) -> Notify {
		let notify = Notify::new(Box::new(Quiet));
		assert!(notify.chat_look(first).is_empty(), "a first look says nothing");
		notify
	}

	#[test]
	fn a_doorbell_says_it_once_and_not_at_all_when_youre_looking() {
		let notify = Notify::new(Box::new(Quiet));
		let said = budget(
			&notify,
			Kind::Shared,
			vec![shared("babab_dabab", "anna")],
			false,
		)
		.expect("a sentence");
		assert_eq!(said.title, "anna shared a note with you.");
		// A second wake about the same note: the told-set already moved
		assert!(
			budget(
				&notify,
				Kind::Shared,
				vec![shared("babab_dabab", "anna")],
				false
			)
			.is_none()
		);
		// And one the member is looking at says nothing, but is still
		// marked told — or it would be said the moment they look away
		assert!(
			budget(
				&notify,
				Kind::Shared,
				vec![shared("babab_dabad", "anna")],
				true
			)
			.is_none()
		);
		assert!(
			budget(
				&notify,
				Kind::Shared,
				vec![shared("babab_dabad", "anna")],
				false
			)
			.is_none()
		);
	}

	#[test]
	fn nothing_worth_saying_is_no_sentence() {
		let notify = Notify::new(Box::new(Quiet));
		assert!(budget(&notify, Kind::Shared, Vec::new(), false).is_none());
		assert!(budget(&notify, Kind::Conflict, Vec::new(), false).is_none());
	}

	#[test]
	fn the_door_hands_back_the_lanes_own_lines() {
		// The Kotlin reads exactly what `app_headless` prints — one shape,
		// so the phone and the test lane can't drift into two vocabularies.
		let notify = Notify::new(Box::new(Quiet));
		let said: Vec<Notice> = budget(
			&notify,
			Kind::Shared,
			vec![shared("babab_dabab", "anna")],
			false,
		)
		.into_iter()
		.collect();
		let rows: serde_json::Value = serde_json::from_str(&records(&said)).unwrap();
		assert_eq!(rows[0]["event"], "notice");
		assert_eq!(rows[0]["kind"], "shared");
		assert_eq!(rows[0]["id"], "talebox-shared");
		assert_eq!(rows[0]["title"], "anna shared a note with you.");
		assert_eq!(rows[0]["path"], "/app/chunk/edit/babab_dabab");
		// Nothing to say is an empty list, never a null or a bare string
		assert_eq!(records(&[]), "[]");
	}

	/// The cold look's room row, end to end but for the wire: what
	/// `crate::notify::chat_items` hands the wake off this device's own memory,
	/// through the one budget a doorbell has (`docs/tavla.md` §6).
	#[test]
	fn a_cold_wake_names_the_rooms_that_turned_unread() {
		// One room: the sentence names the room and the voice.
		let notify = looked_at(READ);
		let rooms = notify.chat_look(WROTE);
		let said = budget(&notify, Kind::Chats, rooms, false).expect("a sentence");
		assert_eq!(said.title, "Anna wrote in the kitchen.");
		assert_eq!(said.path, crate::notify::chat_path("c"));

		// …and the box's own last word reads "finished".
		let notify = looked_at(GROCERIES);
		let rooms = notify.chat_look(LYRA);
		let said = budget(&notify, Kind::Chats, rooms, false).expect("a sentence");
		assert_eq!(said.title, "Lyra finished in Groceries.");

		// Three rooms: counted, and the click lands on the chat itself.
		let notify = looked_at(THREE_READ);
		let rooms = notify.chat_look(THREE_UNREAD);
		assert_eq!(rooms.len(), 3);
		let said = budget(&notify, Kind::Chats, rooms, false).expect("a sentence");
		assert_eq!(said.title, "3 chats have new messages.");
		assert_eq!(said.path, crate::notify::tavla_path());
	}

	/// **Never a storm, and never a word in front.** A device that has never
	/// looked at a sidebar meets every room as a dot; and a wake that finds the
	/// member looking says nothing — the request itself is what advances the
	/// watermark — while remembering, so the same unread spell is never said to
	/// them the moment they look away.
	#[test]
	fn a_cold_wake_a_device_never_met_and_one_in_front_say_nothing() {
		// A device that has never looked: a first look is a first sync.
		let fresh = Notify::new(Box::new(Quiet));
		assert!(fresh.chat_look(WROTE).is_empty());
		assert!(budget(&fresh, Kind::Chats, Vec::new(), false).is_none());

		// In front: the risen room still goes through the budget, and stays quiet.
		let notify = looked_at(READ);
		let risen = notify.chat_look(WROTE);
		assert_eq!(risen.len(), 1);
		assert!(budget(&notify, Kind::Chats, risen, true).is_none());
		// …and the memory moved with it.
		assert!(notify.chat_look(WROTE).is_empty());
	}

	#[tokio::test]
	async fn a_signed_out_phone_is_never_woken_into_saying_anything() {
		// No node, no token: a doorbell here has nothing to look at and
		// must not fall over trying.
		let data = dir("signed_out");
		assert!(once(data.clone(), false).await.is_empty());
		std::fs::remove_dir_all(&data).ok();
	}
}
