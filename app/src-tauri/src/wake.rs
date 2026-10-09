//! The doorbell, and the phone's end of it.
//!
//! A sleeping device is woken by an empty POST to an address it registered
//! (`common::push`). There is nothing in the wake to read — no title, no
//! sender, no count — so everything a person ends up hearing is composed
//! right here, out of the views the node answers with once we're awake.
//! That is the whole privacy promise: not a discipline to audit, just a
//! sender with no body parameter (docs/notifications.md).
//!
//! What the wake does, in order: connect → wait for `Online` → carry the
//! outbox out → walk the mirror → diff → one sentence per row → sleep. **No
//! foreground service, no sticky notice, no socket held**: the node holds the
//! state, and this is a doorbell, not a wire.
//!
//! **The phone is not a listener only.** A bubble's actions are the member's own
//! writes, composed and owned here: a read (`mark_seen`) and a reply (`reply`).
//! A reply is the one that may have no wire at all, so it is queued durably
//! (`Shell::queue_reply`, the same local outbox the delete queue keeps) and a
//! wake — which is a wire — carries whatever is in it (`flush_outbox`).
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
	core::{Outgoing, Shell},
	http::Verdict,
	notify::{Item, Kind, Notice, Notify},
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

/// The POST body the `/seen` door reads (`SeenBody { node }`,
/// `slepau/tavla/src/ends.rs`): the node the bubble drew, and nothing else.
/// Pure, and the one shape this write has — the same reason the record is one
/// shape, so a desk can pin it.
pub fn seen_body(node: &str) -> String { serde_json::json!({ "node": node }).to_string() }

/// **What the two action doors answer**: the reason this came to nothing
/// (`""` when it landed — the meaning an empty answer always had) and the
/// record ids the door says to take down as a consequence (`"clear"`). Pure,
/// so the shape is pinned rather than composed twice, and `Notices.answer` on
/// the other side of the door parses exactly these two names.
pub fn answer(why: &str, clear: Vec<String>) -> String {
	serde_json::json!({ "why": why, "clear": clear }).to_string()
}

/// **Marks a room read on the box**: the one `/seen` write a `Mark as read`
/// action and a reply that landed both spend (`slepau/tavla/src/ends.rs`).
/// `room` is already derived from a bubble's own id and `node` is the newest
/// line that bubble drew; `Err` is the reason it didn't land.
async fn post_seen(shell: &Arc<Shell>, room: &str, node: &str) -> Result<(), String> {
	let url = format!("/tavla/conversations/{room}/seen");
	let headers = vec![("content-type".to_owned(), "application/json".to_owned())];
	let body = seen_body(node).into_bytes();
	crate::http::fetch_bytes(shell, reqwest::Method::POST, &url, headers, body)
		.await
		.map(|_| ())
}

/// **A member read a room from its bubble** — the phone's `Mark as read`, and
/// the same write the UI makes when a room is read
/// (`web/apps/tavla/lib/read.js::read_node`). The node is *the newest line the
/// bubble drew* and not a time, because that is what `/seen` marks
/// (`slepau/tavla/src/ends.rs::post_seen`).
///
/// `bubble` is the record's own opaque id and the room is derived from it here
/// (`crate::notify::chat_room_of_bubble`) — the phone composes and parses
/// nothing. The write is Rust's for the ordinary reason: the core owns the
/// session, the token and the wire, and a bubble action has no webview.
///
/// Answers the door's own JSON object ([`answer`]): `why` is `""` when the
/// node took the mark, or the reason it didn't; `clear` is the record ids this
/// device must take down besides the bubble it already cancelled — the group's
/// header when this room was the last one announced (`Notify::forget`). A phone
/// silence is the one thing with no other witness (`crate::init_logging` sends
/// these lines to logcat).
pub async fn mark_seen(data: PathBuf, bubble: String, node: String) -> String {
	// A cold broadcast runs none of `run()`'s setup, so both of these are this
	// function's job — exactly as they are [`once`]'s.
	crate::init_logging();
	rustls::crypto::ring::default_provider()
		.install_default()
		.ok();
	// Nothing to mark, and nothing to ask the node about either.
	if node.is_empty() {
		return answer("there was no node to mark", Vec::new());
	}
	let Some(room) = crate::notify::chat_room_of_bubble(&bubble) else {
		info!("Mark read: that id names no room.");
		return answer("that bubble names no room", Vec::new());
	};
	// The live shell where the app is already up, and one of our own when the
	// broadcast is all Android started us for (`crate::core::live`).
	let shell = match crate::core::live() {
		Some(shell) => shell,
		None => Arc::new(Shell::open(data)),
	};
	// Signed out has no session to write with, and a mark nobody asked for is
	// worse than a dot left standing.
	if shell.token().get().is_none() {
		info!("Mark read: nobody is signed in here.");
		return answer("nobody is signed in", Vec::new());
	}
	match post_seen(&shell, room, &node).await {
		Ok(()) => {
			info!("Mark read: the room is read.");
			// **Reading ends the room's spell here too**: the local told-set is
			// what keeps the drawer's dot from re-bubbling, and it takes the
			// group's header down with the room when that was the last one.
			answer("", crate::notify::budget(&shell).forget(room))
		},
		Err(why) => {
			// The reason is the witness: a read that went nowhere is a silence on
			// a phone, and the next look is the truth either way.
			info!("Mark read: the node wouldn't take it: {why}");
			answer(&why, Vec::new())
		},
	}
}

/// **A member replied to a room from its bubble** — the phone's `Reply`, and the
/// same plain message the UI sends (`POST /tavla/conversations/{id}/messages`,
/// `web/apps/tavla/store/views.js`). A reply is a person's message: it starts no
/// turn, and **a mention typed into it starts none either**
/// (`slepau/tavla/src/ends.rs::post_message` touches no model).
///
/// `bubble` is the record's own opaque id and the room is derived from it here
/// (`crate::notify::chat_room_of_bubble`) — the phone carries the typed words
/// across the door and composes nothing, exactly as it does for a read. The
/// write is Rust's for the same reason: the core owns the session, the token and
/// the wire, and a bubble action has no webview.
///
/// **The outbox is durable, because a phone that answers a bubble is exactly a
/// phone that may have no wire.** The words are queued first
/// (`Shell::queue_reply`), then tried; a retry leaves them for the next `Online`
/// ([`crate::http::drain_outbox`]).
///
/// **Replying is reading** (the owner, 2026-10-09: *when looked at all the
/// bubbles from all devices should go away*): once the shell is open the room's
/// bubble comes down on this device whatever happens, so its spell is ended
/// locally (`Notify::forget`) and the header comes too when it was the last one;
/// and a reply that actually **landed** is followed by the box's own
/// `/seen` (`post_seen`) so the member's other devices withdraw as well —
/// best-effort, logged and never spoken, because the local withdraw already
/// happened.
///
/// Answers [`answer`]: `why` is `""` when the reply landed **or is queued** — a
/// durable queue is not a failure — and the reason otherwise: a refusal before
/// the shell was opened, or the box's own final no ([`Verdict::Rejected`], which
/// keeps the words in the outbox rather than deleting them). A plain retry waits
/// silently. `clear` is the record ids to take down besides the bubble.
pub async fn reply(data: PathBuf, bubble: String, node: String, text: String) -> String {
	// A cold broadcast runs none of `run()`'s setup, so both of these are this
	// function's job — exactly as they are [`mark_seen`]'s.
	crate::init_logging();
	rustls::crypto::ring::default_provider()
		.install_default()
		.ok();
	// Nothing to say is no message, and the member may simply have swiped the
	// input away: the refusal lands before the shell is opened.
	let text = text.trim().to_owned();
	if text.is_empty() {
		return answer("there was nothing to say", Vec::new());
	}
	let Some(room) = crate::notify::chat_room_of_bubble(&bubble) else {
		info!("Reply: that id names no room.");
		return answer("that bubble names no room", Vec::new());
	};
	// The live shell where the app is up, and one of our own when the broadcast
	// is all Android started us for (`crate::core::live`).
	let shell = match crate::core::live() {
		Some(shell) => shell,
		None => Arc::new(Shell::open(data)),
	};
	// No family is nowhere to queue under, and a reply the box can never hear is
	// worse promised than refused — the one hard failure this write has. The
	// room's bubble still comes down on this device, so its spell ends either
	// way, and the clear list comes back with the reason.
	if shell.active_root().is_none() {
		info!("Reply: there is no family to queue it under.");
		return answer(
			"no family to queue it under",
			crate::notify::budget(&shell).forget(room),
		);
	}
	let out = Outgoing {
		room: room.to_owned(),
		text,
		// The id this message will be retried under, minted here and never in the
		// webview's vocabulary (`docs/tavla.md` §9 P8): the box's dedupe is keyed
		// by it, so a retry after a lost reply lands as nothing.
		client_id: client::proto::mint_op(),
	};
	// **Durable first.** Whatever the wire says next, the member's words are this
	// device's to keep until the box has heard them. A disk that refuses to keep
	// them is the one case where nothing is queued — so the member hears it
	// rather than a promise this device cannot keep.
	if let Err(why) = shell.queue_reply(&out) {
		info!("Reply: the outbox wouldn't keep it: {why}");
		return answer(
			&format!("couldn't save it: {why}"),
			crate::notify::budget(&shell).forget(room),
		);
	}
	// A session is what the box reads; with none, the reply waits for a login
	// rather than being posted into a refusal the box will not take back.
	// From here the room's bubble comes down on the phone, so its spell ends
	// locally whatever the wire says next — and the header comes with it when
	// it was the last room announced.
	if shell.token().get().is_none() {
		info!("Reply: nobody is signed in; it waits in the outbox.");
		return answer("", crate::notify::budget(&shell).forget(room));
	}
	match crate::http::post_reply(&shell, &out).await {
		(Verdict::Landed, _) => {
			shell.confirm_reply(&out.client_id);
			// **Replying is reading**: mark the box so the member's other devices
			// withdraw too. Best-effort — the local forget below is what takes
			// this device's bubble down, and a read that went nowhere is a
			// silence the next look heals.
			// A reply intent from an older build carries no node — nothing to mark,
			// and the local forget below still ends the spell.
			if !node.is_empty()
				&& let Err(why) = post_seen(&shell, room, &node).await
			{
				info!("Reply: the read after it wouldn't land: {why}");
			}
			answer("", crate::notify::budget(&shell).forget(room))
		},
		(Verdict::Retry, why) => {
			// A durable queue is not a failure: the next `Online` tries again.
			info!("Reply: queued for when the wire is back ({why}).");
			answer("", crate::notify::budget(&shell).forget(room))
		},
		(Verdict::Rejected, why) => {
			// **The box said a final no.** The words stay in the outbox rather
			// than vanish with no witness, and the reason is the member's to hear
			// (`Bubbles.kt`'s `Notices.failed`) — never the silent "on its way" a
			// write that did not land must not wear.
			info!("Reply: the box refused it ({why}); the words wait in the outbox.");
			answer(&why, crate::notify::budget(&shell).forget(room))
		},
	}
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

	// **The household's marks, off this phone's own disk** ([`crate::marks`]):
	// the wake has no webview to ask, so the cache the app wrote when the page
	// handed its roster over is the only answer a line's sender can wear where
	// there is no picture. Read before the shell takes `data`; a missing or
	// unreadable cache answers nothing and is said once by
	// [`crate::notify::tails`].
	let marks = crate::marks::read(&data);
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
	// **A wake is a wire**: whatever a bubble typed while the wire was down goes
	// now, so a reply never waits for the app to be opened.
	crate::http::flush_outbox(&shell).await;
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

	// One told-set per process or none (`crate::notify::budget`). A second one
	// over the same `notices.json` would forget what the first remembered, and
	// the member would hear the same sentence twice.
	let notify = crate::notify::budget(&shell);

	let mut said = Vec::new();
	// Shared with you. A device that has never walked holds nothing, so
	// everything it finds is "new" — that is a first sync, not news.
	let (fresh, baseline) = crate::core::walk_alone(&shell).await;
	said.extend(budget(&notify, Kind::Shared, fresh, in_front || baseline));
	// The inbox, rise-only.
	let copies = crate::notify::conflict_items(&shell).await;
	said.extend(budget(&notify, Kind::Conflict, copies, in_front));
	// A room that turned unread (`docs/tavla.md` §6), and the rooms read since:
	// the look reads the row's own watermark, so this process's own ping, which
	// said nothing and moved nothing, leaves the wake its news
	// (`crate::notify::Notify::chat_look`).
	let rooms = crate::notify::chat_items(&shell, &notify).await;
	// **The tail a bubble shows is fetched only when a wake will speak**, and
	// only for the rooms that are rising: in front says nothing (the look is
	// hushed), so no request is spent on words nobody reads.
	let risen = if in_front {
		rooms.risen
	} else {
		crate::notify::tails(&shell, rooms.risen, &marks).await
	};
	// **The withdrawal comes before the rise**, and it must: a pass that rises
	// one room and withdraws another would otherwise deliver the summary's
	// clear *after* posting a fresh summary — cancelling a header whose child
	// still stands. A clear must never land after a post, and a pass that only
	// clears must never create one (a desk's own ping already withdraws before
	// its rise, through `notify::chats`/`spend`).
	// Reading takes the bubble down everywhere, and a wake that is *about* the
	// read must say so even when it finds the app in front: nothing is posted,
	// and the rooms' bubbles are cancelled wherever they stand.
	said.extend(notify.withdraw(&rooms.read));
	said.extend(budget(&notify, Kind::Chats, risen, in_front));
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
fn budget(notify: &Notify, kind: Kind, items: Vec<Item>, quiet: bool) -> Vec<Notice> {
	if quiet {
		notify.hush(kind, &items);
		return Vec::new();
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
/// Four plain functions, called from `Wake.kt` — no Tauri, no window, no
/// runtime in scope, because the push arrives on a service thread that
/// knows about none of those. Everything above this line is ordinary Rust
/// and tested as such; this is the glue, and it is deliberately the
/// smallest surface Android can be handed.
#[cfg(target_os = "android")]
pub mod android {
	use std::{panic::AssertUnwindSafe, path::PathBuf};

	use tauri::wry::prelude::{JClass, JNIEnv, JString, jboolean, jstring};

	use super::{answer, mark_seen, once, records, remember, reply};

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

	/// `Wake.seen(dataDir, bubble, node)` — a bubble's `Mark as read`: the room
	/// derived from the bubble's own id, read to the node the bubble drew
	/// ([`mark_seen`]). Answers [`answer`]'s JSON object: the reason it came to
	/// nothing or `""` when the node took the mark, and the record ids to take
	/// down besides the bubble; `Bubbles.kt` parses and logs what it gets, because
	/// a bubble tap has no other witness.
	#[unsafe(no_mangle)]
	pub extern "system" fn Java_dev_talebox_app_Wake_seen<'a>(
		mut env: JNIEnv<'a>,
		_class: JClass<'a>,
		data: JString<'a>,
		bubble: JString<'a>,
		node: JString<'a>,
	) -> jstring {
		let (Some(data), Some(bubble), Some(node)) = (
			text(&mut env, &data),
			text(&mut env, &bubble),
			text(&mut env, &node),
		) else {
			return std::ptr::null_mut();
		};
		let why = guarded(move || briefly(mark_seen(PathBuf::from(data), bubble, node)))
			.flatten()
			.unwrap_or_else(|| answer("the read went nowhere", Vec::new()));
		env
			.new_string(why)
			.map(|s| s.into_raw())
			.unwrap_or(std::ptr::null_mut())
	}

	/// `Wake.reply(dataDir, bubble, node, text)` — the phone's `Reply`: the room
	/// derived from the bubble's own id, the node the bubble drew, and the member's
	/// typed words queued durably here ([`reply`]). Answers [`answer`]'s JSON
	/// object: the reason it could not even be queued or `""` when it landed or is
	/// waiting in the outbox, and the record ids to take down; `Bubbles.kt` parses
	/// it and posts the reason back, because a reply tap has no other witness.
	#[unsafe(no_mangle)]
	pub extern "system" fn Java_dev_talebox_app_Wake_reply<'a>(
		mut env: JNIEnv<'a>,
		_class: JClass<'a>,
		data: JString<'a>,
		bubble: JString<'a>,
		node: JString<'a>,
		// Not `text`: the helper above has that name, and a parameter of the
		// same name shadows it — which is how this went unnoticed until an
		// android build found it (the host never compiles this door).
		words: JString<'a>,
	) -> jstring {
		let (Some(data), Some(bubble), Some(node), Some(words)) = (
			text(&mut env, &data),
			text(&mut env, &bubble),
			text(&mut env, &node),
			text(&mut env, &words),
		) else {
			return std::ptr::null_mut();
		};
		let why = guarded(move || briefly(reply(PathBuf::from(data), bubble, node, words)))
			.flatten()
			.unwrap_or_else(|| answer("the reply went nowhere", Vec::new()));
		env
			.new_string(why)
			.map(|s| s.into_raw())
			.unwrap_or(std::ptr::null_mut())
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::notify::Quiet;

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
			alert: true,
			since: None,
			tail: Vec::new(),
		}
	}

	/// One room, a dot.
	const READ: &str = r#"[{"id":"c","title":"the kitchen","unread":false,
		"updated":1,"members":["me","Anna"]}]"#;

	/// The same room with a person's last word in it, unread at a newer
	/// `updated`.
	const WROTE: &str = r#"[{"id":"c","title":"the kitchen","unread":true,
		"updated":2,"members":["me","Anna"],
		"last":{"author":"anna","name":"Anna","preview":"…","at":1,
			"node":"babab_dabab"}}]"#;

	/// Groceries, a dot — and the box's own last word in it, unread.
	const GROCERIES: &str = r#"[{"id":"g","title":"Groceries","unread":false,
		"updated":1,"members":["me","anna"]}]"#;
	const LYRA: &str = r#"[{"id":"g","title":"Groceries","unread":true,
		"updated":2,"members":["me","anna"],
		"last":{"author":"assistant","name":"Lyra","preview":"…","at":1,
			"node":"dabab_babab"}}]"#;

	/// Three rooms, dots — and the same three with something new in each.
	const THREE_READ: &str = r#"[
		{"id":"a","title":"Groceries","unread":false,"updated":1,"members":["me","anna"]},
		{"id":"b","title":"the kitchen","unread":false,"updated":1,"members":["me","anna"]},
		{"id":"c","title":"Trip","unread":false,"updated":1,"members":["me","anna"]}
	]"#;
	const THREE_UNREAD: &str = r#"[
		{"id":"a","title":"Groceries","unread":true,"updated":3,"members":["me","anna"],
		 "last":{"author":"assistant","name":"Lyra","preview":"…","at":3,
		 	"node":"babab_dabab"}},
		{"id":"b","title":"the kitchen","unread":true,"updated":2,"members":["me","anna"],
		 "last":{"author":"anna","name":"Anna","preview":"…","at":2,
		 	"node":"dabab_babab"}},
		{"id":"c","title":"Trip","unread":true,"updated":1,"members":["me","anna"],
		 "last":{"author":"anna","name":"Anna","preview":"…","at":1,
		 	"node":"kabab_dabad"}}
	]"#;

	/// A budget, and the rooms it has already announced: the watermark a rise
	/// is read against is the row's own (`crate::notify::Notify::chat_look`),
	/// so `said` is what a device that has been here looks like.
	fn announced(sidebar: &str) -> Notify {
		let notify = Notify::new(Box::new(Quiet));
		let rooms = notify.chat_look(sidebar);
		budget(&notify, Kind::Chats, rooms.risen, false);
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
		);
		assert_eq!(said.len(), 1);
		assert_eq!(said[0].title, "anna shared a note with you.");
		// A second wake about the same note: the told-set already moved
		assert!(
			budget(
				&notify,
				Kind::Shared,
				vec![shared("babab_dabab", "anna")],
				false
			)
			.is_empty()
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
			.is_empty()
		);
		assert!(
			budget(
				&notify,
				Kind::Shared,
				vec![shared("babab_dabad", "anna")],
				false
			)
			.is_empty()
		);
	}

	#[test]
	fn nothing_worth_saying_is_no_sentence() {
		let notify = Notify::new(Box::new(Quiet));
		assert!(budget(&notify, Kind::Shared, Vec::new(), false).is_empty());
		assert!(budget(&notify, Kind::Conflict, Vec::new(), false).is_empty());
	}

	#[test]
	fn the_door_hands_back_the_lanes_own_lines() {
		// The Kotlin reads exactly what `app_headless` prints — one shape,
		// so the phone and the test lane can't drift into two vocabularies.
		let notify = Notify::new(Box::new(Quiet));
		let said = budget(
			&notify,
			Kind::Shared,
			vec![shared("babab_dabab", "anna")],
			false,
		);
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
	/// `crate::notify::chat_items` hands the wake off this device's own
	/// watermark, through the one budget a doorbell has (`docs/tavla.md` §6).
	///
	/// **One bubble per room** now: a look that finds three rooms risen says
	/// three sentences, each under its own id, so a second room's bubble never
	/// replaces the first and any one can be taken down alone.
	#[test]
	fn a_cold_wake_names_the_rooms_that_turned_unread() {
		// One room: the sentence names the room and the voice.
		let notify = announced(READ);
		let rooms = notify.chat_look(WROTE);
		assert_eq!(rooms.risen.len(), 1);
		let said = budget(&notify, Kind::Chats, rooms.risen, false);
		assert_eq!(said[0].title, "Anna wrote in the kitchen.");
		assert_eq!(said[0].path, crate::notify::chat_path("c"));
		assert_eq!(said[0].id, "talebox-chat-c");

		// …and the box's own last word reads "finished".
		let notify = announced(GROCERIES);
		let rooms = notify.chat_look(LYRA);
		let said = budget(&notify, Kind::Chats, rooms.risen, false);
		assert_eq!(said[0].title, "Lyra finished in Groceries.");

		// Three rooms: three bubbles, one per room's own id.
		let notify = announced(THREE_READ);
		let rooms = notify.chat_look(THREE_UNREAD);
		assert_eq!(rooms.risen.len(), 3);
		let said = budget(&notify, Kind::Chats, rooms.risen, false);
		// One bubble per room, and the group's header behind them.
		assert_eq!(said.len(), 4, "one bubble per room, plus the header");
		let ids: Vec<&str> = said
			.iter()
			.filter(|n| !n.summary)
			.map(|n| n.id.as_str())
			.collect();
		assert_eq!(ids, ["talebox-chat-a", "talebox-chat-b", "talebox-chat-c"]);
		assert!(said.last().unwrap().summary, "the header comes last");
	}

	/// **A spell buzzes once, and lasts until the room is read.** A device that
	/// has never announced a room meets its first unread message as a bubble
	/// that alerts; a later message in the same spell updates the same bubble
	/// silently; reading it — which the look now also answers, so the bubble can
	/// come down — ends the spell, and the next message alerts again.
	#[test]
	fn a_cold_wake_buzzes_once_a_spell_and_then_takes_it_down() {
		// The first message in the spell is the one that alerts.
		let notify = Notify::new(Box::new(Quiet));
		let first = notify.chat_look(WROTE);
		assert_eq!(first.risen.len(), 1);
		assert!(first.risen[0].alert);
		let said = budget(&notify, Kind::Chats, first.risen, false);
		assert!(said[0].alert, "the spell's first bubble is the one that buzzes");
		assert!(first.read.is_empty());

		// A later message in the same spell: the same room, a newer stamp, and
		// nothing left to buzz.
		let again = notify.chat_look(
			r#"[{"id":"c","title":"the kitchen","unread":true,"updated":3,
			"members":["me","Anna"],
			"last":{"author":"anna","name":"Anna","preview":"…","at":2}}]"#,
		);
		assert_eq!(again.risen.len(), 1);
		assert!(!again.risen[0].alert, "the spell's second message is silent");
		let said = budget(&notify, Kind::Chats, again.risen, false);
		assert!(!said[0].alert);
		assert_eq!(said[0].id, "talebox-chat-c", "the same bubble, updated");

		// Read: the look says the bubble comes down, and it goes.
		let read = notify.chat_look(READ);
		assert!(read.risen.is_empty());
		assert_eq!(read.read, vec!["c".to_owned()]);
		let gone = notify.withdraw(&read.read);
		assert_eq!(gone.len(), 2, "the room's bubble and the group's header");
		assert!(gone[0].clear);
		assert_eq!(gone[0].id, "talebox-chat-c");
		// And the next message is the first of a new spell, so it buzzes.
		let next = notify.chat_look(WROTE);
		assert_eq!(next.risen.len(), 1);
		assert!(next.risen[0].alert);
	}

	/// **A look in front says nothing — and the wake's look says it.** The app
	/// sitting in front hushes the bubble (`budget` with `quiet`), which still
	/// moves the watermark; off the desktop a ping's look says nothing and moves
	/// nothing, so the wake behind it keeps its news.
	#[test]
	fn a_cold_wake_in_front_says_nothing_and_remembers() {
		let fresh = Notify::new(Box::new(Quiet));
		let rooms = fresh.chat_look(WROTE);
		assert_eq!(rooms.risen.len(), 1, "a fresh device bubbles its first spell");
		assert!(budget(&fresh, Kind::Chats, rooms.risen, true).is_empty());
		// …and the memory moved with it: the same spell is not said again.
		assert!(fresh.chat_look(WROTE).risen.is_empty());
		// A room that is read on top of that comes down even so.
		let read = fresh.chat_look(READ);
		assert_eq!(read.read, vec!["c".to_owned()]);
		assert_eq!(
			fresh.withdraw(&read.read).len(),
			2,
			"the room and the header"
		);
	}

	/// The room's own newest line, off `conversations/<id>` (`ViewMessage::node`)
	/// — what a `Mark as read` action posts back at `/seen`.
	#[test]
	fn a_cold_wake_names_the_node_a_bubble_drew() {
		// A row the wake only seeded (no tail fetched) still names it: the node
		// rides the row's own `last`, exactly as the line does.
		let notify = announced(READ);
		let rooms = notify.chat_look(WROTE);
		let said = budget(&notify, Kind::Chats, rooms.risen, false);
		let bubble = said
			.iter()
			.find(|n| !n.summary)
			.expect("the room's own bubble");
		assert_eq!(bubble.node.as_deref(), Some("babab_dabab"));
		assert_eq!(bubble.id, "talebox-chat-c");
		// **The header names no node**: it is not a room's bubble, and a phone
		// would be offering a read for a room it is not showing.
		assert!(
			said.iter().filter(|n| n.summary).all(|n| n.node.is_none()),
			"a header is no room"
		);
	}

	/// The one shape the phone's write has (`slepau/tavla/src/ends.rs::post_seen`
	/// reads `SeenBody { node }`).
	#[test]
	fn a_read_posts_the_node_and_nothing_else() {
		assert_eq!(seen_body("babab_dabab"), r#"{"node":"babab_dabab"}"#);
		assert_eq!(
			serde_json::from_str::<serde_json::Value>(&seen_body("c")).unwrap(),
			serde_json::json!({ "node": "c" })
		);
	}

	/// **A door's answer is one shape** (`Notices.answer` on the other side of the
	/// door): `why` — `""` when the act landed, the reason otherwise — and
	/// `clear`, the record ids this door says to take down. A cell pins it because
	/// the Kotlin parses these two fields by name, and a bare reason string would
	/// leave it with nothing to cancel.
	#[test]
	fn an_answer_is_a_reason_and_a_clear_list() {
		let row: serde_json::Value =
			serde_json::from_str(&answer("no room", vec!["talebox-chats-summary".to_owned()]))
				.expect("an answer is a json object");
		assert_eq!(row["why"], "no room");
		assert_eq!(row["clear"], serde_json::json!(["talebox-chats-summary"]));
		// A successful act still carries both names, with nothing to take down.
		let row: serde_json::Value =
			serde_json::from_str(&answer("", Vec::new())).expect("still an object");
		assert_eq!(row["why"], "");
		assert_eq!(row["clear"], serde_json::json!([]));
	}

	/// A door's answer, read the way `Bubbles.kt` reads it: the reason and the
	/// ids to cancel.
	fn answer_parts(raw: &str) -> (String, Vec<String>) {
		let row: serde_json::Value =
			serde_json::from_str(raw).expect("an answer is a json object");
		(
			row["why"].as_str().unwrap_or_default().to_owned(),
			row["clear"]
				.as_array()
				.map(|ids| {
					ids
						.iter()
						.filter_map(|id| id.as_str().map(str::to_owned))
						.collect()
				})
				.unwrap_or_default(),
		)
	}

	/// **A read with nothing to mark writes nothing.** Both refusals land before
	/// the shell is opened, so a bubble whose extras were empty — or which names
	/// no room at all — never dials, and answers with the reason the Kotlin logs
	/// (`Notices.answer` parses it, and the clear list is empty: nothing was
	/// announced to take down).
	#[tokio::test]
	async fn a_read_with_nothing_to_mark_says_why_and_dials_nothing() {
		let data = dir("mark_seen");
		let no_node =
			mark_seen(data.clone(), "talebox-chat-c".to_owned(), String::new()).await;
		let (why, clear) = answer_parts(&no_node);
		assert!(!why.is_empty(), "a reason, never a silent success");
		assert!(clear.is_empty(), "nothing to take down");
		let no_room = mark_seen(
			data.clone(),
			"talebox-shared".to_owned(),
			"babab_dabab".to_owned(),
		)
		.await;
		let (why, clear) = answer_parts(&no_room);
		assert!(!why.is_empty(), "no room, no request");
		assert!(clear.is_empty(), "nothing to take down");
		assert_eq!(
			std::fs::read_dir(&data).unwrap().count(),
			0,
			"neither refusal opened a shell"
		);
		std::fs::remove_dir_all(&data).ok();
	}

	/// **A reply with nothing to send writes nothing.** The refusals land before
	/// the shell is opened — an empty text is not a message, and an id that names
	/// no room has nowhere to go — so neither dials, and each answers with the
	/// reason the Kotlin posts back (`Notices.failed`).
	#[tokio::test]
	async fn a_reply_with_nothing_to_send_says_why_and_dials_nothing() {
		let data = dir("reply");
		let empty = reply(
			data.clone(),
			"talebox-chat-c".to_owned(),
			"babab_dabab".to_owned(),
			"   ".to_owned(),
		)
		.await;
		let (why, clear) = answer_parts(&empty);
		assert!(!why.is_empty(), "a reason, never a silent success");
		assert!(clear.is_empty(), "nothing to take down");
		let no_room = reply(
			data.clone(),
			"talebox-shared".to_owned(),
			"babab_dabab".to_owned(),
			"hello".to_owned(),
		)
		.await;
		let (why, clear) = answer_parts(&no_room);
		assert!(!why.is_empty(), "no room, no request");
		assert!(clear.is_empty(), "nothing to take down");
		assert_eq!(
			std::fs::read_dir(&data).unwrap().count(),
			0,
			"neither refusal opened a shell"
		);
		std::fs::remove_dir_all(&data).ok();
	}

	/// **A reply with no family to queue under is refused, not dropped**: there is
	/// nowhere for the outbox to live, and pretending otherwise would promise the
	/// member a message this device could never carry. The room's bubble still
	/// comes down on the phone, but nothing was announced to take a header down
	/// with it, so the clear list is empty.
	#[tokio::test]
	async fn a_reply_with_no_family_says_so() {
		let data = dir("reply_no_family");
		let raw = reply(
			data.clone(),
			"talebox-chat-c".to_owned(),
			"babab_dabab".to_owned(),
			"hello".to_owned(),
		)
		.await;
		let (why, clear) = answer_parts(&raw);
		assert!(!why.is_empty(), "a reason, never a silent swallow");
		assert!(clear.is_empty(), "nothing announced, nothing to clear");
		std::fs::remove_dir_all(&data).ok();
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
