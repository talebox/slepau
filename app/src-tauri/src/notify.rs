//! Notifications: a projection, never a store.
//!
//! Nothing here is kept anywhere — not on the node, not beside the journal,
//! not in the log. The core already hears "something of yours changed"
//! ([`crate::core::pump`]); this module re-reads the view that ping is
//! about, diffs it against what this device already holds, and says one
//! sentence about the difference. A stored notice is a derivation frozen at
//! write time, and the moment the world moves it lies — so there isn't one
//! (docs/notifications.md).
//!
//! Which is also why the rows behave differently. A conflict copy is
//! *answerable*: resolving it empties `views/conflicts` on every device at
//! once, so the row needs no seen-state at all. "Shared with you" and
//! "update available" are informational — nothing a person does makes them go
//! away — so those two keep a told-set, device-local, beside the journal. A
//! room that turned unread is answerable *and* remembering: the member's own
//! watermark clears its dot, and the row keeps a watermark of its own —
//! `chats:<room>:<updated>`, the newest `Summary::updated` this device has
//! announced ([`Notify::chat_look`]) — because the mirror cache is the
//! *process's* knowledge, and a live process walks it in milliseconds, so a
//! row that read its rise off the cache would never say the one thing it
//! exists to say.
//!
//! The budget is the rest of the file: coalesce two seconds per kind, one
//! stable id per kind so a second bubble replaces the first — **and one id per
//! room for the chat row**, so each room's bubble stands and falls alone — in
//! front means quiet, signed out says nothing, and **failures say nothing,
//! ever**. A "couldn't check" bubble is noise about our own plumbing.
//!
//! **Chats arrive on a carried wire** (docs/tavla.md §6): tavla's views ride
//! the secondary connection (`core::TAVLA_STREAM`), so the projection reads
//! them where they are cached instead of the primary's cache — and a room
//! bubbles when its row is unread at a timestamp this device has not announced
//! (§5's watermark; the fifty-chat case was never a storm, only a lie).

use std::{
	collections::{HashMap, HashSet},
	path::PathBuf,
	sync::{
		Arc, Mutex,
		atomic::{AtomicBool, Ordering},
	},
	time::Duration,
};

use client::{MutexRecover, secret::TokenStore};
use log::{debug, info};
use serde_json::Value;
use tauri::{AppHandle, Manager, Runtime};

use crate::core::Shell;

/// A click on a notice: `{path}`, one of the shell's own. `bridge.js` turns
/// it into a click on an `<a href>` so the shell's delegator runs
/// `navigate()` **and** `show()` — a bare `navigate()` moves the URL and
/// leaves the old island mounted, which is this codebase's one routing
/// footgun (AGENTS.md, "Shell & island navigation").
pub const EV_OPEN: &str = "talebox://open";

/// How long a kind holds its tongue before speaking, so a burst of shares
/// is one sentence and not five bubbles.
pub const WINDOW: Duration = Duration::from_secs(2);

/// A told-set is a courtesy, not a ledger: the oldest keys fall off. The
/// worst that can cost is one repeated sentence about a note nobody has
/// touched in five hundred notices.
const TOLD_MAX: usize = 500;

/// The conflicts inbox, on chunk's socket.
const CONFLICTS: &str = "views/conflicts";

/// The sidebar — tavla's own view, on the carried secondary connection
/// (`core::TAVLA_STREAM`), where every room's `unread` and `last` live
/// (`docs/tavla.md` §3/§5).
const CONVERSATIONS: &str = "conversations";

/// The box's own placeholder for a chat with nothing said in it yet
/// (`conversation::view::title`). A sentence about it would name nothing.
const NEW_CHAT: &str = "New chat";

/// What the node says it has published. Public tier, so this works before
/// the token is any good (`slepau/talebox/src/release.rs`).
const LATEST: &str = "/release/latest";

/// How often a desktop that stays up asks whether there's a newer build.
/// A release is never urgent — the home island's strip is already the
/// truth, and this is only so a machine left open for a week notices.
pub const UPDATE_EVERY: Duration = Duration::from_secs(6 * 60 * 60);

// ── the shell's own paths ──────────────────────────────────────────────

/// The one segment every island's member routes hang from
/// (`web/common/utils/base.js`).
const APP: &str = "/app";

/// An island's prefix inside the shell — `island_prefix`, ported. talebox's
/// island *is* the shell root; everyone else's hangs one segment deeper.
/// Built here rather than passed in from JS because the bridge is an init
/// script and cannot import `app_href`.
fn island(name: &str) -> String {
	if name == "talebox" {
		APP.to_owned()
	} else {
		format!("{APP}/{name}")
	}
}

/// Home, where the update strip lives.
pub fn home_path() -> String { island("talebox") }

/// The notes island's own landing — where "3 notes shared with you" goes.
pub fn notes_path() -> String { island("chunk") }

/// The conflicts inbox.
pub fn conflicts_path() -> String { format!("{}/conflicts", island("chunk")) }

/// The chat's own island — where a notice about a room lands. A room is not a
/// route of its own: the island reads `?c=<id>` from the address bar
/// (`web/apps/tavla/lib/link.js`), so the path *is* the room's link and the
/// shell's ordinary delegator carries it (`talebox://open` → an `<a>` click).
pub fn tavla_path() -> String { island("tavla") }

/// One room, as a link: the island's path and the room it means.
pub fn chat_path(id: &str) -> String { format!("{}?c={id}", tavla_path()) }

/// One note, open in the editor. `edit/:id` is chunk's route for it
/// (`web/apps/chunk/Index.svelte`) and the path every other island already
/// links a note by (`app_href("chunk", "/app/edit/<id>")`).
pub fn note_path(id: &str) -> String { format!("{}/edit/{id}", island("chunk")) }

// ── what there is to say ───────────────────────────────────────────────

/// The rows this side can answer on its own: everything they need is in a
/// view the app can already read. The two admin rows (a box waiting to
/// join, safety turning red) need the node half and are not here yet.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
	Shared,
	Conflict,
	Update,
	/// **A room turned unread** (`docs/tavla.md` §6): tavla, every member of
	/// the room the write's author and the already-caught-up leave out. It is
	/// **one bubble per room** under the room's own id ([`chat_id`]), and it
	/// keeps a watermark of its own ([`Notify::chat_look`]): "the process
	/// knows" and "the member has been told at this stamp" are two different
	/// things.
	Chats,
}

impl Kind {
	/// For the record `app_headless` prints, and for the told-set's keys.
	pub fn name(self) -> &'static str {
		match self {
			Kind::Shared => "shared",
			Kind::Conflict => "conflict",
			Kind::Update => "update",
			Kind::Chats => "chats",
		}
	}

	/// One stable id per kind: the name a bubble stands under, so a second
	/// one **replaces** the first instead of stacking behind it.
	/// Coalescing is half the budget; this is the other half. On a desktop
	/// the replacement itself rides the service's own id (see
	/// [`Native`]); this is the name the record carries, and what
	/// `test app` matches a notice by.
	///
	/// **The chat row does not use this.** It is one bubble per room, so its
	/// id is the room's own ([`chat_id`]) and this arm is never a bubble's
	/// name — kept because a kind is still one word in the record.
	pub fn id(self) -> &'static str {
		match self {
			Kind::Shared => "talebox-shared",
			Kind::Conflict => "talebox-conflict",
			Kind::Update => "talebox-update",
			Kind::Chats => "talebox-chats",
		}
	}

	/// Does this row filter through the told-set? Every row but a conflict
	/// copy: that one clears by being resolved, on every device at once, so
	/// its view is its own seen-state and a told-set could only swallow the
	/// second copy of a note. The chat row is the other shape — it answers to
	/// the member's watermark *and* remembers its own, because the rise it
	/// announces is one the mirror cannot be trusted to have missed
	/// ([`Notify::chat_look`]).
	pub fn keeps_told(self) -> bool { !matches!(self, Kind::Conflict) }

	/// Where a click lands when the sentence is about several things: a
	/// list has one place to look.
	fn many_path(self) -> String {
		match self {
			Kind::Shared => notes_path(),
			Kind::Conflict => conflicts_path(),
			Kind::Update => home_path(),
			Kind::Chats => tavla_path(),
		}
	}
}

/// One thing worth saying, before the voice gets hold of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
	/// What the told-set remembers it by — a note id, a version, and for a
	/// room **the room and the `updated` it announced** (`<room>:<updated>`),
	/// because a room's memory is a watermark rather than a set ([`Told`]).
	pub key: String,
	/// The note's title, the version, or the room — never an id.
	pub what: String,
	/// Whose it is, where the view says so: the sharer, the other side of a
	/// copy, or who spoke last in a room.
	pub who: Option<String>,
	/// Where a click lands, in the shell's own paths.
	pub path: String,
	/// Did the **box** say it? Only a chat row can answer — its `last` names the
	/// speaker, and the room's own people tell the box apart from them
	/// (`docs/tavla.md` §8: the box *finished*, a person *wrote*). Every other
	/// row is about a thing, not a voice.
	pub by_box: bool,
	/// Does `what` **name** the room? A chat row answers from the sidebar's own
	/// `named` (`Summary::named`), and the distinction is the sentence's: a room
	/// that wears no name has its `title` derived from the first thing said
	/// (`conversation::view::title`), which is no name to say out loud — so the
	/// room row says `milo said something.` and never names it (§6). True for
	/// every row but a chat; a thing is always named by its `what`.
	pub named: bool,
	/// **May this bubble buzz?** False for a room's later message in the same
	/// unread spell: the text changes and the shade shows it, and nothing
	/// alerts a second time (§6). True for a room's first message in a spell,
	/// and for every other row.
	pub alert: bool,
}

/// A composed sentence, on its way to whoever delivers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notice {
	pub kind: Kind,
	/// **The bubble's own name.** One stable id per kind for the rows that
	/// are one bubble ([`Kind::id`]) — but the chat row is **one bubble per
	/// room**, named `Kind::Chats` + the room ([`chat_id`]), so a second
	/// room's bubble never replaces the first and any one room's can be taken
	/// down alone. Stable across restarts.
	pub id: String,
	pub title: String,
	pub body: Option<String>,
	pub path: String,
	/// May this post make a sound ([`Item::alert`])? A room's later message
	/// in an unread spell is delivered silently — the text updates, the shade
	/// shows it, and nothing buzzes twice (§6).
	pub alert: bool,
	/// **A bubble coming down**, not a sentence: the room is read, everywhere,
	/// and the delivery cancels [`Self::id`] (`Notices.kt`). `title` is empty
	/// and there is nothing to click.
	pub clear: bool,
}

/// The voice (docs/notifications.md, "The voice"): a title that is one
/// sentence with a full stop, a body that is one more or nothing, and never
/// an id or a byte count.
///
/// **One bubble per kind — but one per room for the chat row.** Every other
/// row stands under one stable id ([`Kind::id`]), so a second share replaces
/// the first. A room does not: each gets its own id ([`chat_id`]), and the
/// notices come one per room.
fn compose(kind: Kind, items: &[Item]) -> Vec<Notice> {
	if kind == Kind::Chats {
		return items.iter().map(chat_notice).collect();
	}
	let Some(first) = items.first() else {
		return Vec::new();
	};
	let n = items.len();
	let (title, body) = match (kind, n) {
		(Kind::Shared, 1) => (
			match &first.who {
				Some(who) => format!("{who} shared a note with you."),
				// The view didn't say whose it is; the sentence still works
				None => "A note was shared with you.".to_owned(),
			},
			None,
		),
		(Kind::Shared, n) => (format!("{n} notes shared with you."), None),
		(Kind::Conflict, 1) => (
			format!("{} came back as a copy.", first.what),
			first
				.who
				.as_ref()
				.map(|who| format!("Yours and {who}'s, side by side.")),
		),
		(Kind::Conflict, n) => (format!("{n} notes came back as copies."), None),
		// The chat row is handled above, one bubble per room.
		(Kind::Chats, _) => unreachable!(),
		(Kind::Update, _) => (
			format!("Talebox {} is out.", first.what),
			Some(format!("You're on {}.", env!("CARGO_PKG_VERSION"))),
		),
	};
	let path = if n == 1 {
		first.path.clone()
	} else {
		kind.many_path()
	};
	vec![Notice {
		kind,
		id: kind.id().to_owned(),
		title,
		body,
		path,
		alert: true,
		clear: false,
	}]
}

/// One room's bubble, from its row (`docs/tavla.md` §8): the room, who spoke
/// last, and whether that was the box.
///
/// **A room with no name is never named** (§6): its `title` is the first
/// thing said (`conversation::view::title`), not a name the drawer shows, so
/// the sentence says only that somebody spoke.
fn chat_notice(item: &Item) -> Notice {
	let (title, body) = match (item.named, &item.who, item.by_box) {
		(true, Some(who), true) => (format!("{who} finished in {}.", item.what), None),
		(true, Some(who), false) => (format!("{who} wrote in {}.", item.what), None),
		// Nobody the view could name, but the room has a name: it is still
		// worth naming, and "finished" would claim the box answered.
		(true, None, _) => (format!("Someone wrote in {}.", item.what), None),
		(false, Some(who), _) => (format!("{who} said something."), None),
		(false, None, _) => ("Someone said something.".to_owned(), None),
	};
	Notice {
		kind: Kind::Chats,
		id: chat_id(chat_room(&item.key)),
		title,
		body,
		path: item.path.clone(),
		alert: item.alert,
		clear: false,
	}
}

/// The room a chat row's told-set key names. A chat key carries the room
/// **and** the `updated` it announced (`<room>:<updated>`, [`Told`]), so the
/// room is the part before the stamp.
fn chat_room(key: &str) -> &str { key.rsplit_once(':').map_or(key, |(room, _)| room) }

/// **A room's bubble's own name**: `Kind::Chats` plus the room, stable across
/// restarts, so a second room's bubble never replaces the first and one
/// room's bubble can be taken down without touching the others (§6).
fn chat_id(room: &str) -> String { format!("talebox-chat-{room}") }

impl Notice {
	/// **A bubble coming down**: the room is read, everywhere. No sentence —
	/// the id is the whole message, and the delivery cancels it
	/// (`Notices.kt::say`).
	fn clearing(room: &str) -> Self {
		Self {
			kind: Kind::Chats,
			id: chat_id(room),
			title: String::new(),
			body: None,
			path: String::new(),
			alert: false,
			clear: true,
		}
	}

	/// The line `app_headless` prints, and so what `test app` reads to
	/// assert the budget. **The shape is the contract** — a lane matching
	/// on these fields breaks silently if one moves, which is the worst way
	/// for a lane to break, so a test pins it (docs/app_testing.md).
	pub fn record(&self) -> Value {
		serde_json::json!({
			"event": "notice",
			"kind": self.kind.name(),
			"id": self.id,
			"title": self.title,
			"body": self.body,
			"path": self.path,
			"alert": self.alert,
			"clear": self.clear,
		})
	}
}

// ── delivery ───────────────────────────────────────────────────────────

/// What a click does: hand the shell a path to open. Every deliverer gets
/// one, so none of them has to know what a webview is.
pub type Open = Arc<dyn Fn(&str) + Send + Sync>;

/// The one way back into the shell from a thread that holds no `AppHandle`.
///
/// A bubble tapped on a phone comes back as an Intent, and an Intent
/// reaches us through [`crate::wake`]'s JNI door: a plain function, on
/// Android's own thread, with nothing of Tauri's in its hand. The app says
/// once — at setup — what "open this path" means, and the door calls it.
static OPENER: Mutex<Option<Open>> = Mutex::new(None);

/// A path that arrived before there was anything to open it with. On a cold
/// start the tap *is* what launched the app, so it lands before setup runs;
/// it waits here and is spent the moment there's a shell to spend it on.
static WAITING: Mutex<Option<String>> = Mutex::new(None);

/// Says what opening a path means, once, from `setup`.
pub fn opens_with(open: Open) {
	*OPENER.mlock() = Some(open.clone());
	let waiting = WAITING.mlock().take();
	if let Some(path) = waiting {
		open(&path);
	}
}

/// Open one of the shell's own paths, from anywhere.
pub fn open(path: &str) {
	let opener = OPENER.mlock().clone();
	match opener {
		Some(open) => open(path),
		None => *WAITING.mlock() = Some(path.to_owned()),
	}
}

/// How a composed notice reaches a person. Three of them, because three
/// places need one and none can do the others' job.
pub trait Deliver: Send + Sync {
	fn deliver(&self, notice: &Notice);
}

/// The desktop's own notification service. `notify-rust` and not a Tauri
/// plugin: a plugin is reached over the IPC, and the webview is not getting
/// a way to raise notifications — the ACL stays `core:default`.
#[cfg(desktop)]
pub struct Native {
	open: Open,
	/// The bubble each id last put up, by the id the service gave it.
	/// Handing it back is what makes the second one *replace* the first
	/// instead of stacking behind it — the ids are the server's own, so
	/// nothing here can stomp another app's notification. Keyed by
	/// [`Notice::id`], so the chat row's per-room bubbles stand apart.
	standing: Mutex<HashMap<String, u32>>,
}

#[cfg(desktop)]
impl Native {
	pub fn new(open: Open) -> Self {
		Self {
			open,
			standing: Mutex::new(HashMap::new()),
		}
	}
}

#[cfg(desktop)]
impl Deliver for Native {
	fn deliver(&self, notice: &Notice) {
		// **A bubble coming down.** The desktop's own service has no
		// close-by-id — `notify-rust` closes through the handle a click is
		// already waiting on — and a desktop bubble only ever stands while the
		// window is behind something else, where reading never happens (`say`
		// hushes in front). So a clear forgets the standing id, which is what
		// makes the room's next bubble fresh, and says so at `debug` rather
		// than claim a bubble it cannot take down. On a phone the OS channel
		// owns this (`Notices.kt::say`).
		if notice.clear {
			self.standing.mlock().remove(&notice.id);
			debug!("Nothing to close for {} here.", notice.id);
			return;
		}
		let mut bubble = notify_rust::Notification::new();
		bubble.appname("Talebox").summary(&notice.title);
		if let Some(body) = &notice.body {
			bubble.body(body);
		}
		if let Some(id) = self.standing.mlock().get(&notice.id) {
			bubble.id(*id);
		}
		#[cfg(all(unix, not(target_os = "macos")))]
		{
			// The desktop entry, so the bubble wears the app's icon.
			bubble.icon("dev.talebox.app");
			// The whole bubble is the button: clicking it opens the thing
			// it is about. The handle blocks until that happens or the
			// bubble goes away, so it waits on a thread of its own — one
			// per bubble, and at most three ever stand at once.
			match bubble.action("default", "Open").show() {
				Ok(handle) => {
					self.standing.mlock().insert(notice.id.clone(), handle.id());
					let open = self.open.clone();
					let path = notice.path.clone();
					std::thread::spawn(move || {
						handle.wait_for_action(|action| {
							if action == "default" {
								open(&path);
							}
						});
					});
				},
				// Failures say nothing, ever: no notification service is a
				// fact about the machine, not news for the person at it.
				Err(err) => debug!("Nobody took the notice: {err}"),
			}
		}
		#[cfg(not(all(unix, not(target_os = "macos"))))]
		if let Err(err) = bubble.show() {
			debug!("Nobody took the notice: {err}");
		}
	}
}

/// One JSON line on stdout, beside every other event `app_headless`
/// forwards — see [`Notice::record`] for why the shape doesn't move.
pub struct Recorded;

impl Deliver for Recorded {
	fn deliver(&self, notice: &Notice) {
		println!("{}", notice.record());
	}
}

/// Where Rust has nothing to speak through — a phone, chiefly.
///
/// Silence is still a delivery: [`Notify::flush`] hands the composed
/// sentence back either way, and on Android that is exactly what happens
/// to it — [`crate::wake`] takes it through the JNI door and the OS channel
/// says it. The told-set moves the same as anywhere else, so nothing is
/// said twice.
pub struct Quiet;

/// Does a live core say anything of its own accord?
///
/// The desktop does: it has a notification service to say it with, and it
/// is the thing that stays running. A phone does **not** — the OS channel
/// speaks there, and the doorbell is what rings it ([`crate::wake`]).
///
/// This is load-bearing, not a tidiness. A share pings the socket and wakes
/// the endpoint in the same breath; if the ping ran the projection on its
/// way past, the told-set would move and the wake landing a moment later
/// would have nothing left to say — the phone would go silent about
/// exactly the thing it was woken for. So on a phone the ping still walks
/// the mirror (offline reads stay fresh) and says nothing at all.
#[cfg(desktop)]
const SPEAKS_FOR_ITSELF: bool = true;
#[cfg(not(desktop))]
const SPEAKS_FOR_ITSELF: bool = false;

impl Deliver for Quiet {
	fn deliver(&self, _: &Notice) {}
}

// ── the told-set ───────────────────────────────────────────────────────

/// What this device has already said, per row that keeps one. Device-local
/// by design: for events that are few and chosen that is acceptable, and
/// arguably correct (docs/notifications.md, "Honest residue").
///
/// **The chat row's keys are a watermark, not a set** (`docs/tavla.md` §5/§6):
/// `chats:<room>:<updated>` for each `Summary::updated` this device has
/// announced. A room is news when the sidebar says it is unread at a
/// timestamp this device has not announced — so a second message in a spell
/// is a **silent update to the bubble already up** (the row's own text moves,
/// [`Item::alert`] is false), the spell's first message is the one that
/// buzzes, and nothing is ever silent because *another* device knew the room.
#[derive(Default)]
pub struct Told {
	/// `families/<hex root>/notices.json`, or nowhere at all before a family
	/// is set — in which case this run remembers and the next doesn't.
	path: Option<PathBuf>,
	/// Oldest first, so the cap drops the right end.
	said: Vec<String>,
	seen: HashSet<String>,
}

impl Told {
	/// Reads what's on disk. A file we can't read is an empty told-set —
	/// which costs one repeated sentence, and never a note.
	pub fn open(path: Option<PathBuf>) -> Self {
		let said: Vec<String> = path
			.as_ref()
			.and_then(|p| std::fs::read_to_string(p).ok())
			.and_then(|v| serde_json::from_str(&v).ok())
			.unwrap_or_default();
		let seen = said.iter().cloned().collect();
		Self { path, said, seen }
	}

	/// Marks `key` told. `true` the first time — which is also the only
	/// time it may be spoken.
	pub fn mark(&mut self, key: &str) -> bool {
		if !self.seen.insert(key.to_owned()) {
			return false;
		}
		self.said.push(key.to_owned());
		if self.said.len() > TOLD_MAX {
			let drop = self.said.len() - TOLD_MAX;
			for key in self.said.drain(..drop) {
				self.seen.remove(&key);
			}
		}
		true
	}

	/// **The chat row's watermark**: every room this device has announced, by
	/// the newest `updated` it has said out loud. Read back out of
	/// [`Self::said`]'s own `chats:<room>:<updated>` keys ([`Notify::chat_look`]).
	fn chat_watermarks(&self) -> HashMap<String, u64> {
		let mut marks: HashMap<String, u64> = HashMap::new();
		for key in &self.said {
			let Some(rest) = key.strip_prefix("chats:") else {
				continue;
			};
			let Some((room, stamp)) = rest.rsplit_once(':') else {
				continue;
			};
			let Ok(updated) = stamp.parse::<u64>() else {
				continue;
			};
			let held = marks.entry(room.to_owned()).or_insert(updated);
			*held = (*held).max(updated);
		}
		marks
	}

	/// **Ends a room's unread spell.** Every announcement for it is forgotten,
	/// so the next message there is news again — and buzzes, because the spell
	/// has no first message left. `true` when there was one, which is also the
	/// bubble this comes down.
	fn forget_room(&mut self, room: &str) -> bool {
		let prefix = format!("chats:{room}:");
		if !self.said.iter().any(|key| key.starts_with(&prefix)) {
			return false;
		}
		self.said.retain(|key| !key.starts_with(&prefix));
		self.seen.retain(|key| !key.starts_with(&prefix));
		true
	}

	/// Best-effort, like everything else here.
	fn save(&self) {
		let Some(path) = &self.path else { return };
		if let Some(dir) = path.parent() {
			std::fs::create_dir_all(dir).ok();
		}
		let rows: Vec<&str> = self.said.iter().map(String::as_str).collect();
		if let Ok(text) = serde_json::to_string(&rows)
			&& let Err(err) = std::fs::write(path, text)
		{
			debug!("Couldn't keep the told-set: {err}");
		}
	}
}

/// Scopes a told-set key to its row: a note id and a version can't collide,
/// but a reader shouldn't have to know that.
fn key(kind: Kind, item: &str) -> String { format!("{}:{item}", kind.name()) }

// ── the budget ─────────────────────────────────────────────────────────

/// The one thing that decides whether a person hears anything.
pub struct Notify {
	deliver: Box<dyn Deliver>,
	told: Mutex<Told>,
	/// What each kind is holding while its window is open.
	waiting: Mutex<HashMap<Kind, Vec<Item>>>,
}

impl Notify {
	pub fn new(deliver: Box<dyn Deliver>) -> Self {
		Self {
			deliver,
			told: Mutex::new(Told::default()),
			waiting: Mutex::new(HashMap::new()),
		}
	}

	/// Points the told-set at this node's own file. The households on one
	/// laptop don't share what they've been told, for the same reason they
	/// don't share a journal.
	pub fn point_at(&self, path: Option<PathBuf>) { *self.told.mlock() = Told::open(path); }

	/// **The chat row's look**: the sidebar the box just answered, read through
	/// this device's own watermark per room.
	///
	/// The memory is the row's alone — the told-set's `chats:<room>:<updated>`
	/// keys ([`Told`]) — and never the mirror cache. A live app's own socket
	/// walks the mirror milliseconds after a message, so the mirror's present
	/// *is* the rise a wake was rung for: a row that read its knowledge off
	/// that cache could never say the one thing it exists to say
	/// (docs/notifications.md, "The budget").
	///
	/// It is **read-only**. The memory moves where a bubble is taken up
	/// (`offer`/`hush`) or taken down ([`Notify::withdraw`]) — never here,
	/// because a look that says nothing (a phone's own ping,
	/// [`SPEAKS_FOR_ITSELF`]) must leave the wake behind it its news, and a
	/// phone that consumed the read rooms here would have nothing left to take
	/// down.
	///
	/// The answer is both halves of the owner's rule (§6): the rooms that
	/// **turned unread** at a timestamp this device has not announced, whose
	/// bubble must go up ([`turned_unread`]), and the rooms whose bubble is up
	/// and whose dot is gone, which must come down ([`read_rooms`]).
	pub fn chat_look(&self, now: &str) -> Rooms {
		let announced = self.told.mlock().chat_watermarks();
		Rooms {
			risen: turned_unread(&announced, now),
			read: read_rooms(&announced, now),
		}
	}

	/// **Reading takes the bubble down, everywhere** (§6): each announced room
	/// `now` says is read ends its spell — the watermark is forgotten, so the
	/// next message there is news again *and* buzzes — and a notice carries the
	/// room's own id to cancel.
	///
	/// Not a bubble and not hushed: there is nothing to say and nothing to
	/// mark, only an id to take down, so a window in front does not silence it.
	pub fn withdraw(&self, rooms: &[String]) -> Vec<Notice> {
		let mut told = self.told.mlock();
		let mut out = Vec::new();
		for room in rooms {
			if told.forget_room(room) {
				out.push(Notice::clearing(room));
			}
		}
		if out.is_empty() {
			return out;
		}
		told.save();
		for notice in &out {
			self.deliver.deliver(notice);
		}
		out
	}

	/// Everything the projection just found, minus what we've already said.
	/// `true` when this opened a window somebody has to close — i.e. when
	/// the caller owes a [`Notify::flush`] two seconds from now.
	pub fn offer(&self, kind: Kind, items: Vec<Item>) -> bool {
		let fresh = self.untold(kind, items);
		if fresh.is_empty() {
			return false;
		}
		let mut waiting = self.waiting.mlock();
		let already_open = waiting.contains_key(&kind);
		waiting.entry(kind).or_default().extend(fresh);
		!already_open
	}

	/// Marks told and says nothing — the first sync, and the window sitting
	/// in front of the member. Both are cases where the person already
	/// knows, and a told-set that didn't move would say it later anyway.
	pub fn hush(&self, kind: Kind, items: &[Item]) { self.untold(kind, items.to_vec()); }

	/// Closes a kind's window: one notice per bubble it holds — one sentence for
	/// every kind but the chat row, which is one bubble per room.
	pub fn flush(&self, kind: Kind) -> Vec<Notice> {
		let Some(items) = self.waiting.mlock().remove(&kind) else {
			return Vec::new();
		};
		let notices = compose(kind, &items);
		for notice in &notices {
			self.deliver.deliver(notice);
		}
		notices
	}

	/// Filters a row that keeps a told-set through it (and marks what passes);
	/// leaves a conflict copy alone — its view is its own seen-state.
	///
	/// The marking happens here, when the sentence is taken up, not when it
	/// lands two seconds later: everything in the next look's view that is
	/// already in the told-set is not a second thought about it. A doorbell
	/// says its sentence in the same breath ([`crate::wake`], `budget`), so
	/// there it is the same thing.
	fn untold(&self, kind: Kind, items: Vec<Item>) -> Vec<Item> {
		if !kind.keeps_told() {
			return items;
		}
		let mut told = self.told.mlock();
		let fresh: Vec<Item> = items
			.into_iter()
			.filter(|item| told.mark(&key(kind, &item.key)))
			.collect();
		if !fresh.is_empty() {
			told.save();
		}
		fresh
	}
}

// ── the projections ────────────────────────────────────────────────────

/// The notifier this process speaks through, when there is one. Managed
/// state so `app_headless` can put a [`Recorded`] one in before the core
/// starts, and so a build with no delivery at all simply has none.
pub fn state<R: Runtime>(app: &AppHandle<R>) -> Option<Arc<Notify>> {
	app.try_state::<Arc<Notify>>().map(|s| s.inner().clone())
}

/// The budget this process is keeping, for whoever can't ask Tauri for it.
/// One told-set per process or none: two of them over one `notices.json`
/// would each overwrite the other's memory, and the person would hear the
/// same sentence twice (`crate::core::live` says the rest).
static SPEAKER: Mutex<Option<std::sync::Weak<Notify>>> = Mutex::new(None);

/// Says this budget is the process's, once, from `setup`.
pub fn attach(notify: &Arc<Notify>) { *SPEAKER.mlock() = Some(Arc::downgrade(notify)); }

/// The running budget, or nothing — which is a cold process, and means the
/// caller may keep one of its own for the length of a wake.
pub fn speaker() -> Option<Arc<Notify>> {
	SPEAKER.mlock().as_ref().and_then(std::sync::Weak::upgrade)
}

/// Points the told-set at a family's own file. Called when the core starts
/// against one, and again when it is switched.
pub fn point_at<R: Runtime>(app: &AppHandle<R>, path: Option<PathBuf>) {
	if let Some(notify) = state(app) {
		notify.point_at(path);
	}
}

/// Is the member looking at the app right now? A bubble about something
/// already on their screen is noise. A window we can't ask about is not in
/// front — on a headless lane and on a phone there is nothing to ask.
pub fn in_front<R: Runtime>(app: &AppHandle<R>) -> bool {
	let Some(window) = app.get_webview_window("main") else {
		return false;
	};
	window.is_visible().unwrap_or(false) && window.is_focused().unwrap_or(false)
}

/// Whoever the node last said we are. A note of our own arriving from
/// another device of ours is not news.
pub fn me(shell: &Shell) -> Option<String> {
	let claims = shell.cached(crate::http::WHOAMI)?;
	let user = serde_json::from_str::<Value>(&claims)
		.ok()?
		.get("user")?
		.as_str()?
		.to_owned();
	(user != "public").then_some(user)
}

/// One thing (or several) worth saying, budgeted.
///
/// Everything the budget refuses happens here, in one place: signed out
/// says nothing at all; the window in front says nothing and marks it told;
/// a kind already holding a window just joins it.
pub fn say<R: Runtime>(app: &AppHandle<R>, kind: Kind, items: Vec<Item>) {
	if !SPEAKS_FOR_ITSELF {
		return;
	}
	let Some(notify) = state(app) else { return };
	if items.is_empty() {
		return;
	}
	let Some(shell) = app.try_state::<Arc<Shell>>() else {
		return;
	};
	if shell.token().get().is_none() {
		return;
	}
	if in_front(app) {
		notify.hush(kind, &items);
		return;
	}
	if !notify.offer(kind, items) {
		return;
	}
	let app = app.clone();
	tokio::spawn(async move {
		tokio::time::sleep(WINDOW).await;
		if let Some(notify) = state(&app) {
			for notice in notify.flush(kind) {
				debug!("Said: {}", notice.title);
			}
		}
	});
}

/// The mirror walk's diff, spoken. `baseline` is the first walk a device
/// ever does: it holds nothing, so *everything* is new — which is not news,
/// it is a first sync. It marks told and says nothing.
pub fn shared<R: Runtime>(app: &AppHandle<R>, items: Vec<Item>, baseline: bool) {
	if items.is_empty() {
		return;
	}
	if baseline {
		if let Some(notify) = state(app) {
			notify.hush(Kind::Shared, &items);
		}
		return;
	}
	say(app, Kind::Shared, items);
}

/// One row of `views/notes` that this device had never held, turned into
/// something sayable — or nothing, when it's ours. `view` is the note's own
/// `chunks/<id>` (the Edit shape), which is where the owner and the title
/// live; the notes list carries neither.
pub fn shared_from(id: &str, view: &str, me: Option<&str>) -> Option<Item> {
	let view: Value = serde_json::from_str(view).ok()?;
	let owner = view.get("owner").and_then(Value::as_str);
	// Ours is not news, and neither is a note whose owner the view won't
	// say — we can't tell that one from our own.
	let owner = owner?;
	if Some(owner) == me {
		return None;
	}
	Some(Item {
		key: id.to_owned(),
		what: title_of(&view).unwrap_or_else(|| "A note".to_owned()),
		who: Some(owner.to_owned()),
		path: note_path(id),
		by_box: false,
		named: true,
		alert: true,
	})
}

/// A note's title, off its props. `None` when it has no title line.
fn title_of(view: &Value) -> Option<String> {
	Some(view.get("props")?.get("title")?.as_str()?.trim().to_owned())
}

/// The conflicts inbox, re-read and compared with what we held.
///
/// **Rise-only**: a copy that was already there is not news, and one dealt
/// with empties the view on every device at once — which is exactly why
/// this row keeps no seen-state of its own.
pub async fn conflicts<R: Runtime>(app: &AppHandle<R>) {
	let Some(shell) = app.try_state::<Arc<Shell>>() else {
		return;
	};
	let items = conflict_items(&shell.inner().clone()).await;
	say(app, Kind::Conflict, items);
}

/// [`conflicts`] with nobody to speak through: the re-read, the diff, and
/// the items it found. A wake has no `AppHandle` to reach the shell by
/// (`crate::wake`), and this is the half that never needed one.
pub(crate) async fn conflict_items(shell: &Arc<Shell>) -> Vec<Item> {
	let Some(handle) = shell.handle() else {
		return Vec::new();
	};
	let held = shell.cached(CONFLICTS);
	let now = match handle.request(CONFLICTS, None).await {
		Ok(Some(v)) => v,
		// Failures say nothing, ever.
		_ => return Vec::new(),
	};
	shell.cache_set_from_node(CONFLICTS, &now);
	let me = me(shell);
	let originals = |id: &str| {
		shell
			.cached(&format!("chunks/{id}"))
			.and_then(|v| serde_json::from_str::<Value>(&v).ok())
			.and_then(|v| v.get("owner").and_then(Value::as_str).map(str::to_owned))
	};
	risen(held.as_deref(), &now, me.as_deref(), originals)
}

/// The copies that weren't there a moment ago — and only when there are
/// *more* of them than there were, which is the diff the design names.
///
/// `original` answers "who owns the note this forked from", for the body;
/// it is a lookup and not a field because the copy's own row can't say.
pub fn risen(
	held: Option<&str>,
	now: &str,
	me: Option<&str>,
	original: impl Fn(&str) -> Option<String>,
) -> Vec<Item> {
	let rows = |v: &str| serde_json::from_str::<Vec<Value>>(v).unwrap_or_default();
	// Never held it: this is a first sight, not a rise. Whatever is in
	// there, the member has been able to see it all along.
	let Some(held) = held.map(rows) else {
		return Vec::new();
	};
	let now = rows(now);
	if now.len() <= held.len() {
		return Vec::new();
	}
	let before: HashSet<&str> = held
		.iter()
		.filter_map(|r| r.get("id").and_then(Value::as_str))
		.collect();
	now
		.iter()
		.filter_map(|row| {
			let id = row.get("id").and_then(Value::as_str)?;
			if before.contains(id) {
				return None;
			}
			let mine = row.get("owner").and_then(Value::as_str);
			let of = row.get("conflict_of").and_then(Value::as_str);
			Some(Item {
				key: id.to_owned(),
				what: copy_title(row),
				who: other_side(me, mine, of.and_then(&original).as_deref()),
				path: conflicts_path(),
				by_box: false,
				named: true,
				alert: true,
			})
		})
		.collect()
}

/// The copy's title, without the stamp chunk puts on it. A conflict copy is
/// titled `Groceries (edit)` so a human can tell the two apart in a list
/// (`conflict_value`, `slepau/chunk/src/socket.rs`); in a sentence the op
/// name is jargon about our own plumbing.
fn copy_title(row: &Value) -> String {
	let title = title_of(row).unwrap_or_else(|| "A note".to_owned());
	match title.rsplit_once(" (") {
		Some((head, tail)) if tail.ends_with(')') && !head.is_empty() => head.to_owned(),
		_ => title,
	}
}

/// Who the other half of a side-by-side belongs to, when we can name them.
/// The copy is written by whoever lost the race, so it is usually ours and
/// the original is the one to name; when somebody else's write made the
/// copy, that's them. Nobody we can name means no body line — a sentence
/// with a hole in it is worse than one sentence.
fn other_side(
	me: Option<&str>,
	copy_owner: Option<&str>,
	original_owner: Option<&str>,
) -> Option<String> {
	for who in [copy_owner, original_owner].into_iter().flatten() {
		if Some(who) != me {
			return Some(who.to_owned());
		}
	}
	None
}

/// **What one look at the sidebar found**: the rooms whose bubble must go up,
/// and the rooms whose bubble must come down because they are read. Both
/// halves of the owner's rule, and the only thing a look decides (§6).
#[derive(Default, Debug, PartialEq, Eq)]
pub struct Rooms {
	pub risen: Vec<Item>,
	pub read: Vec<String>,
}

/// The chat's rooms that turned unread, spoken (`docs/tavla.md` §6), and the
/// rooms read since, taken down.
///
/// The diff is against the row's own memory of what this device has told the
/// member, never against the mirror cache: a live app's socket keeps that
/// cache to the millisecond, so the rise a wake came to announce would already
/// be the cache's own present ([`Notify::chat_look`]).
///
/// **Reading takes the bubble down, everywhere**: a room the sidebar says is
/// read is withdrawn — and because a sleeping phone never looks, the node
/// rings the member's other devices when the read lands so each can withdraw
/// its own (`slepau/tavla/src/ends.rs::post_seen`,
/// `common::push::settle`).
pub async fn chats<R: Runtime>(app: &AppHandle<R>) {
	let Some(shell) = app.try_state::<Arc<Shell>>() else {
		return;
	};
	// No budget, no memory to read a rise against — and nobody to say one to
	// either: `say` looks for the same thing.
	let Some(notify) = state(app) else {
		return;
	};
	let rooms = chat_items(&shell.inner().clone(), &notify).await;
	say(app, Kind::Chats, rooms.risen);
	// The desktop is the reader whose own look can withdraw: off the desktop
	// the ping's look said nothing ([`SPEAKS_FOR_ITSELF`]) and moved nothing,
	// so the wake's own look is the one that takes the bubbles down.
	if SPEAKS_FOR_ITSELF {
		for notice in notify.withdraw(&rooms.read) {
			debug!("Withdrew: {}", notice.id);
		}
	}
}

/// [`chats`] with nobody to speak through: the re-read, the diff, and both
/// halves of it. A wake has no `AppHandle` (`crate::wake`), and this is the
/// half that never needed one — but the memory is the budget's, so the budget
/// comes along: a phone's own ping walks this path and says nothing at all
/// ([`SPEAKS_FOR_ITSELF`]), and the look it makes must move nothing either, or
/// the wake behind it would find the rise already told.
///
/// The sidebar rides tavla's **secondary** connection, so this asks that
/// handle and reads that cache — and a box with no `tavla` stream carried
/// answers nothing at all rather than somebody else's view. A cold wake
/// carries it too (`crate::core::ALONE_STREAMS`, `Shell::start_alone`).
pub(crate) async fn chat_items(shell: &Arc<Shell>, notify: &Notify) -> Rooms {
	// The three ways this stays quiet are logged at `info` on purpose: a
	// doorbell that composes nothing is *this* feature's own failure, and a
	// failure nobody can see is the one thing `docs/notifications.md`'s
	// "failures say nothing" rule must not mean for us. Counts and reasons
	// only — never a title, which is the member's own.
	let Some(handle) = shell.handle_for(crate::core::TAVLA_STREAM) else {
		info!("Doorbell: no tavla wire carried; there is no sidebar to read.");
		return Rooms::default();
	};
	let now = match handle.request(CONVERSATIONS, None).await {
		Ok(Some(v)) => v,
		// Failures say nothing, ever.
		_ => {
			info!("Doorbell: tavla answered nothing for the sidebar.");
			return Rooms::default();
		},
	};
	shell.cache_set_from_node_for(crate::core::TAVLA_STREAM, CONVERSATIONS, &now);
	let rooms = notify.chat_look(&now);
	info!(
		"Doorbell: {} room(s) turned unread, {} read.",
		rooms.risen.len(),
		rooms.read.len()
	);
	rooms
}

/// The sidebar's rows, as the box answers them.
fn rows(now: &str) -> Vec<Value> { serde_json::from_str(now).unwrap_or_default() }

/// **A room the member has not been told about at this timestamp, now unread**
/// — the diff the chat row is written for (`docs/tavla.md` §5/§6), and nothing
/// else.
///
/// `announced` is this device's watermark per room: the newest
/// `Summary::updated` it has already said something about
/// ([`Told::chat_watermarks`]). A room announced at that same timestamp is
/// the dot's own news, not a new bubble; one whose dot moved is a **silent
/// update** to the bubble already up ([`Item::alert`] false); one that was not
/// in the map at all is the spell's first message, which is the one that
/// buzzes. **Not the mirror cache**, and that is the whole point: the mirror
/// is what the *process* knows, this is what the member has been told, and on
/// a live app the two are milliseconds apart. A room that is read is not
/// unread and so is not news here at all (`docs/tavla.md` §5).
pub fn turned_unread(announced: &HashMap<String, u64>, now: &str) -> Vec<Item> {
	rows(now)
		.iter()
		.filter_map(|row| {
			let id = row.get("id").and_then(Value::as_str)?;
			if row.get("unread").and_then(Value::as_bool) != Some(true) {
				return None;
			}
			let updated = row.get("updated").and_then(Value::as_u64).unwrap_or(0);
			// Said at this timestamp already: the bubble is up and current.
			if announced.get(id).is_some_and(|said| *said >= updated) {
				return None;
			}
			let mut item = chat_item(row, id);
			// **The watermark, not the room**: the told-set's key carries the
			// `updated` it announced, so a later message in the same spell is a
			// new key (a silent update) and reading — which forgets them all —
			// makes the next message the spell's first again.
			item.key = format!("{id}:{updated}");
			item.alert = !announced.contains_key(id);
			Some(item)
		})
		.collect()
}

/// **The announced rooms `now` says are read** — the bubbles to take down
/// (`docs/tavla.md` §5/§6).
///
/// A room still in the sidebar and no longer unread has been read; one **gone
/// from the sidebar** has been read too, because nothing that is not there can
/// be news and a memory that kept it would grow forever. The answer is sorted,
/// so a delivery is a function of the sidebar and not of a map's iteration.
pub fn read_rooms(announced: &HashMap<String, u64>, now: &str) -> Vec<String> {
	let sidebar = rows(now);
	let live: HashSet<&str> = sidebar
		.iter()
		.filter_map(|row| row.get("id").and_then(Value::as_str))
		.collect();
	let mut read: Vec<String> = announced
		.keys()
		.filter(|room| !live.contains(room.as_str()))
		.cloned()
		.collect();
	read.extend(sidebar.iter().filter_map(|row| {
		let id = row.get("id").and_then(Value::as_str)?;
		let unread = row.get("unread").and_then(Value::as_bool) == Some(true);
		(!unread && announced.contains_key(id)).then(|| id.to_owned())
	}));
	read.sort();
	read.dedup();
	read
}

/// One row of the sidebar as something sayable (`docs/tavla.md` §8): the room,
/// who spoke last, and whether that was the box.
fn chat_item(row: &Value, id: &str) -> Item {
	let last = row.get("last");
	let who = last
		.and_then(|l| l.get("name"))
		.and_then(Value::as_str)
		.unwrap_or("")
		.trim()
		.to_owned();
	// The room's own people (`Summary::members`, with the member among them).
	// Anyone else who can speak here is the box — it is in every room (§0) —
	// and that is the one thing a sentence must not get backwards.
	let people: Vec<&str> = row
		.get("members")
		.and_then(Value::as_array)
		.map(|m| m.iter().filter_map(Value::as_str).collect())
		.unwrap_or_default();
	let title = row
		.get("title")
		.and_then(Value::as_str)
		.unwrap_or("")
		.trim();
	Item {
		key: id.to_owned(),
		// "New chat" is the box's placeholder for a room with nothing said in
		// it (`conversation::view::title`) — in a sentence it names nothing.
		what: if title.is_empty() || title == NEW_CHAT {
			"a chat".to_owned()
		} else {
			title.to_owned()
		},
		who: (!who.is_empty()).then(|| who.clone()),
		by_box: !who.is_empty() && !people.contains(&who.as_str()),
		// The row's own word on whether `title` is a name (`Summary::named`).
		// Absent reads as a name, so a row from before this field still names
		// its room rather than falling back to "said something".
		named: row
			.get("named")
			.and_then(Value::as_bool)
			.unwrap_or(true),
		path: chat_path(id),
		// Overwritten by [`turned_unread`] for a room mid-spell; a row made by
		// hand is the first of its own.
		alert: true,
	}
}

/// Is there a newer build than this one? `GET /release/latest` is public
/// tier, and the told-set is keyed by the version, so a release is
/// mentioned once per device and then left alone.
pub async fn update<R: Runtime>(app: &AppHandle<R>) {
	let Some(shell) = app.try_state::<Arc<Shell>>() else {
		return;
	};
	let Some(item) = update_item(&shell.inner().clone()).await else {
		return;
	};
	say(app, Kind::Update, vec![item]);
}

/// [`update`] without an app around it — the phone's version, asked on
/// whatever wake it next gets (docs/notifications.md). A transport failure
/// steps to the next box, the same plan everything else obeys.
pub(crate) async fn update_item(shell: &Arc<Shell>) -> Option<Item> {
	for target in shell.targets() {
		let Ok(url) = crate::http::resolve(&target, LATEST) else {
			continue;
		};
		let Ok(reply) = shell
			.http
			.get(url)
			.timeout(crate::http::TIMEOUT)
			.send()
			.await
		else {
			continue;
		};
		let Ok(body) = reply.text().await else {
			continue;
		};
		return newer(&body, env!("CARGO_PKG_VERSION"));
	}
	None
}

/// The release document against what this build is. String inequality and
/// not an ordering: a deliberate rollback is a version to move to as much
/// as a new one is, and the channel is what decides, not us.
pub fn newer(document: &str, running: &str) -> Option<Item> {
	let version = serde_json::from_str::<Value>(document)
		.ok()?
		.get("version")?
		.as_str()?
		.to_owned();
	if version.is_empty() || version == running {
		return None;
	}
	Some(Item {
		key: version.clone(),
		what: version,
		who: None,
		path: home_path(),
		by_box: false,
		named: true,
		alert: true,
	})
}

/// A walk is already waiting out its two seconds; the pings behind it ride
/// along.
static WALK_PENDING: AtomicBool = AtomicBool::new(false);

/// A resource ping from the node, which is the only event this whole
/// feature runs on.
///
/// `chunks` — chunk's own, already scoped to the people it concerns — buys a
/// mirror walk and a look at the inbox, debounced, so a paste of ten notes is
/// one walk two seconds after the last of them. The walk is not only for the
/// notice: it is what keeps offline reads fresh while the window is hidden,
/// which is the other half of what a desktop that stays up is for.
///
/// `conversations` / `conversations/<id>` — tavla's, on the carried secondary
/// connection — buys a look at the sidebar (`docs/tavla.md` §6). Nothing else
/// pings under those names, and every other resource is nobody's news.
pub fn ping<R: Runtime>(app: &AppHandle<R>, resource: &str) {
	if resource == "chunks" {
		walk_and_inbox(app);
	} else if resource == CONVERSATIONS || resource.starts_with("conversations/") {
		look_at_chats(app);
	}
}

/// A ping arrived for chunk's things: the mirror, then the inbox, two seconds
/// after the last of the burst.
fn walk_and_inbox<R: Runtime>(app: &AppHandle<R>) {
	if WALK_PENDING.swap(true, Ordering::SeqCst) {
		return;
	}
	let app = app.clone();
	tokio::spawn(async move {
		tokio::time::sleep(WINDOW).await;
		WALK_PENDING.store(false, Ordering::SeqCst);
		crate::core::resync(app.clone()).await;
		conflicts(&app).await;
	});
}

/// A room moved: one look at the sidebar, on the same window, so a room that
/// turns unread in the middle of a turn's pings is one sentence and not four.
static CHATS_PENDING: AtomicBool = AtomicBool::new(false);

fn look_at_chats<R: Runtime>(app: &AppHandle<R>) {
	if CHATS_PENDING.swap(true, Ordering::SeqCst) {
		return;
	}
	let app = app.clone();
	tokio::spawn(async move {
		tokio::time::sleep(WINDOW).await;
		CHATS_PENDING.store(false, Ordering::SeqCst);
		chats(&app).await;
	});
}

/// The slow ticker behind "update available". No push spends a wake on a
/// release (docs/notifications.md); a desktop that stays up just asks now
/// and then, and a phone asks on whatever wake it next gets.
pub async fn update_loop<R: Runtime>(app: AppHandle<R>) {
	loop {
		tokio::time::sleep(UPDATE_EVERY).await;
		update(&app).await;
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	/// Everything that would have reached a person, in order.
	#[derive(Default)]
	struct Heard(Mutex<Vec<Notice>>);

	impl Deliver for Arc<Heard> {
		fn deliver(&self, notice: &Notice) { self.0.mlock().push(notice.clone()); }
	}

	fn notifier() -> (Notify, Arc<Heard>) {
		let heard = Arc::new(Heard::default());
		(Notify::new(Box::new(heard.clone())), heard)
	}

	fn shared_item(id: &str, who: &str) -> Item {
		Item {
			key: id.to_owned(),
			what: "Groceries".to_owned(),
			who: Some(who.to_owned()),
			path: note_path(id),
			by_box: false,
			named: true,
			alert: true,
		}
	}

	#[test]
	fn the_shell_paths_are_the_islands_own() {
		// `island_prefix` (web/common/utils/base.js): talebox's island IS
		// /app, everyone else's hangs one segment deeper. A path built
		// wrong here is a click that lands on a blank page.
		assert_eq!(home_path(), "/app");
		assert_eq!(notes_path(), "/app/chunk");
		assert_eq!(conflicts_path(), "/app/chunk/conflicts");
		// chunk's own `edit/:id` route (web/apps/chunk/Index.svelte), which
		// is what every other island links a note by.
		assert_eq!(note_path("babab_dabab"), "/app/chunk/edit/babab_dabab");
	}

	#[test]
	fn an_informational_row_is_said_once_per_thing() {
		let (notify, heard) = notifier();
		assert!(notify.offer(Kind::Shared, vec![shared_item("babab_dabab", "anna")]));
		notify.flush(Kind::Shared);
		// The same note again — a re-edit, another ping, another walk
		assert!(!notify.offer(Kind::Shared, vec![shared_item("babab_dabab", "anna")]));
		assert!(notify.flush(Kind::Shared).is_empty());
		assert_eq!(heard.0.mlock().len(), 1);
	}

	#[test]
	fn an_answerable_row_keeps_no_seen_state() {
		// A conflict clears by being resolved, so the told-set must not
		// swallow a second copy of the same note.
		let (notify, heard) = notifier();
		let copy = Item {
			key: "babab_dabab".to_owned(),
			what: "Groceries".to_owned(),
			who: Some("anna".to_owned()),
			path: conflicts_path(),
			by_box: false,
			named: true,
			alert: true,
		};
		assert!(notify.offer(Kind::Conflict, vec![copy.clone()]));
		notify.flush(Kind::Conflict);
		assert!(notify.offer(Kind::Conflict, vec![copy]));
		notify.flush(Kind::Conflict);
		assert_eq!(heard.0.mlock().len(), 2);
	}

	#[test]
	fn a_windows_worth_of_shares_is_one_sentence() {
		let (notify, heard) = notifier();
		// Three arrivals inside one window: only the first owes a flush.
		assert!(notify.offer(Kind::Shared, vec![shared_item("babab_dabab", "anna")]));
		assert!(!notify.offer(Kind::Shared, vec![shared_item("babab_dabad", "anna")]));
		assert!(!notify.offer(Kind::Shared, vec![shared_item("babab_dabaf", "john")]));
		notify.flush(Kind::Shared);
		let said = heard.0.mlock();
		assert_eq!(said.len(), 1, "one bubble, not three");
		assert_eq!(said[0].title, "3 notes shared with you.");
		// Several things have one place to look
		assert_eq!(said[0].path, "/app/chunk");
	}

	#[test]
	fn one_share_names_who_shared_it() {
		let (notify, heard) = notifier();
		notify.offer(Kind::Shared, vec![shared_item("babab_dabab", "anna")]);
		notify.flush(Kind::Shared);
		let said = heard.0.mlock();
		assert_eq!(said[0].title, "anna shared a note with you.");
		assert_eq!(said[0].body, None);
		assert_eq!(said[0].path, "/app/chunk/edit/babab_dabab");
	}

	#[test]
	fn in_front_marks_told_and_says_nothing() {
		// `hush` is what an in-front window and a first sync both do: the
		// person already knows, and the told-set must move so it isn't
		// said the moment they look away.
		let (notify, heard) = notifier();
		notify.hush(Kind::Shared, &[shared_item("babab_dabab", "anna")]);
		assert!(heard.0.mlock().is_empty());
		assert!(!notify.offer(Kind::Shared, vec![shared_item("babab_dabab", "anna")]));
		assert!(notify.flush(Kind::Shared).is_empty());
	}

	#[test]
	fn the_conflict_sentence_names_the_note_and_the_other_side() {
		let (notify, heard) = notifier();
		notify.offer(Kind::Conflict, vec![Item {
			key: "babab_dabab".to_owned(),
			what: "Groceries".to_owned(),
			who: Some("anna".to_owned()),
			path: conflicts_path(),
			by_box: false,
			named: true,
			alert: true,
		}]);
		notify.flush(Kind::Conflict);
		let said = heard.0.mlock();
		assert_eq!(said[0].title, "Groceries came back as a copy.");
		assert_eq!(
			said[0].body.as_deref(),
			Some("Yours and anna's, side by side.")
		);
	}

	#[test]
	fn several_copies_are_counted_not_listed() {
		let (notify, heard) = notifier();
		let copy = |id: &str| Item {
			key: id.to_owned(),
			what: "Groceries".to_owned(),
			who: None,
			path: conflicts_path(),
			by_box: false,
			named: true,
			alert: true,
		};
		notify.offer(Kind::Conflict, vec![
			copy("babab_dabab"),
			copy("babab_dabad"),
		]);
		notify.flush(Kind::Conflict);
		let said = heard.0.mlock();
		assert_eq!(said[0].title, "2 notes came back as copies.");
		assert_eq!(said[0].body, None);
		assert_eq!(said[0].path, "/app/chunk/conflicts");
	}

	#[test]
	fn a_release_is_named_against_the_build_thats_running() {
		let item = newer(r#"{"version":"9.9.9"}"#, "0.0.1").expect("a newer build");
		let notice = compose(Kind::Update, &[item]);
		assert_eq!(notice.len(), 1);
		let notice = &notice[0];
		assert_eq!(notice.title, "Talebox 9.9.9 is out.");
		assert_eq!(
			notice.body,
			Some(format!("You're on {}.", env!("CARGO_PKG_VERSION")))
		);
		assert_eq!(notice.path, "/app");
		// The build we're on is not news, and neither is a document that
		// isn't one.
		assert!(newer(r#"{"version":"0.0.1"}"#, "0.0.1").is_none());
		assert!(newer("not json", "0.0.1").is_none());
		assert!(newer(r#"{"notes":"hi"}"#, "0.0.1").is_none());
	}

	#[test]
	fn only_a_risen_count_is_news() {
		let one =
			r#"[{"id":"babab_dabab","owner":"john","props":{"title":"Groceries (edit)"}}]"#;
		let two = r#"[{"id":"babab_dabab","owner":"john"},
			{"id":"babab_dabad","owner":"anna","props":{"title":"Trip (edit)"}}]"#;
		let none = |_: &str| None;
		// Never held it: a first sight is not a rise.
		assert!(risen(None, two, Some("john"), none).is_empty());
		// Held the same, or more: nothing.
		assert!(risen(Some(two), two, Some("john"), none).is_empty());
		assert!(risen(Some(two), one, Some("john"), none).is_empty());
		// One more than we held, and it names only the new one.
		let up = risen(Some(one), two, Some("john"), none);
		assert_eq!(up.len(), 1);
		assert_eq!(up[0].key, "babab_dabad");
		assert_eq!(up[0].what, "Trip", "the op stamp is our plumbing");
		assert_eq!(up[0].who.as_deref(), Some("anna"));
		assert_eq!(up[0].path, "/app/chunk/conflicts");
	}

	#[test]
	fn the_other_side_is_whoever_isnt_you() {
		// Our own write lost the race, so the copy is ours: the original's
		// owner is the one to name.
		assert_eq!(
			other_side(Some("john"), Some("john"), Some("anna")).as_deref(),
			Some("anna")
		);
		// Somebody else's write made the copy: that's them.
		assert_eq!(
			other_side(Some("john"), Some("anna"), Some("john")).as_deref(),
			Some("anna")
		);
		// Nobody to name is no body line, not a sentence with a hole.
		assert_eq!(other_side(Some("john"), Some("john"), Some("john")), None);
		assert_eq!(other_side(Some("john"), None, None), None);
	}

	#[test]
	fn a_note_of_our_own_is_never_shared_with_us() {
		let view = r#"{"owner":"john","props":{"title":"Groceries"}}"#;
		assert!(shared_from("babab_dabab", view, Some("john")).is_none());
		let item = shared_from("babab_dabab", view, Some("anna")).unwrap();
		assert_eq!(item.who.as_deref(), Some("john"));
		assert_eq!(item.what, "Groceries");
		assert_eq!(item.path, "/app/chunk/edit/babab_dabab");
		// A view that won't say whose it is can't be told from our own.
		assert!(shared_from("babab_dabab", r#"{"props":{}}"#, Some("anna")).is_none());
	}

	#[test]
	fn the_told_set_survives_a_restart_and_stays_bounded() {
		let path = std::env::temp_dir()
			.join(format!("talebox_told_{}", std::process::id()))
			.join("notices.json");
		std::fs::remove_file(&path).ok();
		let mut told = Told::open(Some(path.clone()));
		assert!(told.mark("shared:babab_dabab"));
		assert!(!told.mark("shared:babab_dabab"));
		told.save();

		// Reopened — the app was closed and started again
		let mut again = Told::open(Some(path.clone()));
		assert!(!again.mark("shared:babab_dabab"));

		// The oldest fall off rather than growing forever
		for n in 0..TOLD_MAX + 10 {
			again.mark(&format!("shared:{n}"));
		}
		assert!(again.said.len() <= TOLD_MAX);
		assert!(again.mark("shared:babab_dabab"), "the old key aged out");
		std::fs::remove_file(&path).ok();
	}

	#[test]
	fn only_a_platform_with_a_voice_speaks_off_its_own_pings() {
		// A phone is woken and pinged about the same share. If the ping ran
		// the projection on its way past, the told-set would move and the
		// doorbell landing a moment later would find nothing to say — the
		// one place the phone must not go quiet. The desktop is the thing
		// that stays running, so there it is the ping that speaks.
		assert_eq!(SPEAKS_FOR_ITSELF, cfg!(desktop));
	}

	#[test]
	fn the_headless_record_keeps_its_shape() {
		// `test app` matches on these fields; moving one breaks the lane
		// silently, which is the worst way for a lane to break.
		let notices = compose(Kind::Shared, &[shared_item("babab_dabab", "anna")]);
		assert_eq!(notices.len(), 1);
		let printed = notices[0].record();
		assert_eq!(printed["event"], "notice");
		assert_eq!(printed["kind"], "shared");
		assert_eq!(printed["id"], "talebox-shared");
		assert_eq!(printed["title"], "anna shared a note with you.");
		assert_eq!(printed["body"], Value::Null);
		assert_eq!(printed["path"], "/app/chunk/edit/babab_dabab");
	}

	// ── Chats (`docs/tavla.md` §6) ─────────────────────────────────────

	/// One `Summary` row as the box answers it, unread at `updated = 1`.
	fn chat_row(id: &str, title: &str, who: &str, people: &[&str]) -> Value {
		chat_row_named(id, title, who, people, true)
	}

	/// [`chat_row`] with the row's own word on whether `title` is a name
	/// (`Summary::named`): `false` is a room whose title is its first line.
	fn chat_row_named(id: &str, title: &str, who: &str, people: &[&str], named: bool) -> Value {
		serde_json::json!({
			"id": id,
			"title": title,
			"named": named,
			"unread": true,
			"updated": 1,
			"members": people,
			"last": { "author": who, "name": who, "preview": "…", "at": 1 },
		})
	}

	fn chat(id: &str, title: &str, who: &str, people: &[&str]) -> Item {
		chat_item(&chat_row(id, title, who, people), id)
	}

	/// A room that wears no name: its `title` is the first thing said
	/// (`conversation::view::title`).
	fn chat_unnamed(id: &str, title: &str, who: &str, people: &[&str]) -> Item {
		chat_item(&chat_row_named(id, title, who, people, false), id)
	}

	/// A sidebar as the box answers it: these rooms, each unread at
	/// `updated = 1` (or read), in the list's own order.
	fn sidebar(rooms: &[(&str, bool)]) -> String { sidebar_at(rooms, 1) }

	/// [`sidebar`] at a given `updated`, so a message **later in the same spell**
	/// is a row whose stamp moved and whose dot stayed.
	fn sidebar_at(rooms: &[(&str, bool)], updated: u64) -> String {
		let rows: Vec<Value> = rooms
			.iter()
			.map(|(id, unread)| {
				serde_json::json!({
					"id": id,
					"title": "Groceries",
					"named": true,
					"unread": unread,
					"updated": updated,
					"members": ["me", "anna"],
					"last": {"author": "anna", "name": "anna", "preview": "…", "at": 1},
				})
			})
			.collect();
		serde_json::to_string(&rows).expect("a sidebar is json")
	}

	/// A budget that has already announced the rooms `first` says are unread —
	/// the watermark a rise is read against is the row's own, never the
	/// process's ([`Notify::chat_look`]).
	fn announced(first: &str) -> (Notify, Arc<Heard>) {
		let (notify, heard) = notifier();
		let rooms = notify.chat_look(first);
		notify.offer(Kind::Chats, rooms.risen);
		notify.flush(Kind::Chats);
		(notify, heard)
	}

	#[test]
	fn the_chat_paths_are_the_shells_own() {
		assert_eq!(tavla_path(), "/app/tavla");
		// A room is a query on the island and never a route of its own — the
		// island reads it back out of the address bar
		// (`web/apps/tavla/lib/link.js`, `room_in`).
		assert_eq!(chat_path("babab_dabab"), "/app/tavla?c=babab_dabab");
	}

	#[test]
	fn the_chat_sentence_names_the_room_and_the_voice() {
		let finished = chat_notice(&chat("c", "Groceries", "Lyra", &["me", "anna"]));
		assert_eq!(finished.title, "Lyra finished in Groceries.");
		assert_eq!(finished.body, None);
		assert_eq!(finished.path, "/app/tavla?c=c");
		assert_eq!(finished.id, "talebox-chat-c", "a bubble per room");

		let wrote = chat_notice(&chat("c", "the kitchen", "anna", &["me", "anna"]));
		assert_eq!(wrote.title, "anna wrote in the kitchen.");

		// Nobody the view could name: the room is still worth naming, and the
		// verb must not claim the box answered.
		let mut nameless = chat("c", "Groceries", "anna", &["me", "anna"]);
		nameless.who = None;
		nameless.by_box = true;
		assert_eq!(chat_notice(&nameless).title, "Someone wrote in Groceries.");
	}

	/// **An unnamed room is never named in the sentence** (`docs/tavla.md` §6): a
	/// room that wears no name has its `title` derived from the first thing said
	/// (`conversation::view::title`), and the drawer never shows it — so the
	/// sentence says that somebody spoke and not the room's first line (the owner,
	/// seeing `milo wrote in Hi there.`).
	#[test]
	fn an_unnamed_room_is_not_named_in_the_sentence() {
		let said = chat_notice(&chat_unnamed("c", "Hi there", "milo", &["me", "milo"]));
		assert_eq!(said.title, "milo said something.");
		assert_eq!(said.body, None);
		assert_eq!(said.path, "/app/tavla?c=c");

		// The box's last word gets the same treatment: unnamed is unnamed.
		let said = chat_notice(&chat_unnamed("c", "Hi there", "Lyra", &["me", "milo"]));
		assert_eq!(said.title, "Lyra said something.");

		// Nobody the view could name, in a room with no name: still honest.
		let mut nobody = chat_unnamed("c", "Hi there", "milo", &["me", "milo"]);
		nobody.who = None;
		assert_eq!(chat_notice(&nobody).title, "Someone said something.");

		// A room that *wears* a name is untouched.
		let named = chat("c", "Groceries", "anna", &["me", "anna"]);
		assert_eq!(chat_notice(&named).title, "anna wrote in Groceries.");
	}

	#[test]
	fn a_room_row_says_whether_its_title_is_a_name() {
		assert!(chat("c", "Groceries", "anna", &["me"]).named);
		assert!(!chat_unnamed("c", "Hi there", "anna", &["me"]).named);
	}

	#[test]
	fn the_box_finished_and_a_person_wrote() {
		// The room's people are its `members`. The box is not one of them — it
		// is in every room without being a person in it (§0) — and that is the
		// whole distinction a sentence turns on.
		assert!(chat("c", "Groceries", "Lyra", &["me", "anna"]).by_box);
		assert!(!chat("c", "Groceries", "anna", &["me", "anna"]).by_box);
		// Its own chat: one person, so the box's answers stand out from theirs.
		assert!(chat("c", "Groceries", "Lyra", &["me"]).by_box);
		assert!(!chat("c", "Groceries", "me", &["me"]).by_box);
	}

	#[test]
	fn a_room_with_no_name_of_its_own_is_still_a_place() {
		// "New chat" is the box's placeholder (`conversation::view::title`): in
		// a sentence it says nothing, and the room is named generically instead.
		assert_eq!(chat_unnamed("c", "New chat", "anna", &["me"]).what, "a chat");
		assert_eq!(chat_unnamed("c", "", "anna", &["me"]).what, "a chat");
		assert_eq!(chat("c", "Groceries", "anna", &["me"]).what, "Groceries");
	}

	/// **One bubble per room, with its own id** (`docs/tavla.md` §6). Today's
	/// one-id-per-kind rule made a second room's bubble replace the first and
	/// left no room's bubble takeable alone; two rooms are two bubbles now, each
	/// clicking through to its own room.
	#[test]
	fn each_room_gets_its_own_bubble_and_click() {
		let one = chat("babab_dabab", "Groceries", "anna", &["me", "anna"]);
		let two = chat("dabab_babab", "the kitchen", "anna", &["me", "anna"]);
		let notices = compose(Kind::Chats, &[one, two]);
		assert_eq!(notices.len(), 2, "never one bubble for two rooms");
		assert_eq!(notices[0].id, "talebox-chat-babab_dabab");
		assert_eq!(notices[1].id, "talebox-chat-dabab_babab");
		assert_eq!(notices[0].path, "/app/tavla?c=babab_dabab");
		assert_eq!(notices[1].path, "/app/tavla?c=dabab_babab");
	}

	/// **The rule.** A room is news when `now` says it is unread at a
	/// `Summary::updated` this device has not announced — a **watermark**, not a
	/// set of rooms ([`Told::chat_watermarks`]). A device that announced the
	/// room at an older stamp hears it again; one that announced this exact
	/// stamp does not.
	#[test]
	fn a_room_is_news_at_every_stamp_it_has_not_announced() {
		let now = r#"[
			{"id":"babab_dabab","title":"Groceries","unread":true,"updated":3,
			 "members":["me"],
			 "last":{"author":"assistant","name":"Lyra","preview":"…","at":3}},
			{"id":"dabab_babab","title":"the kitchen","unread":true,"updated":2,
			 "members":["me","anna"],
			 "last":{"author":"anna","name":"anna","preview":"…","at":2}},
			{"id":"kabab_dabad","title":"Trip","unread":false,"updated":1,
			 "members":["me","anna"]}
		]"#;
		// Groceries is known at an older stamp; the kitchen at the current one.
		let announced = HashMap::from([
			("babab_dabab".to_owned(), 2),
			("dabab_babab".to_owned(), 2),
		]);
		let risen = turned_unread(&announced, now);
		assert_eq!(risen.len(), 1, "one room moved on, and only one");
		assert_eq!(risen[0].key, "babab_dabab:3", "the key is the stamp");
		assert_eq!(risen[0].what, "Groceries");
		assert_eq!(risen[0].who.as_deref(), Some("Lyra"));
		assert!(risen[0].by_box);
		assert_eq!(risen[0].path, "/app/tavla?c=babab_dabab");
		assert!(!risen[0].alert, "the spell is already buzzing");
		// Nothing announced: both unread rooms are news, and each alerts.
		let fresh = turned_unread(&HashMap::new(), now);
		assert_eq!(fresh.len(), 2);
		assert!(fresh.iter().all(|item| item.alert));
		// Announced at the exact stamps: nothing at all.
		let current = HashMap::from([
			("babab_dabab".to_owned(), 3),
			("dabab_babab".to_owned(), 2),
		]);
		assert!(turned_unread(&current, now).is_empty());
	}

	/// **The bug this row's memory was rewritten for.** A phone's app process is
	/// alive: its own socket walks the mirror milliseconds after a message, so
	/// the cache holds the very rise the wake was rung for. The ping's look says
	/// nothing ([`SPEAKS_FOR_ITSELF`]) and moves nothing, so the wake behind it
	/// still has news.
	#[test]
	fn a_ping_that_says_nothing_leaves_the_wake_something_to_say() {
		let (notify, heard) = notifier();
		let unread = sidebar(&[("dabab_babab", true)]);
		assert_eq!(notify.chat_look(&unread).risen.len(), 1, "the look saw it");
		assert!(heard.0.mlock().is_empty(), "and said nothing");
		// The wake looks a moment later, at the same sidebar: still news.
		let wake = notify.chat_look(&unread);
		assert_eq!(wake.risen.len(), 1, "the ping did not eat the wake's news");
		assert_eq!(wake.risen[0].key, "dabab_babab:1");
	}

	/// **In front says nothing and remembers** (`docs/tavla.md` §6): the room
	/// arrived on the screen the member is looking at, so the bubble is hushed —
	/// and the same stamp is never said to them later.
	#[test]
	fn in_front_hushes_a_room_and_it_does_not_bubble_after() {
		let (notify, heard) = notifier();
		let unread = sidebar(&[("dabab_babab", true)]);
		let rooms = notify.chat_look(&unread);
		assert_eq!(rooms.risen.len(), 1);
		notify.hush(Kind::Chats, &rooms.risen);
		assert!(heard.0.mlock().is_empty(), "in front says nothing");
		assert!(notify.chat_look(&unread).risen.is_empty(), "…and remembers");
	}

	/// **Reading is the reset button, and ignoring is not** (`docs/tavla.md`
	/// §5): the watermark clears the dot, the bubble comes down, and the next
	/// message there is the first of a new spell — news again, and it alerts.
	#[test]
	fn reading_takes_the_bubble_down_and_ends_the_spell() {
		let (notify, heard) = announced(&sidebar(&[("dabab_babab", true)]));
		assert_eq!(heard.0.mlock().len(), 1);
		// Ignoring it is not news: the same stamp has been said.
		assert!(
			notify
				.chat_look(&sidebar(&[("dabab_babab", true)]))
				.risen
				.is_empty()
		);
		// A second message in the spell is a silent update, not a second buzz.
		let again = notify.chat_look(&sidebar_at(&[("dabab_babab", true)], 2));
		assert_eq!(again.risen.len(), 1);
		assert!(!again.risen[0].alert);
		assert_eq!(again.risen[0].key, "dabab_babab:2");
		// Read: the look says the bubble comes down, and it goes.
		let read = notify.chat_look(&sidebar(&[("dabab_babab", false)]));
		assert!(read.risen.is_empty());
		assert_eq!(read.read, vec!["dabab_babab".to_owned()]);
		let gone = notify.withdraw(&read.read);
		assert_eq!(gone.len(), 1);
		assert!(gone[0].clear);
		assert_eq!(gone[0].id, "talebox-chat-dabab_babab");
		// The next message there is the first of a new spell, so it alerts.
		let again = notify.chat_look(&sidebar(&[("dabab_babab", true)]));
		assert_eq!(again.risen.len(), 1);
		assert!(again.risen[0].alert);
		// …and a room that was never announced is never withdrawn.
		let (quiet, _) = notifier();
		assert!(quiet.withdraw(&["nothing".to_owned()]).is_empty());
	}

	/// A room that leaves the sidebar is read too: nothing that is not there can
	/// be news, and a memory that kept it would grow forever. The look answers
	/// it as a bubble to take down, not as a silence nobody sees.
	#[test]
	fn a_room_that_left_the_sidebar_is_withdrawn() {
		let (notify, _) = announced(&sidebar(&[("dabab_babab", true)]));
		let gone = notify.chat_look(&sidebar(&[]));
		assert!(gone.risen.is_empty());
		assert_eq!(gone.read, vec!["dabab_babab".to_owned()]);
		assert_eq!(notify.withdraw(&gone.read).len(), 1);
		// The id coming back unread is news, exactly as it would be new.
		let back = notify.chat_look(&sidebar(&[("dabab_babab", true)]));
		assert_eq!(back.risen.len(), 1);
		assert!(back.risen[0].alert);
	}

	/// The row's memory is the told-set's own keys, and the row is the one that
	/// takes them back out: `chat_watermarks` is how a look reads its stamp back,
	/// and `forget_room` is what makes reading the reset button
	/// (`docs/notifications.md`, "The budget"; docs/tavla.md §5).
	#[test]
	fn a_row_that_remembers_for_itself_reads_back_and_forgets() {
		let mut told = Told::open(None);
		assert!(!told.forget_room("babab_dabab"), "nothing to forget");
		assert!(told.mark("chats:babab_dabab:3"));
		assert!(told.mark("chats:babab_dabab:5"));
		assert!(told.mark("chats:dabab_babab:2"));
		assert!(told.mark("shared:a-note"));
		// The newest stamp is the watermark, and another row's key is not a room.
		assert_eq!(
			told.chat_watermarks(),
			HashMap::from([
				("babab_dabab".to_owned(), 5),
				("dabab_babab".to_owned(), 2),
			])
		);
		assert!(told.forget_room("babab_dabab"));
		assert!(!told.forget_room("babab_dabab"));
		assert_eq!(
			told.chat_watermarks(),
			HashMap::from([("dabab_babab".to_owned(), 2)])
		);
		// A key that is no stamp is nobody's watermark.
		assert!(told.mark("chats:kabab_dabad:not-a-stamp"));
		assert_eq!(told.chat_watermarks().len(), 1);
	}

	/// **A watermark survives a restart**, and the bubble's own id does too: it
	/// is derived from the room and never a counter, so a phone that comes back
	/// to a room's bubble takes the same one down (`docs/notifications.md`,
	/// "Honest residue").
	#[test]
	fn the_watermark_and_the_bubble_id_survive_a_restart() {
		let path = std::env::temp_dir()
			.join(format!("talebox_watermark_{}", std::process::id()))
			.join("notices.json");
		std::fs::remove_file(&path).ok();
		let mut told = Told::open(Some(path.clone()));
		assert!(told.mark("chats:c:5"));
		told.save();
		let again = Told::open(Some(path.clone()));
		assert_eq!(again.chat_watermarks(), HashMap::from([("c".to_owned(), 5)]));
		assert_eq!(chat_id("c"), "talebox-chat-c");
		std::fs::remove_file(&path).ok();
	}

	#[test]
	fn a_chat_record_keeps_its_shape() {
		let notice = chat_notice(&chat("babab_dabab", "Groceries", "anna", &[
			"me", "anna",
		]));
		let printed = notice.record();
		assert_eq!(printed["event"], "notice");
		assert_eq!(printed["kind"], "chats");
		assert_eq!(printed["id"], "talebox-chat-babab_dabab");
		assert_eq!(printed["title"], "anna wrote in Groceries.");
		assert_eq!(printed["body"], Value::Null);
		assert_eq!(printed["path"], "/app/tavla?c=babab_dabab");
		assert_eq!(printed["alert"], true);
		assert_eq!(printed["clear"], false);
	}

	/// **A bubble coming down is a record of its own** (`Notices.kt::say`): no
	/// title, nothing to click, and the room's own id to cancel.
	#[test]
	fn a_clearing_record_carries_the_room_and_nothing_else() {
		let printed = Notice::clearing("babab_dabab").record();
		assert_eq!(printed["event"], "notice");
		assert_eq!(printed["kind"], "chats");
		assert_eq!(printed["id"], "talebox-chat-babab_dabab");
		assert_eq!(printed["title"], "");
		assert_eq!(printed["body"], Value::Null);
		assert_eq!(printed["path"], "");
		assert_eq!(printed["clear"], true);
		assert_eq!(printed["alert"], false);
	}
}
