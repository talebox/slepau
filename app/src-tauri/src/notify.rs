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
//!
//! **A room's bubble carries two actions** (`Notices.kt`), both gated by the
//! record's own `node` — present on a room's bubble alone: `Mark as read` (the
//! member's own `/seen`, `crate::wake::mark_seen`) and `Reply`, whose typed
//! words ride the door and land as a plain message (`crate::wake::reply`). The
//! phone composes neither: the room is derived here (`chat_room_of_bubble`) and
//! the words are the member's.

use std::{
	collections::{HashMap, HashSet},
	path::PathBuf,
	sync::{
		Arc, LazyLock, Mutex,
		atomic::{AtomicBool, Ordering},
	},
	time::Duration,
};

use client::{MutexRecover, family::store::write_atomic, secret::TokenStore};
use log::{debug, info, warn};
use serde_json::Value;
use tauri::{AppHandle, Manager, Runtime};

use crate::{core::Shell, marks::Mark};

/// A click on a notice: `{seq, path}` ([`Opened`]) — the path one of the
/// shell's own, the stamp which tap it was. `bridge.js` turns it into a click
/// on an `<a href>` so the shell's delegator runs `navigate()` **and**
/// `show()` — a bare `navigate()` moves the URL and leaves the old island
/// mounted, which is this codebase's one routing footgun (AGENTS.md, "Shell &
/// island navigation") — and the same stamp is what lets a **cold** start's
/// queued read ([`open_current`]) and a warm emit of the one tap apply exactly
/// once between them.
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

/// **How many messages one chat bubble shows.** A collapsed bubble shows one
/// line and an expanded one a glance, not a scrollback — so the tail is the
/// newest few, and the fetch that brings it is bounded here.
const TAIL_MESSAGES: usize = 5;

/// **How many rising rooms one wake fetches a tail for.** A shade shows about
/// this many rooms at once; a storm of rooms turning unread must not become a
/// storm of requests on a phone that was just woken, so the rest keep their
/// sentence and no tail.
const TAIL_ROOMS: usize = 3;

/// How often the same version is mentioned again: **once a week**, for as long
/// as the build is behind. The week rides the told-set key
/// (`update:<version>:<week>`), so there is no clock and no second state —
/// next week is a different key and says again.
pub const REMIND_EVERY: u64 = 7 * 24 * 60 * 60;

/// The chat group's summary bubble — one stable id, taken down when the last
/// room is read ([`Notify::withdraw`]). `talebox-chat-<room>` can never
/// collide with it: a room's id is a proquint.
const SUMMARY_ID: &str = "talebox-chats-summary";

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

	/// **The group a bubble stands in** (`Notices.kt` `setGroup`). One key per
	/// kind, so the shade compresses each kind on its own: every room shares
	/// `talebox:chats` (with a summary), and a `talebox:update` bubble stands
	/// alone — a burst of chats can never swallow it.
	pub fn group(self) -> &'static str {
		match self {
			Kind::Shared => "talebox:shared",
			Kind::Conflict => "talebox:conflict",
			Kind::Update => "talebox:update",
			Kind::Chats => "talebox:chats",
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
	/// that wears no name — `named` false, a title the box derived and not one it
	/// was given — is no name to say out loud, so the room row says
	/// `milo said something.` and never names it (§6). True for every row but a
	/// chat; a thing is always named by its `what`.
	pub named: bool,
	/// **Is this room a pair** — exactly one other person (`Summary::pair`)? The
	/// row's own word, from the box's own read of the pair rule
	/// (`conversation::view::others`): a pair's sentence never names the room,
	/// because `what` is the other person and the sentence already says who
	/// spoke, so `milo wrote in milo.` is nobody's. True only for a chat row;
	/// absent reads as a group, so a row from before this field still names its
	/// room.
	pub pair: bool,
	/// **May this bubble buzz?** False for a room's later message in the same
	/// unread spell: the text changes and the shade shows it, and nothing
	/// alerts a second time (§6). True for a room's first message in a spell,
	/// and for every other row.
	pub alert: bool,
	/// **This room's own read mark on this box** (`Summary::seen`,
	/// `Owned::seen_of`): the node the member's watermark has reached, which
	/// [`tails`] asks the room past so the bubble shows only what is new. `None`
	/// when the box holds no mark for them — the ask is the newest few, as
	/// before. A working field like [`Bubble::node`]: never in the record.
	pub since: Option<String>,
	/// **The lines a chat bubble shows**, oldest last — the room's tail, and
	/// only ever for a room that is actually rising ([`tails`]). Empty for
	/// every other row and for a room whose tail was not worth a request.
	pub tail: Vec<Bubble>,
	/// **The member's own name** ([`member`]): who holds this phone, off the
	/// claims this device cached for `/auth/user` (`crate::http::WHOAMI`). A
	/// room's conversation is *theirs* — its `MessagingStyle` user person is the
	/// owner, never the newest speaker ([`Notice::me`]). `None` for every other
	/// row, and for a device whose session the box never named. A working field
	/// like [`Item::since`]: never in the record.
	pub me: Option<String>,
	/// **The member's own picture on this device**, when their claims name one
	/// ([`member`]): a local path like [`Bubble::face`], so the user person wears
	/// a real face where we hold one ([`Notice::me_face`]). `None` for a member
	/// with no photo — the phone then draws their mark.
	pub me_face: Option<String>,
}

/// **What a message's file is**, as the box that holds the bytes says it
/// ([`kind_of`]): the one honest source, because the tree deliberately keeps
/// no kind (`ViewMessage::attachments`) — a name is the uploader's word, and
/// an extension guess would be a second, worse answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MediaKind {
	/// `image/*` — drawn as the line's picture.
	Photo,
	/// `video/*` — drawn as its still, one millisecond in ([`Media::poster_key`]).
	Video,
	/// `audio/*` — no picture: the line says what it is instead.
	Audio,
	/// Anything else — a document, an archive, a type nobody taught us to draw.
	File,
}

impl MediaKind {
	/// The words a person uses for one and for several — the bubble's body when
	/// the message carried no words of its own ([`Media::said`]).
	fn nouns(self) -> (&'static str, &'static str) {
		match self {
			Self::Photo => ("a photo", "photos"),
			Self::Video => ("a video", "videos"),
			Self::Audio => ("an audio", "audios"),
			Self::File => ("a file", "files"),
		}
	}
}

/// **The files one message carried** ([`tail_lines`]): the newest attachment —
/// the one a glance can show — and enough to say what arrived when the message
/// itself said nothing. A working field like [`Bubble::image`]: never in the
/// record, whose line already carries the composed words and the local picture.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Media {
	/// The newest attachment's own id — the record's `/kurji/<id>`
	/// (`ViewMessage::attachments`), and the key the kind's `HEAD` ([`kind`])
	/// and the picture's fetch ([`blob`]) name it by.
	pub id: String,
	/// The newest attachment's name, as the uploader wrote it: what a single
	/// file is called when the member is told of it ("sent you a file:
	/// report.pdf"), and the line's own words when nothing could be resolved.
	pub name: Option<String>,
	/// How many files the message carried — a count is what a person says for
	/// several ("sent you 4 photos"), where a list of names is a scroll.
	pub count: usize,
	/// **Did the message say words of its own?** Then they stand, the picture
	/// rides along with them, and the file is never described in the body.
	pub words: bool,
	/// **What the box says it is** ([`kind`], [`kind_of`]): `None` until looked
	/// up, and still `None` when the box answered nothing — the line then keeps
	/// the file's own name and shows no picture, exactly as it did before.
	pub kind: Option<MediaKind>,
}

impl Media {
	/// **What this line says once its kind is known**: a person's sentence for
	/// what arrived, in the bubble's body where the speaker is already in the
	/// title ("milo wrote in the kitchen. / sent you a photo"). A single file
	/// carries its own name, because that is the useful thing about it; several
	/// are counted, because names are a scroll. Only a message that said nothing
	/// of its own is ever described ([`Media::words`]) — words the member wrote
	/// are never replaced by a caption about their attachment.
	fn said(&self, kind: MediaKind) -> String {
		let (one, many) = kind.nouns();
		match (self.count, kind) {
			(n, MediaKind::File) if n <= 1 => match &self.name {
				Some(name) => format!("sent you a file: {name}"),
				None => "sent you a file".to_owned(),
			},
			(n, _) if n <= 1 => format!("sent you {one}"),
			(n, _) => format!("sent you {n} {many}"),
		}
	}

	/// **The key the box pre-warms a record's picture at** ([`blob`]), for the
	/// kinds that have one: a picture's 500 rung, and a video's still one
	/// millisecond in (`ss=1`) — frame zero of real-world video is routinely
	/// black, which is why the store pre-warms that key instead of the plain rung
	/// (`web/common/utils/media.js::VIDEO_POSTER_Q`). Audio and a file have no
	/// picture to show: the words are what the member gets.
	fn poster_key(&self) -> Option<String> {
		match self.kind? {
			MediaKind::Photo => Some(format!(
				"/kurji/kurji/{}?type=image/webp&max={IMAGE_MAX}_2",
				self.id
			)),
			MediaKind::Video => Some(format!(
				"/kurji/kurji/{}?type=image/webp&max={IMAGE_MAX}_2&ss=1",
				self.id
			)),
			MediaKind::Audio | MediaKind::File => None,
		}
	}
}

/// **One line a chat bubble shows** — a message in the room, as the record
/// carries it to the phone (`Notices.kt` folds these into a `MessagingStyle`).
/// The words are the view's own and are never rewritten here — except that a
/// message which carried files and said nothing of its own is given the words
/// a person would use ([`speak`]), because a file's name is no sentence.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bubble {
	/// Who said it, in the view's own spelling (`ViewMessage::name`).
	pub who: String,
	/// **Is this the box's own line?** The core's own judgement, never a second
	/// rule here: the transcript says so itself (`ViewMessage::role`,
	/// `slepau/tavla/src/conversation/view.rs::ViewRole::Assistant` — what the
	/// page draws her words with, `AssistantMessage.svelte`), and a row's own
	/// seed says so through `Item::by_box` (a room's `members` tell the box from
	/// a person). A working field like [`Bubble::media`]: never in the record,
	/// whose `mark` carries the answer it picked ([`crate::marks::worn`],
	/// [`Mark::Lyre`]).
	pub by_box: bool,
	/// The words the line shows: the message's own text, or the name of the
	/// file it carried when it said nothing.
	pub text: String,
	/// Unix seconds the view stamped it, or 0 when it would not say.
	pub at: u64,
	/// **The node this line was said at** (`ViewMessage::node`): a read marks a
	/// node and not a time (`web/apps/tavla/lib/read.js::read_node`), so this is
	/// what the bubble's action posts back at `/seen`. A working field like
	/// [`Bubble::media`] — the record's tail carries `at` and never this, and
	/// [`Notice::node`] is the one place it surfaces.
	pub node: Option<String>,
	/// **The files the line's message carried** ([`Media`]), before the box is
	/// asked what they are ([`tail_lines`], [`kind`]) — a working field, never
	/// in the record: the composed words ride `text`, the picture `image`.
	pub media: Option<Media>,
	/// **Where the picture's bytes are on this device**, when we hold them —
	/// the record's `image`. `None` shows no picture.
	pub image: Option<String>,
	/// **Where that line's sender's picture is on this device**, when the wake
	/// found one ([`tails`]) — a local file path for the FileProvider, exactly
	/// like [`Bubble::image`]. `None` shows no picture, and the phone falls
	/// back to its bundled default face (`Notices.kt::conversation`).
	pub face: Option<String>,
	/// **The mark that line's sender wears where there is no picture**
	/// ([`crate::marks::worn`]): the box's lyre where the core calls this line
	/// hers, and otherwise the name's own disc ([`crate::marks::of`] — the
	/// shell's mirror of `mark_of`/`hue_of` in `web/common/utils/identity.js`;
	/// the phone draws both, `Notices.kt::face`). `None` — the bundled grey disc
	/// — only for a line that names nobody, and never alongside a
	/// [`Bubble::face`]: a picture outranks a mark.
	pub mark: Option<Mark>,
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
	/// **The group the bubble stands in** ([`Kind::group`]) — one key per
	/// kind, so an update bubble is never swallowed by a chat burst.
	pub group: String,
	/// **The newest node the bubble drew** — the tail's own last line's node,
	/// and only ever on a room's bubble. A read marks a node and not a time
	/// (`/seen`), so this is what a `Mark as read` action posts back; it also
	/// gates the bubble's `Reply` action, since a row that drew no line is no
	/// room to answer. `None` for every other row, for the chat summary, and for
	/// a bubble coming down, because a clear carries nothing new.
	pub node: Option<String>,
	/// The room's own name, for a `MessagingStyle`'s conversation title —
	/// `None` for a room that wears no name (its title is the first thing
	/// said, which is not a name to show, §6) and for every other row.
	pub room: Option<String>,
	/// **The bubble's own speaker** — the newest line's name, the very speaker
	/// [`Notice::face`]/[`Notice::mark`] are. It is **not** the
	/// `MessagingStyle`'s user person: that is the phone's owner
	/// ([`Notice::me`]), because Android draws a shade-typed reply as theirs.
	/// `None` for every other row.
	pub who: Option<String>,
	/// **The bubble's own speaker's picture on this device** ([`Notice::who`]):
	/// the newest tail line's `face`, and a local path like [`Bubble::face`].
	/// `None` for every other row, and for a speaker whose picture the wake
	/// could not find — the phone falls back to its bundled default face.
	pub face: Option<String>,
	/// **The mark the bubble's own speaker wears where the wake found no
	/// picture for them** ([`Bubble::mark`], [`crate::marks`]): the newest tail
	/// line's, the very speaker [`Notice::face`] is — the owner's ruling is that
	/// the notification's own face wears its speaker's. `None` for every other
	/// row, and for a speaker who names nobody or has a picture.
	pub mark: Option<Mark>,
	/// **The member's own name** ([`Item::me`]): the `MessagingStyle`'s *user
	/// person* — who holds the phone (`Notices.kt::conversation`), **never
	/// [`Notice::who`]**, the bubble's own speaker. `None` for every row that is
	/// not a room's, and for a device whose session the box never named; the
	/// phone then falls back to the app's own name (androidx refuses an empty
	/// one).
	pub me: Option<String>,
	/// **The member's own picture on this device** ([`Item::me_face`]), a local
	/// path like [`Bubble::face`]: the user person wears a real face where the
	/// session's own claims named one.
	pub me_face: Option<String>,
	/// **The member's own mark** where there is no picture: their own disc,
	/// derived from their name like any person's ([`crate::marks::of`]) — never
	/// [`Mark::Lyre`], which is the box's alone. The phone draws it for the user
	/// person so every person in the style still wears a face.
	pub me_mark: Option<Mark>,
	/// **A group summary**, not a sentence of its own: the header a chat group
	/// collapses to (`Notices.kt` `setGroupSummary`). Never a buzz.
	pub summary: bool,
	/// The lines a chat bubble shows, oldest first ([`Bubble`]), empty for
	/// everything else.
	pub tail: Vec<Bubble>,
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
		let mut out: Vec<Notice> = items.iter().map(chat_notice).collect();
		// One summary for the whole group, so a collapsed shade can say how
		// many rooms are waiting without expanding (`Notices.kt`
		// `setGroupSummary`). It is a header and not a bubble: silent, and it
		// comes down when the last room is read ([`Notify::withdraw`]).
		if !items.is_empty() {
			out.push(chat_summary(items));
		}
		return out;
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
		group: kind.group().to_owned(),
		node: None,
		room: None,
		who: None,
		face: None,
		mark: None,
		me: None,
		me_face: None,
		me_mark: None,
		summary: false,
		tail: Vec::new(),
	}]
}

/// The chat group's header (`docs/notifications.md`, "The voice"): **the room
/// with the newest word**, with the count alongside when there is more than one
/// — the room whose announced `updated` is greatest, read off the key
/// (`<room>:<updated>`, [`Told`]), because a windowed desktop look can hold two
/// rooms whose arrival order is not their stamp order. Under [`SUMMARY_ID`], so
/// a new room replaces it rather than stacking, and **silent** — the buzz
/// belongs to the room's own bubble and a spell has only one.
fn chat_summary(items: &[Item]) -> Notice {
	let newest = items
		.iter()
		.fold(None::<(&Item, u64)>, |best, item| {
			let stamp = item
				.key
				.rsplit_once(':')
				.and_then(|(_, stamp)| stamp.parse::<u64>().ok())
				.unwrap_or(0);
			// The first wins a tie, so an unstamped item (a row made by hand)
			// falls back to the order it was offered in.
			match best {
				Some((_, held)) if held >= stamp => best,
				_ => Some((item, stamp)),
			}
		})
		.map(|(item, _)| item)
		.unwrap_or(&items[0]);
	let room = if newest.named {
		newest.what.clone()
	} else {
		"A chat".to_owned()
	};
	Notice {
		kind: Kind::Chats,
		id: SUMMARY_ID.to_owned(),
		title: format!("{room} has new messages."),
		body: (items.len() > 1).then(|| format!("{} chats have new messages.", items.len())),
		path: tavla_path(),
		alert: false,
		clear: false,
		group: Kind::Chats.group().to_owned(),
		node: None,
		room: None,
		who: None,
		face: None,
		mark: None,
		me: None,
		me_face: None,
		me_mark: None,
		summary: true,
		tail: Vec::new(),
	}
}

/// One room's bubble, from its row (`docs/tavla.md` §8): the room, who spoke
/// last, and whether that was the box.
///
/// **A room with no name is never named in the sentence** (§6): `named` false —
/// the row's title is the box's own derivation and not a name it was given —
/// says only that somebody spoke. **And a pair's sentence names no room even
/// when it has a name**: `pair` is true, so the sentence drops the room clause
/// whole — `milo wrote in milo.` is nobody's, because the row is already that
/// person (`conversation::view::row_title`) and the sentence already says who
/// spoke. The bubble's own title still reads the person
/// (`Notice::room`).
fn chat_notice(item: &Item) -> Notice {
	let named = item.named && !item.pair;
	let title = match (named, &item.who, item.by_box) {
		(true, Some(who), true) => format!("{who} finished in {}.", item.what),
		(true, Some(who), false) => format!("{who} wrote in {}.", item.what),
		// Nobody the view could name, but the room has a name: it is still
		// worth naming, and "finished" would claim the box answered.
		(true, None, _) => format!("Someone wrote in {}.", item.what),
		(false, Some(who), _) => format!("{who} said something."),
		(false, None, _) => "Someone said something.".to_owned(),
	};
	// **A silent update must still be a visible one** (§6): the bubble carries
	// the newest line it shows — the tail's last, composed here and never in
	// Kotlin — so a later message in a spell changes what the bubble says
	// though nothing buzzes a second time (the owner, 2026-10-09: *the bubble
	// would stay the same*). The line is the tail's own last, which [`chat_item`]
	// seeds from the row even for a room whose tail was not fetched.
	let body = item.tail.last().map(|line| line.text.clone());
	// **The newest node the bubble drew**: the tail's own last line's node,
	// seeded from the row even when the tail was not fetched. It is the one
	// field a `Mark as read` action needs, and `None` — no action — for a room
	// whose row said no node.
	let node = item.tail.last().and_then(|line| line.node.clone());
	// **The bubble's own speaker's face**: the newest line's picture, which
	// [`tails`] looked up from the family's roster. `None` — the phone's
	// bundled default — for a room whose speaker has no picture. The phone draws
	// it as the notification's own face (the shade's large icon), because the
	// `MessagingStyle`'s user person is the *member's* now, not the speaker's.
	let face = item.tail.last().and_then(|line| line.face.clone());
	// …and **its mark**, from the same line: the notification's own face wears
	// what its speaker wears where the wake found no picture — her lyre where
	// the newest line is the box's ([`tails`], [`crate::marks::worn`]).
	let mark = item.tail.last().and_then(|line| line.mark.clone());
	// **The member's own mark** ([`Item::me`]): the user person — the phone's
	// owner — is a person like any other, so they wear the disc their own name
	// derives where the claims name no picture. Never [`Mark::Lyre`]: that is the
	// box's alone.
	let me_mark = item.me.as_deref().and_then(crate::marks::of);
	Notice {
		kind: Kind::Chats,
		id: chat_id(chat_room(&item.key)),
		title,
		body,
		path: item.path.clone(),
		alert: item.alert,
		clear: false,
		group: Kind::Chats.group().to_owned(),
		node,
		// An unnamed room is never named (§6), so it gets no conversation
		// title either — the tail's own speakers carry the bubble. **A pair's
		// does**: the sentence drops the room clause, but the bubble is still
		// headed by the person the row is (`Summary::title`), and `None` here
		// would take the phone's own conversation title away.
		room: (item.named || item.pair).then(|| item.what.clone()),
		who: item.who.clone(),
		face,
		mark,
		me: item.me.clone(),
		me_face: item.me_face.clone(),
		me_mark,
		summary: false,
		tail: item.tail.clone(),
	}
}

/// The room a chat row's told-set key names. A chat key carries the room
/// **and** the `updated` it announced (`<room>:<updated>`, [`Told`]), so the
/// room is the part before the stamp.
fn chat_room(key: &str) -> &str { key.rsplit_once(':').map_or(key, |(room, _)| room) }

/// The one spelling of the prefix [`chat_id`] composes and
/// [`chat_room_of_bubble`] strips.
const CHAT_PREFIX: &str = "talebox-chat-";

/// **A room's bubble's own name**: `Kind::Chats` plus the room, stable across
/// restarts, so a second room's bubble never replaces the first and one
/// room's bubble can be taken down without touching the others (§6).
fn chat_id(room: &str) -> String { format!("{CHAT_PREFIX}{room}") }

/// **The room a bubble's own id names**, or nothing: the inverse of
/// [`chat_id`]. A `Mark as read` action carries the record's opaque `id` back
/// across the door and never a room of its own (`Notices.kt` composes and
/// parses nothing), so the room is derived here — the one spelling of the
/// prefix, read in both directions.
pub fn chat_room_of_bubble(id: &str) -> Option<&str> {
	id.strip_prefix(CHAT_PREFIX).filter(|room| !room.is_empty())
}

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
			group: Kind::Chats.group().to_owned(),
			node: None,
			room: None,
			who: None,
			face: None,
			mark: None,
			me: None,
			me_face: None,
			me_mark: None,
			summary: false,
			tail: Vec::new(),
		}
	}

	/// **The chat group's header coming down**: the last room was read, so
	/// there is nothing left to summarise ([`Notify::withdraw`]).
	fn clearing_summary() -> Self {
		Self {
			kind: Kind::Chats,
			id: SUMMARY_ID.to_owned(),
			title: String::new(),
			body: None,
			path: String::new(),
			alert: false,
			clear: true,
			group: Kind::Chats.group().to_owned(),
			node: None,
			room: None,
			who: None,
			face: None,
			mark: None,
			me: None,
			me_face: None,
			me_mark: None,
			summary: true,
			tail: Vec::new(),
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
			"group": self.group,
			"node": self.node,
			"room": self.room,
			"who": self.who,
			"face": self.face,
			"mark": self.mark,
			"me": self.me,
			"me_face": self.me_face,
			"me_mark": self.me_mark,
			"summary": self.summary,
			"tail": self
				.tail
				.iter()
				.map(|line| {
					serde_json::json!({
						"who": line.who,
						"text": line.text,
						"at": line.at,
						"image": line.image,
						"face": line.face,
						"mark": line.mark,
					})
				})
				.collect::<Vec<_>>(),
		})
	}
}

// ── delivery ───────────────────────────────────────────────────────────

/// What a click does: hand the shell a path to open. Every deliverer gets
/// one, so none of them has to know what a webview is.
pub type Open = Arc<dyn Fn(&Opened) + Send + Sync>;

/// One path, and which tap it was.
///
/// The `seq` is what lets a **warm** emit and the cold-start read of the
/// same tap apply exactly once between them (`bridge.js`): both carry it,
/// and the shell skips anything it has already acted on.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct Opened {
	pub seq: u64,
	pub path: String,
}

/// The one way back into the shell from a thread that holds no `AppHandle`.
///
/// A bubble tapped on a phone comes back as an Intent, and an Intent
/// reaches us through [`crate::wake`]'s JNI door: a plain function, on
/// Android's own thread, with nothing of Tauri's in its hand. The app says
/// once — at setup — what "open this path" means, and the door calls it.
static OPENER: Mutex<Option<Open>> = Mutex::new(None);

/// The last path a tap asked for, beside a stamp — the shape
/// `deeplink::Links` keeps a cold start's URL in, for the same reason. A tap
/// that **launched** the app lands in `MainActivity.onCreate`, before the
/// webview has loaded a page, and Tauri does not replay an event to a
/// listener that was not registered yet: the emit falls into the void and the
/// shell lands on the place it remembered instead. So [`open`] **stores as
/// well as emits**, and the shell takes the store once at load
/// ([`open_current`]).
static OPENED: Mutex<(u64, Option<Opened>)> = Mutex::new((0, None));

/// Says what opening a path means, once, from `setup`. Whatever arrived
/// before there was an opener goes out now — and stays stored, because the
/// listener it goes out to may not exist yet and the webview's own read is
/// what catches a cold start.
pub fn opens_with(open: Open) {
	*OPENER.mlock() = Some(open.clone());
	if let Some(opened) = OPENED.mlock().1.clone() {
		open(&opened);
	}
}

/// Open one of the shell's own paths, from anywhere: **store it and emit it**.
/// The store is a cold start's only door; the emit is what a live page hears.
pub fn open(path: &str) {
	let opened = {
		let mut guard = OPENED.mlock();
		guard.0 += 1;
		let opened = Opened {
			seq: guard.0,
			path: path.to_owned(),
		};
		guard.1 = Some(opened.clone());
		opened
	};
	if let Some(open) = OPENER.mlock().clone() {
		open(&opened);
	}
}

/// The cold-start read: what the webview asks for once its listener is up.
/// Takes (never peeks), so a page reload does not re-open a tap already acted
/// on.
#[tauri::command]
pub fn open_current() -> Option<Opened> { OPENED.mlock().1.take() }

/// How a composed notice reaches a person. Three of them, because three
/// places need one and none can do the others' job.
pub trait Deliver: Send + Sync {
	fn deliver(&self, notice: &Notice);
}

/// The desktop's own notification service. `notify-rust` and not a Tauri
/// plugin: a plugin is reached over the IPC, and the webview is not getting
/// a way to raise notifications — the ACL stays `core:default`.
///
/// **Every bubble is said on a thread of its own.** [`Native::deliver`] hands
/// the notice down a channel and returns; the thread behind it owns no
/// reactor and does both the standing-id bookkeeping and the blocking
/// `show()`. The reason is the doorbell: its sentence is composed inside a
/// tokio task (`say`'s two-second window), and `notify-rust`'s D-Bus call is
/// std-blocking — and zbus's bridge may want a runtime of its own, which a
/// `block_on` from a tokio worker answers with "Cannot start a runtime from
/// within a runtime". Saying on a thread that owns no reactor is the same
/// reason the action handle already waits on one.
#[cfg(desktop)]
pub struct Native {
	/// The tube to the thread that says — one for the life of the process, so
	/// bubbles are said in the order they were delivered, a `clear` and the
	/// next bubble sharing an id included.
	outbox: Mutex<std::sync::mpsc::Sender<Notice>>,
}

/// One bubble as the service takes it: what it says, which service id it
/// replaces, and where a click goes. Nothing of the row that composed it —
/// the service knows bubbles, [`Notice`] is the row.
#[cfg(desktop)]
#[derive(Clone, Debug)]
struct Post {
	/// The service id this bubble replaces, when one is still standing.
	replaces: Option<u32>,
	title: String,
	body: Option<String>,
	/// Where a click opens ([`open`]).
	path: String,
}

/// Who says a [`Post`]. The production one is `notify-rust`; a test records
/// instead, which is how "the saying happens on a thread that owns no
/// runtime" is provable without a D-Bus session.
#[cfg(desktop)]
trait Speaker: Send + Sync {
	/// Say one bubble; the service id it was given, when the service took it.
	fn show(&self, post: Post) -> Option<u32>;
}

#[cfg(desktop)]
impl Native {
	pub fn new() -> Self { Self::speaking(Arc::new(NotifyRust)) }

	/// [`Native::new`], with something other than notify-rust to say the bubble.
	fn speaking(speaker: Arc<dyn Speaker>) -> Self {
		let (outbox, inbox) = std::sync::mpsc::channel();
		// **The bubble each id last put up**, by the id the service gave it.
		// Handing it back is what makes the second one *replace* the first
		// instead of stacking behind it — the ids are the server's own, so
		// nothing here can stomp another app's notification. Keyed by
		// [`Notice::id`], so the chat row's per-room bubbles stand apart. Only
		// the delivery thread ever touches it, so a clear and the bubble behind
		// it cannot race.
		let standing = Mutex::new(HashMap::new());
		std::thread::Builder::new()
			.name("talebox-notices".to_owned())
			.spawn(move || {
				while let Ok(notice) = inbox.recv() {
					tell(speaker.as_ref(), &standing, &notice);
				}
			})
			// A machine that cannot start one thread has no notification service
			// either; the sends below then fail quietly.
			.ok();
		Self {
			outbox: Mutex::new(outbox),
		}
	}
}

#[cfg(desktop)]
impl Deliver for Native {
	fn deliver(&self, notice: &Notice) {
		if self.outbox.mlock().send(notice.clone()).is_err() {
			debug!("Nobody is listening for notices; the delivery thread is gone.");
		}
	}
}

/// **One notice, said.** The body of the delivery thread: a clear forgets the
/// standing id, and a sentence is composed through the seam and its service id
/// remembered so the next bubble under that id replaces it.
///
/// **A bubble coming down.** The desktop's own service has no close-by-id —
/// `notify-rust` closes through the handle a click is already waiting on — and
/// a desktop bubble only ever stands while the window is behind something
/// else, where reading never happens (`say` hushes in front). So a clear
/// forgets the standing id, which is what makes the room's next bubble fresh,
/// and says so at `debug` rather than claim a bubble it cannot take down. On a
/// phone the OS channel owns this (`Notices.kt::say`).
#[cfg(desktop)]
fn tell(speaker: &dyn Speaker, standing: &Mutex<HashMap<String, u32>>, notice: &Notice) {
	if notice.clear {
		standing.mlock().remove(&notice.id);
		debug!("Nothing to close for {} here.", notice.id);
		return;
	}
	let post = Post {
		replaces: standing.mlock().get(&notice.id).copied(),
		title: notice.title.clone(),
		body: notice.body.clone(),
		path: notice.path.clone(),
	};
	if let Some(id) = speaker.show(post) {
		standing.mlock().insert(notice.id.clone(), id);
	}
}

/// The real [`Speaker`]: `notify-rust`, and the handle a click waits on.
#[cfg(desktop)]
struct NotifyRust;

#[cfg(desktop)]
impl Speaker for NotifyRust {
	fn show(&self, post: Post) -> Option<u32> {
		let mut bubble = notify_rust::Notification::new();
		bubble.appname("Talebox").summary(&post.title);
		if let Some(body) = &post.body {
			bubble.body(body);
		}
		if let Some(id) = post.replaces {
			bubble.id(id);
		}
		#[cfg(all(unix, not(target_os = "macos")))]
		{
			// The desktop entry, so the bubble wears the app's icon.
			bubble.icon("dev.talebox.app");
			// The whole bubble is the button: clicking it opens the thing
			// it is about. The handle blocks until that happens or the
			// bubble goes away, so it waits on a thread of its own — one
			// per bubble, and at most three ever stand at once.
			return match bubble.action("default", "Open").show() {
				Ok(handle) => {
					let id = handle.id();
					let path = post.path;
					std::thread::spawn(move || {
						handle.wait_for_action(|action| {
							if action == "default" {
								// Through [`open`], not straight at the opener: a click
								// here is a tap like any other, and it is stamped and
								// stored so the shell can tell a warm emit from a
								// queued read.
								open(&path);
							}
						});
					});
					Some(id)
				},
				// Failures say nothing, ever: no notification service is a
				// fact about the machine, not news for the person at it.
				Err(err) => {
					debug!("Nobody took the notice: {err}");
					None
				},
			};
		}
		#[cfg(not(all(unix, not(target_os = "macos"))))]
		{
			// These platforms show the bubble and have nowhere to route a click.
			let _ = post.path;
			return match bubble.show() {
				Ok(handle) => Some(handle.id()),
				Err(err) => {
					debug!("Nobody took the notice: {err}");
					None
				},
			};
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
	/// Reads what's on disk. **A file that is not there is a fresh device** —
	/// nothing has been said yet, and a first look is silent. A file that is
	/// there and won't parse is a failure named for what it is — a torn write
	/// or a shape this build doesn't know — never silently an empty set, whose
	/// cost is every unread room buzzing again and every standing bubble
	/// orphaned with no key left to withdraw it. [`Self::save`] cannot leave
	/// one: the write is the house's `tmp` + rename, so a kill mid-write leaves
	/// the old set whole.
	pub fn open(path: Option<PathBuf>) -> Self {
		let said: Vec<String> = match path.as_ref() {
			Some(p) => match std::fs::read_to_string(p) {
				Ok(raw) => match serde_json::from_str(&raw) {
					Ok(said) => said,
					Err(err) => {
						warn!(
							"The told-set at {} won't parse ({err}); starting empty.",
							p.display()
						);
						Vec::new()
					},
				},
				Err(err) if err.kind() != std::io::ErrorKind::NotFound => {
					warn!(
						"The told-set at {} is unreadable ({err}); starting empty.",
						p.display()
					);
					Vec::new()
				},
				Err(_) => Vec::new(),
			},
			None => Vec::new(),
		};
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

	/// Best-effort, like everything else here — and **atomic**: the house's
	/// `tmp` + rename ([`write_atomic`]), so a kill mid-write leaves the old
	/// set whole rather than a half file that reads as empty (every unread
	/// room buzzing again, every standing bubble orphaned).
	fn save(&self) {
		let Some(path) = &self.path else { return };
		let rows: Vec<&str> = self.said.iter().map(String::as_str).collect();
		let Ok(text) = serde_json::to_string(&rows) else {
			debug!("Couldn't keep the told-set: it won't serialize");
			return;
		};
		if let Err(err) = write_atomic(path, text.as_bytes()) {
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
	///
	/// **The caller owns whether these notices can land**: [`Notify::spend`]
	/// consumes a read only where the look has a voice, and `crate::wake::once`
	/// hands them back to Kotlin through `crate::wake::records` — the phone's
	/// road to the shade.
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
		// The last room read takes the group's header down with it: a summary
		// with nothing behind it is a bubble about nothing.
		if told.chat_watermarks().is_empty() {
			out.push(Notice::clearing_summary());
		}
		told.save();
		for notice in &out {
			self.deliver.deliver(notice);
		}
		out
	}

	/// **Ends a room's unread spell now**, without waiting for the next look: a
	/// bubble action is the member's own act, and the wake that would notice it
	/// on the next look may be minutes away (`crate::wake::mark_seen`,
	/// `crate::wake::reply`). Every announcement for the room leaves the
	/// told-set ([`Told::forget_room`]) and the memory is saved, so a process
	/// started cold by the action sees the same.
	///
	/// Answers the record ids this device must take down **as a consequence**:
	/// the group's header ([`SUMMARY_ID`]) when that room was the last one
	/// announced, and nothing at all otherwise — **the header stands iff a room
	/// does** (the same rule [`Notify::withdraw`] reads in the other direction).
	/// A room nobody announced takes nothing down: there is no header of its own
	/// to clear, and never another room's.
	pub fn forget(&self, room: &str) -> Vec<String> {
		let mut told = self.told.mlock();
		if !told.forget_room(room) {
			return Vec::new();
		}
		let clear = if told.chat_watermarks().is_empty() {
			vec![SUMMARY_ID.to_owned()]
		} else {
			Vec::new()
		};
		told.save();
		clear
	}

	/// **Both halves of one look, spent.** `speak` is whether this platform's own
	/// look says a rise out loud — [`SPEAKS_FOR_ITSELF`], which only the ping path
	/// can be.
	///
	/// **A withdrawal is consumed only where the look can speak.** A disk's ping
	/// has a voice ([`Native`] delivers), so it withdraws the room and takes its
	/// bubble down at once. A phone's ping has none — its clearing notices reach
	/// [`Quiet`] and nowhere else — so it must *leave the watermark standing*:
	/// the doorbell is the phone's one road to the shade (`crate::wake::once`'s
	/// `withdraw`, whose notices ride [`crate::wake::records`] back to Kotlin).
	/// Consuming it here would take the bubble down in memory and leave it
	/// standing on the shade, with no later look able to withdraw it (the phone
	/// log, 2026-10-09).
	pub fn spend(&self, rooms: Rooms, speak: bool) -> (Vec<Item>, Vec<Notice>) {
		let risen = if speak { rooms.risen } else { Vec::new() };
		let gone = if speak {
			self.withdraw(&rooms.read)
		} else {
			Vec::new()
		};
		(risen, gone)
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

/// **The budget this pass is keeping**: the process's own ([`speaker`]) when the
/// app is already up, or a fresh quiet one pointed at this family's told-set for
/// a process Android started cold (`crate::wake`'s doorbell, and the bubble
/// actions it rings). One told-set per process or none — a second one over the
/// same `notices.json` would overwrite the first's memory (`crate::core::live`,
/// `crate::wake::once`).
pub(crate) fn budget(shell: &Arc<Shell>) -> Arc<Notify> {
	match speaker() {
		Some(live) => live,
		None => {
			let notify = Arc::new(Notify::new(Box::new(Quiet)));
			notify.point_at(shell.notices());
			notify
		},
	}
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
		pair: false,
		alert: true,
		since: None,
		tail: Vec::new(),
		me: None,
		me_face: None,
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
				pair: false,
				alert: true,
				since: None,
				tail: Vec::new(),
				me: None,
				me_face: None,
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
	let shell = shell.inner().clone();
	let rooms = chat_items(&shell, &notify).await;
	// The tail is fetched only for a room that will actually bubble, and only
	// where a voice is going to say it: off the desktop the ping's look says
	// nothing ([`SPEAKS_FOR_ITSELF`]), so it buys no tail.
	let rooms = Rooms {
		risen: if SPEAKS_FOR_ITSELF {
			tails(&shell, rooms.risen).await
		} else {
			Vec::new()
		},
		read: rooms.read,
	};
	// **A withdrawal is spoken only where this look has a voice**
	// ([`Notify::spend`]): the rise is spoken only where a voice is, and every
	// read is taken down here on the desk's own look. A phone's ping has no
	// voice — its clearing notices reach [`Quiet`] and nowhere else — so it
	// leaves the read in the told-set for the doorbell, the phone's one road to
	// the shade, to withdraw.
	let (risen, gone) = notify.spend(rooms, SPEAKS_FOR_ITSELF);
	say(app, Kind::Chats, risen);
	for notice in gone {
		debug!("Withdrew: {}", notice.id);
	}
}

/// **The tail a chat bubble shows**, fetched for the rooms that are rising and
/// nobody else — one request per room, and **only what is new**: a room this
/// device has a read mark for asks `conversations/<id>` with
/// `{"since": "<node key>", "limit": n}` and gets the newest `n` displayed
/// messages **after** that mark, never the ones already read; a room with no
/// mark asks for the newest `n`, `{"limit": n}` (`slepau/tavla/src/socket.rs`,
/// [`tail_ask`]).
///
/// This is the cost richness adds to a wake — bytes and battery — so it is kept
/// in one place and bounded twice: at most [`TAIL_ROOMS`] rising rooms (a shade
/// shows about that many at once, and a storm of rooms turning unread must not
/// become a storm of requests on a phone that was just woken), and at most
/// [`TAIL_MESSAGES`] messages each (a collapsed bubble shows one line and an
/// expanded one a glance, not a scrollback). A failed read leaves the bubble its
/// sentence and nothing more; failures say nothing, ever.
///
/// **A line's files are described the way a person would** ("sent you a photo")
/// once the box that holds them says what they are ([`kind`]) — the tree keeps
/// no kind on purpose — and a photo or a video also becomes the line's picture,
/// at the pre-warmed poster key ([`Media::poster_key`], [`blob`]). Both are
/// silent when nothing answers: the line keeps the file's own name and shows no
/// picture, which is what it said before.
///
/// **Each line then wears what this phone can draw for its sender**: their own
/// picture where the roster names one, and otherwise the **mark** the rule gives
/// them ([`crate::marks::worn`]) — the box's lyre, or the four glyphs and the
/// hue derived here ([`crate::marks::of`]), the shell's own mirror of the web's
/// rule, so a wake needs no cache and no page to draw a face. A line that names
/// nobody keeps no mark, and wears the bundled disc. **The bubble also carries
/// the member's own identity** ([`member`]): the conversation's user person is
/// the phone's owner, never its newest speaker (`Notices.kt::conversation`).
pub(crate) async fn tails(shell: &Arc<Shell>, mut items: Vec<Item>) -> Vec<Item> {
	if items.is_empty() {
		return items;
	}
	// **The member's own identity, once per wake** ([`member`]): a room's
	// conversation belongs to the phone's owner, so each rising room's bubble
	// carries their name and, where their own claims name a picture, the picture
	// itself — fetched exactly like a line's face, and left absent when they have
	// none (the phone then draws their mark). Set before the wire is even looked
	// for, so a room whose tail is not fetched still names its owner rather than
	// its speaker.
	let (me, photo) = member(shell);
	let me_face = match photo {
		Some(id) => picture(shell, &id, FACE_MAX).await,
		None => None,
	};
	for item in items.iter_mut() {
		item.me = me.clone();
		item.me_face = me_face.clone();
	}
	let Some(handle) = shell.handle_for(crate::core::TAVLA_STREAM) else {
		return items;
	};
	// **The family's faces, once per wake** ([`roster`]): the lines a rising
	// room's bubble shows can then each wear their own sender's picture. It is
	// fetched only where there is a rising room to spend it on, and a roster that
	// doesn't answer is no roster — every face falls back to the bundled default,
	// and nothing is said (failures say nothing, ever).
	let photos = roster(shell).await;
	// **One picture fetch per person per wake** ([`speakers`]): the wake's rooms
	// share this map ([`TAIL_ROOMS`] of them, [`TAIL_MESSAGES`] lines each), so a
	// speaker who said in two of them — or three lines in one — is fetched once.
	// An entry is the local path, or `None` for a person whose picture answered
	// nothing: looked up is looked up, and a failed fetch is not repeated.
	let mut worn: HashMap<String, Option<String>> = HashMap::new();
	let mut out = Vec::with_capacity(items.len());
	for (n, mut item) in items.into_iter().enumerate() {
		if n >= TAIL_ROOMS {
			out.push(item);
			continue;
		}
		let room = chat_room(&item.key).to_owned();
		match handle
			.request(&format!("conversations/{room}"), Some(&tail_ask(&item)))
			.await
		{
			Ok(Some(transcript)) => {
				// What is new becomes the tail — and a read that found nothing
				// new **empties** it, so the bubble falls back to its one
				// sentence ([`tail_of`]).
				tail_of(&mut item, &transcript);
				// **What the lines' files are** ([`learn`], [`kind`]): the box says
				// what it holds each record to be — one `HEAD` per id, kept for the
				// process — so a media-only line can say a person's words instead of
				// a filename ([`speak`]), and the picture knows which pre-warmed
				// poster to ask for.
				learn(shell, &mut item.tail).await;
				speak(&mut item.tail);
				// **One picture, the newest the tail draws**
				// ([`Media::poster_key`]): the fetches a wake spends are bounded
				// the same way the words are — what a collapsed bubble and a lock
				// screen show, and nothing it doesn't. Audio and files have no
				// picture by design: their words are what the member gets, and the
				// lines above already composed them.
				let drawn = item
					.tail
					.iter()
					.rposition(|line| line.media.as_ref().and_then(Media::poster_key).is_some());
				if let Some(at) = drawn
					&& let Some(key) = item.tail[at].media.as_ref().and_then(Media::poster_key)
				{
					item.tail[at].image = blob(shell, &key).await;
				}
				// **Every line its own sender's face** ([`speakers`]): the people
				// the tail shows and the roster names, one picture fetch each
				// however many lines they said ([`worn`], shared across the wake's
				// rooms). A line with no speaker, and a sender the roster doesn't
				// name (milo), keeps no face: the bundled default, never a broken
				// one — and the bubble's own face is still its newest speaker's
				// ([`Notice::face`]).
				for (who, id) in speakers(&item.tail, &photos) {
					if let std::collections::hash_map::Entry::Vacant(slot) = worn.entry(who) {
						slot.insert(picture(shell, &id, FACE_MAX).await);
					}
				}
				// **What each line wears** ([`wear`]): its own picture where the
				// roster named one, else the mark the rule gives its speaker — the
				// box's lyre where the transcript says the line is hers, a person's
				// disc otherwise. A line that names nobody keeps the bundled disc.
				wear(&mut item.tail, &worn);
			},
			_ => info!("Doorbell: no tail for a room that rose."),
		}
		out.push(item);
	}
	// **What the wake's own decoration did**, once, in counts: a roster that
	// names nobody and a bubble that wore no face *are* the phone's all-grey look,
	// and every fallback on the way here is silent — so the one thing this
	// feature can fail at is the one thing said out loud. Counts only, never a
	// name, which is the member's own.
	let lines: usize = out.iter().map(|item| item.tail.len()).sum();
	let wore = out
		.iter()
		.flat_map(|item| item.tail.iter())
		.filter(|line| line.face.is_some())
		.count();
	// **…and how many of them wore a mark instead of a photo** ([`worn_by`]):
	// with a mark derived here for every name, this is the count of the lines
	// whose sender the roster had no picture for.
	let marked = out
		.iter()
		.flat_map(|item| item.tail.iter())
		.filter(|line| line.mark.is_some())
		.count();
	info!(
		"Doorbell: the roster names {} face(s); {} of {} line(s) drew one, {} of them a mark.",
		photos.len(),
		wore,
		lines,
		marked
	);
	out
}

/// **What each line of a bubble wears** ([`tails`]): the sender's own picture
/// where the wake found one ([`Bubble::face`]), and **otherwise** the mark the
/// rule gives them ([`Bubble::mark`], [`crate::marks::worn`]) — her lyre for a
/// line the transcript calls the box's, a person's disc otherwise. A picture
/// outranks a mark, the order `web/common/comps/UserImg.svelte` draws in; and
/// neither leaves both fields empty for a line that names nobody, whose bundled
/// grey disc is the phone's (`res/drawable/ic_face.xml`). Pure, so the rule is a
/// cell rather than a wire.
fn wear(lines: &mut [Bubble], worn: &HashMap<String, Option<String>>) {
	for line in lines {
		let (face, mark) = worn_by(
			worn.get(&line.who).cloned().flatten(),
			crate::marks::worn(&line.who, line.by_box),
		);
		line.face = face;
		line.mark = mark;
	}
}

/// **The member's own identity**, off the claims this device cached for
/// `/auth/user` (`crate::http::WHOAMI`, `remember_whoami`): the name the phone's
/// owner answers to — the same spelling a room's own transcript gives them
/// (`ViewMessage::name`) — and the media id of their own picture, when the
/// claims carry one. `(None, None)` when nobody is signed in on this device, or
/// the box never said who: the conversation then keeps the app's own name and no
/// face, which is the honest floor. **Never a name this record invents**:
/// `/auth/user` is the one door that says who holds this phone, and this is the
/// same answer the app's islands read (`http::cached_whoami`).
fn member(shell: &Arc<Shell>) -> (Option<String>, Option<String>) {
	let Some(body) = shell.cached(crate::http::WHOAMI) else {
		return (None, None);
	};
	let Ok(claims) = serde_json::from_str::<Value>(&body) else {
		return (None, None);
	};
	let word = |name: &str| {
		claims
			.get(name)
			.and_then(Value::as_str)
			.map(str::trim)
			.filter(|said| !said.is_empty())
			.map(str::to_owned)
	};
	(word("user"), word("photo"))
}

/// **What one line wears**: its own sender's picture where the wake found one
/// ([`Bubble::face`]), and **otherwise** their own mark ([`Bubble::mark`]).
/// A picture outranks a mark — the phone shows the photograph when there is one,
/// which is the same order `web/common/comps/UserImg.svelte` draws in — and
/// neither there is neither field: the bundled grey disc
/// (`res/drawable/ic_face.xml`).
fn worn_by(face: Option<String>, mark: Option<Mark>) -> (Option<String>, Option<Mark>) {
	match face {
		Some(path) => (Some(path), None),
		None => (None, mark),
	}
}

/// **Whose faces the lines a bubble shows wear** ([`tails`]): each distinct
/// sender among them that the wake's roster ([`faces`]) names a picture for, in
/// the order they first speak, as `user -> the photo id to fetch`. One entry per
/// person however many lines they said, so a wake spends one picture fetch on
/// them and never one per line — and a line with no `who`, or a sender the
/// roster does not name (milo), is nobody to fetch: those lines keep no face and
/// the phone draws its bundled default (`Notices.kt::conversation`).
fn speakers(tail: &[Bubble], photos: &HashMap<String, String>) -> Vec<(String, String)> {
	let mut out: Vec<(String, String)> = Vec::new();
	for line in tail {
		if out.iter().any(|(who, _)| who == &line.who) {
			continue;
		}
		if let Some(id) = photos.get(&line.who) {
			out.push((line.who.clone(), id.clone()));
		}
	}
	out
}

/// **The family's faces**, off the member-tier doc
/// (`slepau/auth/src/ends/fed.rs::get_doc`): every member's `user` and their
/// `photo`'s media id (`stats::Person`), which [`tails`] looks a room's speaker
/// up in. A failure or another shape is no roster — an empty map — and every
/// face falls back to the bundled default; nothing is said (failures say
/// nothing, ever).
async fn roster(shell: &Arc<Shell>) -> HashMap<String, String> {
	let Ok(reply) = crate::http::fetch_bytes(
		shell,
		reqwest::Method::GET,
		"/auth/fed",
		Vec::new(),
		Vec::new(),
	)
	.await
	else {
		return HashMap::new();
	};
	faces(&reply.body)
}

/// A `/auth/fed` answer's `members` as `user -> photo id` ([`roster`]): a
/// member with no `photo` — or a body that isn't this shape — names no face.
fn faces(body: &[u8]) -> HashMap<String, String> {
	let Ok(view) = serde_json::from_slice::<Value>(body) else {
		return HashMap::new();
	};
	view
		.get("members")
		.and_then(Value::as_array)
		.map(|members| {
			members
				.iter()
				.filter_map(|person| {
					let user = person.get("user").and_then(Value::as_str)?;
					let photo = person.get("photo").and_then(Value::as_str)?;
					Some((user.to_owned(), photo.to_owned()))
				})
				.collect()
		})
		.unwrap_or_default()
}

/// **What a room's tail fetch asks the box** (`conversations/<id>`): a room
/// with a read mark asks only for what is **new** past it —
/// `{"since": "<node key>", "limit": n}` — and one with no mark asks for the
/// newest `n`, exactly as before. Built as JSON, never spliced: the mark is the
/// member's own node key and never a shape this code may assume.
fn tail_ask(item: &Item) -> String {
	match &item.since {
		Some(since) => {
			serde_json::json!({ "since": since, "limit": TAIL_MESSAGES }).to_string()
		},
		None => serde_json::json!({ "limit": TAIL_MESSAGES }).to_string(),
	}
}

/// **The bubble's tail, taken from the room's answer** ([`tails`]): the
/// transcript's own lines, and nothing else — a `since` ask answers with the
/// messages after the member's mark, so no line already read can appear. An
/// answer that holds no line **empties** the tail: the bubble falls back to its
/// one sentence and carries no node, so it offers no read and no reply
/// (`Notice::node` is then `None`). Only an answer does this; a read that
/// failed never reaches here and keeps the row's own preview ([`chat_item`]).
fn tail_of(item: &mut Item, transcript: &str) { item.tail = tail_lines(transcript); }

/// The lines a bubble shows, off `conversations/<id>`'s tail transcript: the
/// newest [`TAIL_MESSAGES`] displayed messages, oldest first.
///
/// **A message's words are its `preview`** (`ViewMessage`), the box's own one
/// line — markers gone and words kept (`view::readable_markdown`), bounded like
/// a row's last line — because a phone's shade renders no markdown and the raw
/// `content` would show `**` and `#` as written (the owner's report). An older
/// box that carries no `preview` **falls back to `content`**, so the line is
/// never lost, only unstripped; a message that carried a file but said nothing
/// shows the file's own name, which the box's `preview` already is, **until the
/// box says what the file is** and [`speak`] gives the line the words a person
/// would use — and one that said neither is not a line.
pub fn tail_lines(transcript: &str) -> Vec<Bubble> {
	let Ok(view) = serde_json::from_str::<Value>(transcript) else {
		return Vec::new();
	};
	let Some(messages) = view.get("messages").and_then(Value::as_array) else {
		return Vec::new();
	};
	messages
		.iter()
		.rev()
		.take(TAIL_MESSAGES)
		.rev()
		.filter_map(|message| {
			let who = message
				.get("name")
				.and_then(Value::as_str)
				.unwrap_or("")
				.trim()
				.to_owned();
			// **Whose line it is**, said by the box itself (`ViewMessage::role`):
			// every person in a room is a `user` and the box alone the
			// `assistant`, so this is the one judgement a line needs and never a
			// second rule of ours ([`Bubble::by_box`], `crate::marks::worn`). A
			// box too old to carry a role reads as a person, which is what it drew.
			let by_box = message.get("role").and_then(Value::as_str) == Some("assistant");
			let words = message
				.get("preview")
				.and_then(Value::as_str)
				.filter(|words| !words.trim().is_empty())
				.or_else(|| message.get("content").and_then(Value::as_str))
				.unwrap_or("")
				.trim();
			// **The files the message carried** ([`Media`]): the newest
			// attachment — the one a glance can show — with its own name and how
			// many there were. The box is asked what it *is* later ([`kind`]), off
			// the tail's own decoration, because the tree keeps no kind on purpose
			// and a name's extension would be a second, worse answer.
			let files = message.get("attachments").and_then(Value::as_array);
			let newest = files.and_then(|files| files.last());
			let name = newest
				.and_then(|f| f.get("name"))
				.and_then(Value::as_str)
				.map(str::trim)
				.filter(|name| !name.is_empty())
				.map(str::to_owned);
			let media = newest
				.and_then(|f| f.get("id"))
				.and_then(Value::as_str)
				.map(|id| Media {
					id: id.to_owned(),
					name: name.clone(),
					count: files.map_or(1, Vec::len),
					words: !words.is_empty(),
					kind: None,
				});
			let text = if words.is_empty() {
				match name {
					Some(name) => name,
					// Neither words nor a file is nothing said — a blank step
					// the transcript still keeps.
					None => return None,
				}
			} else {
				words.to_owned()
			};
			Some(Bubble {
				who,
				by_box,
				text,
				at: message.get("at").and_then(Value::as_u64).unwrap_or(0),
				node: message
					.get("node")
					.and_then(Value::as_str)
					.map(str::to_owned),
				media,
				image: None,
				face: None,
				mark: None,
			})
		})
		.collect()
}

/// **How wide a notification's pictures are asked for** — the ladder rung the
/// web asks the same route with (`web/common/comps/UserImg.svelte`'s
/// `?max=125_2`, the home screen's `?max=500_2`). A 40-pixel avatar has no
/// business pulling a 105 kB, 1735×2305 original, and a bubble can wear several.
const FACE_MAX: u16 = 125;
/// The line's own picture is drawn across the message, so it takes the ladder's
/// largest rung — the same artifact a home-screen hero asks for, and the rung
/// kurji pre-warms a poster at ([`Media::poster_key`]).
const IMAGE_MAX: u16 = 500;

/// The bytes under one media key on this device: the blob the app already kept,
/// or one fetched now for the bubble that shows it — and then the local path the
/// phone renders from (`Notices.kt`). A picture that answers nothing is no
/// picture, never a broken one.
async fn blob(shell: &Arc<Shell>, key: &str) -> Option<String> {
	// Media bytes are immutable under the URL, and a rung is its own bytes under
	// its own key ([`crate::blob_cache`]), so asking for exactly the shape the
	// surface draws is a cache win and never a lie.
	if let Some(path) = shell.blob_path(key) {
		return Some(path);
	}
	crate::http::fetch_bytes(shell, reqwest::Method::GET, key, Vec::new(), Vec::new())
		.await
		.ok()?;
	shell.blob_path(key)
}

/// A person's own picture at the rung the surface draws it: the media proxy's
/// route (`web/common/utils/media.js`) — the service segment, then kurji's,
/// then the record's id — and `?max=<side>_2`.
async fn picture(shell: &Arc<Shell>, id: &str, max: u16) -> Option<String> {
	blob(shell, &format!("/kurji/kurji/{id}?max={max}_2")).await
}

/// **What the box has already said a record is, by media id** ([`kind`]): a
/// record's bytes never change type under their own id, and one message can
/// rise in room after room and wake after wake — so an answer is kept for the
/// process, a refusal too, and the same record is never asked about twice (the
/// web's own `web/apps/tavla/lib/kinds.js` cache, by id, for the same reason).
/// It is not a store: nothing survives the process, so a restart asks its own one
/// `HEAD` per record rather than keeping a derivation we would have to trust
/// (docs/notifications.md, "What this refuses").
static KINDS: LazyLock<Mutex<HashMap<String, Option<MediaKind>>>> =
	LazyLock::new(|| Mutex::new(HashMap::new()));

/// **What a record is, as the box that holds the bytes says**: one `HEAD` on the
/// record's own bytes — `?raw=true`, the uploader's own type and the door the
/// web knocks on (`web/apps/tavla/lib/kinds.js`) and the box itself uses for an
/// attachment's type (`slepau/tavla/src/attachments.rs`) — over the app's own
/// authenticated road ([`crate::http::fetch_bytes`], the same one the roster's
/// pictures take). `None` when nobody answered, or answered without a
/// `Content-Type`: the line keeps its file's own name and shows no picture, and
/// nothing is said about it (failures say nothing, ever).
///
/// **Why not stamp a kind into the tree** (`AttachmentView`) instead? Because
/// that is a derivation frozen into every view for the sake of one surface's
/// wording: the box already answers, the web already asks this same door by id
/// (`web/apps/tavla/lib/kinds.js`), and a mime in the tree would be a second
/// answer that could drift from it — the tree carries no kind on purpose.
async fn kind(shell: &Arc<Shell>, id: &str) -> Option<MediaKind> {
	if let Some(known) = KINDS.mlock().get(id) {
		return *known;
	}
	let reply = crate::http::fetch_bytes(
		shell,
		reqwest::Method::HEAD,
		&format!("/kurji/kurji/{id}?raw=true"),
		Vec::new(),
		Vec::new(),
	)
	.await
	.ok()
	.filter(|reply| (200..300).contains(&reply.status));
	let answer = reply.as_ref().and_then(|reply| {
		reply
			.headers
			.iter()
			.find(|(name, _)| name.eq_ignore_ascii_case("content-type"))
			.map(|(_, value)| value.as_str())
			.and_then(kind_of)
	});
	KINDS.mlock().insert(id.to_owned(), answer);
	answer
}

/// **What a `Content-Type` names** ([`kind`]) — never the file's extension: a
/// name is the uploader's word, which is the whole reason the tree carries no
/// kind (`conversation::view::AttachmentView`). An answer that says no type is
/// no kind at all, which leaves the line exactly as it was.
fn kind_of(content_type: &str) -> Option<MediaKind> {
	let type_ = content_type
		.split(';')
		.next()
		.unwrap_or_default()
		.trim()
		.to_ascii_lowercase();
	match type_.as_str() {
		"" => None,
		t if t.starts_with("image/") => Some(MediaKind::Photo),
		t if t.starts_with("video/") => Some(MediaKind::Video),
		t if t.starts_with("audio/") => Some(MediaKind::Audio),
		_ => Some(MediaKind::File),
	}
}

/// **What the box says each line's files are** ([`kind`]): one ask per distinct
/// record however many lines carry it ([`KINDS`]), and none for a line that
/// carries nothing. Only two things need the answer — the **words** of a line
/// that said nothing itself ([`speak`]), and the **picture** of the newest line
/// that carries files, since that is the one a collapsed bubble and a lock
/// screen draw — so an older line that wrote its own words is never asked about.
/// A record nobody answered for keeps `kind` `None`, and [`speak`] then changes
/// nothing.
async fn learn(shell: &Arc<Shell>, tail: &mut [Bubble]) {
	let newest = tail.iter().rposition(|line| line.media.is_some());
	for (at, line) in tail.iter_mut().enumerate() {
		let Some(media) = &mut line.media else {
			continue;
		};
		if media.words && Some(at) != newest {
			continue;
		}
		media.kind = kind(shell, &media.id).await;
	}
}

/// **A media-only line says what a person would say** ([`Media::said`]), once
/// the box has said what its files are: "sent you a photo", not a filename. A
/// line that had words of its own keeps them — the picture rides with them and
/// nothing is captioned — and a line whose kind nobody resolved keeps the name
/// the tree gave it, which is the silent degradation this whole road falls back
/// on.
fn speak(tail: &mut [Bubble]) {
	for line in tail {
		let Some(media) = &mut line.media else {
			continue;
		};
		if let Some(kind) = media.kind
			&& !media.words
		{
			line.text = media.said(kind);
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
	// The room's own newest line (`Summary::last.preview`, `view::preview_of`'s
	// one line) and its stamp — the seed of the bubble's tail below.
	let preview = last
		.and_then(|l| l.get("preview"))
		.and_then(Value::as_str)
		.unwrap_or("")
		.trim()
		.to_owned();
	let at = last
		.and_then(|l| l.get("at"))
		.and_then(Value::as_u64)
		.unwrap_or(0);
	// **The node the newest line was said at** (`Summary::last.node`): a read
	// marks a node and not a time, so a bubble's action says this key back
	// (`crate::wake::mark_seen`). Absent on an older row, which is a bubble with
	// nothing to mark.
	let node = last
		.and_then(|l| l.get("node"))
		.and_then(Value::as_str)
		.map(str::to_owned);
	// **The member's own read mark** (`Summary::seen`, `Owned::seen_of`): the
	// node their watermark has reached on this box, which [`tails`] asks the
	// room past. Absent on a row from a box that holds no mark for them.
	let since = row.get("seen").and_then(Value::as_str).map(str::to_owned);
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
	// **Did the box hold the row's newest line?** The sidebar's own judgement,
	// read once: [`Item::by_box`] for the sentence, and the seeded line's own
	// `by_box` for the face it wears ([`crate::marks::worn`]) — a line of the
	// box's wears her lyre, exactly as a fetched one does ([`tail_lines`]).
	let by_box = !who.is_empty() && !people.contains(&who.as_str());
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
		by_box,
		// The row's own word on whether `title` is a name (`Summary::named`).
		// Absent reads as a name, so a row from before this field still names
		// its room rather than falling back to "said something".
		named: row.get("named").and_then(Value::as_bool).unwrap_or(true),
		// **Whether the room is a pair** (`Summary::pair`): the box's own read
		// of its pair rule (`conversation::view::others`), which is what keeps a
		// pair's sentence from naming the room (`chat_notice`). Absent reads as a
		// group — a row from a box before this field names its room, as it did.
		pair: row.get("pair").and_then(Value::as_bool).unwrap_or(false),
		path: chat_path(id),
		// Overwritten by [`turned_unread`] for a room mid-spell; a row made by
		// hand is the first of its own.
		alert: true,
		since,
		// **The row's own newest line seeds the tail** (the same words the
		// sidebar shows): so a room whose tail was not worth a request still
		// shows what was said, and a later message in a spell **changes the
		// bubble** though it never buzzes (the owner: a silent update must be
		// visible). [`tails`] widens it to the last few for a rising room.
		tail: (!preview.is_empty())
			.then(|| Bubble {
				who: who.clone(),
				by_box,
				text: preview,
				at,
				node,
				media: None,
				image: None,
				face: None,
				mark: None,
			})
			.into_iter()
			.collect(),
		me: None,
		me_face: None,
	}
}

/// Is there a newer build than this one? `GET /release/latest` is public
/// tier, and the told-set is keyed by the version **and the week**, so a
/// release is mentioned once a week per device for as long as the build is
/// behind ([`REMIND_EVERY`]) and then left alone.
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
		return newer(&body, env!("CARGO_PKG_VERSION"), now());
	}
	None
}

/// Now, in unix seconds. A reminder's week rides the told-set key rather
/// than a clock of its own, so this is the only place time enters the row.
fn now() -> u64 {
	std::time::SystemTime::now()
		.duration_since(std::time::UNIX_EPOCH)
		.map(|d| d.as_secs())
		.unwrap_or(0)
}

/// The release document against what this build is. String inequality and
/// not an ordering: a deliberate rollback is a version to move to as much
/// as a new one is, and the channel is what decides, not us.
///
/// `now` is unix seconds and only sets **the week the key names**: an
/// update said in one week is a different told-set key the next, so it
/// reminds once a week while the build is behind ([`REMIND_EVERY`]) and is
/// silent in between — no clock, no second state.
pub fn newer(document: &str, running: &str, now: u64) -> Option<Item> {
	let version = serde_json::from_str::<Value>(document)
		.ok()?
		.get("version")?
		.as_str()?
		.to_owned();
	if version.is_empty() || version == running {
		return None;
	}
	Some(Item {
		key: format!("{version}:{}", week_at(now)),
		what: version,
		who: None,
		path: home_path(),
		by_box: false,
		named: true,
		pair: false,
		alert: true,
		since: None,
		tail: Vec::new(),
		me: None,
		me_face: None,
	})
}

/// Which week `now` falls in — the told-set key's own calendar, and the whole
/// of the once-a-week reminder.
fn week_at(now: u64) -> u64 { now / REMIND_EVERY }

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
			pair: false,
			alert: true,
			since: None,
			tail: Vec::new(),
			me: None,
			me_face: None,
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

	/// **A cold start's tap is not a lost emit.** A tap that launched the app
	/// lands before the webview has a listener, and Tauri does not replay an
	/// event to a listener that was not registered yet — so the path is stored
	/// as well as emitted and the page takes it once at load (`open_current`).
	/// This is `deeplink`'s cold-start cell, one door over: a link queued before
	/// `shell.js` runs is `deep_link_current`'s to take, and this is
	/// `open_current`'s.
	#[test]
	fn a_path_opened_before_there_is_a_listener_is_kept_and_taken_once() {
		// The store is the process's, so start from an empty one — no other
		// cell in this binary opens a path, and this one owns it either way.
		let _ = open_current();
		// The tap lands before anything has said what opening means (the cold
		// start's own order: `MainActivity.onCreate` → `Wake.open` → setup).
		open("/app/chunk/edit/babab_dabab");
		let (tx, rx) = std::sync::mpsc::channel();
		opens_with(Arc::new(move |opened| {
			tx.send(opened.path.clone()).ok();
		}));
		assert_eq!(
			rx.recv().unwrap(),
			"/app/chunk/edit/babab_dabab",
			"the waiting path goes out the moment there is an opener"
		);
		// …and the store still holds it: that emit went to a listener that is
		// not up yet, and this read is the one that reaches the page.
		let taken = open_current().expect("the cold start's path waits for the shell");
		assert_eq!(taken.path, "/app/chunk/edit/babab_dabab");
		assert!(taken.seq > 0, "a tap is stamped");
		assert!(
			open_current().is_none(),
			"taken means taken — a reload re-opens nothing"
		);
		// A second tap carries a newer stamp, never the first one twice: that
		// is the number `bridge.js` compares, so a warm emit and the queued
		// read of the same tap apply once between them.
		open("/app/tavla?c=babab_dabab");
		assert_eq!(open_current().unwrap().seq, taken.seq + 1);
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
			pair: false,
			alert: true,
			since: None,
			tail: Vec::new(),
			me: None,
			me_face: None,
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
			pair: false,
			alert: true,
			since: None,
			tail: Vec::new(),
			me: None,
			me_face: None,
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
			pair: false,
			alert: true,
			since: None,
			tail: Vec::new(),
			me: None,
			me_face: None,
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
		let item = newer(r#"{"version":"9.9.9"}"#, "0.0.1", 0).expect("a newer build");
		let notice = compose(Kind::Update, &[item]);
		assert_eq!(notice.len(), 1);
		let notice = &notice[0];
		assert_eq!(notice.title, "Talebox 9.9.9 is out.");
		assert_eq!(
			notice.body,
			Some(format!("You're on {}.", env!("CARGO_PKG_VERSION")))
		);
		assert_eq!(notice.path, "/app");
		assert_eq!(notice.group, "talebox:update", "an update stands alone");
		// The build we're on is not news, and neither is a document that
		// isn't one.
		assert!(newer(r#"{"version":"0.0.1"}"#, "0.0.1", 0).is_none());
		assert!(newer("not json", "0.0.1", 0).is_none());
		assert!(newer(r#"{"notes":"hi"}"#, "0.0.1", 0).is_none());
	}

	/// **The update reminds once a week** while the build is behind, and the week
	/// is the told-set key's own ([`REMIND_EVERY`]): the same version in the same
	/// week is one key, the next week is another, and a told-set that has seen the
	/// first says the second.
	#[test]
	fn the_update_reminds_once_a_week() {
		let doc = r#"{"version":"9.9.9"}"#;
		let week = REMIND_EVERY;
		let said = newer(doc, "0.0.1", week * 3 + 5).expect("behind");
		assert_eq!(
			said.key, "9.9.9:3",
			"the key carries the version and the week"
		);
		// Same week, same key: the told-set swallows it.
		let again = newer(doc, "0.0.1", week * 3 + week - 1).expect("behind");
		assert_eq!(again.key, said.key);
		// A week later the key moves, so the reminder is news again.
		let later = newer(doc, "0.0.1", week * 4).expect("behind");
		assert_ne!(later.key, said.key);
		// A version we're on is never news, whichever week it is.
		assert!(newer(doc, "9.9.9", week * 4).is_none());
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
		assert_eq!(printed["group"], "talebox:shared");
		assert_eq!(printed["summary"], false);
		// **A row that is not a room's bubble names no node**: there is nothing
		// about it to mark read, and a field that meant something for one kind
		// and nothing for the rest would be a field a reader has to guess at.
		assert_eq!(printed["node"], Value::Null);
		// **…and no face either**: there is no speaker to be a face of, and the
		// phone falls back to its own bundled default. The field is the record's
		// even when it is null — a missing key reads the same as a null one.
		assert!(
			printed.get("face").is_some(),
			"the record carries the field"
		);
		assert_eq!(printed["face"], Value::Null);
		// **The member's own identity is a room's, and this is not a room**: the
		// fields are still the record's, null, so a reader never has to guess at
		// whether one is missing.
		assert_eq!(printed["me"], Value::Null);
		assert_eq!(printed["me_face"], Value::Null);
		assert_eq!(printed["me_mark"], Value::Null);
		assert_eq!(printed["tail"], serde_json::json!([]));
	}

	// ── Chats (`docs/tavla.md` §6) ─────────────────────────────────────

	/// One `Summary` row as the box answers it, unread at `updated = 1`.
	fn chat_row(id: &str, title: &str, who: &str, people: &[&str]) -> Value {
		chat_row_named(id, title, who, people, true, None)
	}

	/// The one line a row's `last` carries — the bubble's own newest words, and
	/// what makes a silent update visible.
	const LINE: &str = "see you at six";

	/// The node that line was said at (`Summary::last.node`, `ViewMessage::node`)
	/// — a read marks a node and not a time, so this is what a bubble's action
	/// posts back at `/seen`.
	const NODE: &str = "babab_dabab";

	/// [`chat_row`] with the row's own word on whether `title` is a name
	/// (`Summary::named`): `false` is a room whose title is its first line. `seen`
	/// is the member's own read mark on the room (`Summary::seen`), `None` for a
	/// box that holds none. `pair` (`Summary::pair`) is the box's own read of its
	/// pair rule, and the fixture stands in for it the way the box computes it:
	/// exactly two people, the member among them.
	fn chat_row_named(
		id: &str,
		title: &str,
		who: &str,
		people: &[&str],
		named: bool,
		seen: Option<&str>,
	) -> Value {
		serde_json::json!({
			"id": id,
			"title": title,
			"named": named,
			"pair": people.len() == 2,
			"unread": true,
			"updated": 1,
			"members": people,
			"seen": seen,
			"last": { "author": who, "name": who, "preview": LINE, "at": 1, "node": NODE },
		})
	}

	fn chat(id: &str, title: &str, who: &str, people: &[&str]) -> Item {
		chat_item(&chat_row(id, title, who, people), id)
	}

	/// A room that wears no name — `named` false, the box's own derived title.
	fn chat_unnamed(id: &str, title: &str, who: &str, people: &[&str]) -> Item {
		chat_item(&chat_row_named(id, title, who, people, false, None), id)
	}

	/// A room whose box holds the member's own read mark (`Summary::seen`): the
	/// item a tail fetch asks past ([`tail_ask`]).
	fn chat_marked(id: &str, title: &str, who: &str, people: &[&str], seen: &str) -> Item {
		chat_item(
			&chat_row_named(id, title, who, people, true, Some(seen)),
			id,
		)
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
					"last": {"author": "anna", "name": "anna", "preview": LINE, "at": 1,
						"node": NODE},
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

	/// A budget whose notices reach nobody — a phone's own process ([`Quiet`]),
	/// which is what `notify::chats` speaks through there.
	fn quiet_announced(first: &str) -> Notify {
		let notify = Notify::new(Box::new(Quiet));
		let rooms = notify.chat_look(first);
		notify.offer(Kind::Chats, rooms.risen);
		notify.flush(Kind::Chats);
		notify
	}

	#[test]
	fn the_chat_paths_are_the_shells_own() {
		assert_eq!(tavla_path(), "/app/tavla");
		// A room is a query on the island and never a route of its own — the
		// island reads it back out of the address bar
		// (`web/apps/tavla/lib/link.js`, `room_in`).
		assert_eq!(chat_path("babab_dabab"), "/app/tavla?c=babab_dabab");
	}

	/// **The room is derived from the bubble's own id and never parsed by the
	/// phone** (`crate::wake::mark_seen`): the action carries the record's opaque
	/// `id` back across the door, and this is the one inverse of [`chat_id`].
	#[test]
	fn a_bubbles_own_id_names_the_room_or_nothing() {
		assert_eq!(
			chat_room_of_bubble("talebox-chat-babab_dabab"),
			Some("babab_dabab")
		);
		// Every other row's id is under the same name and is not a room.
		assert_eq!(chat_room_of_bubble("talebox-shared"), None);
		assert_eq!(chat_room_of_bubble("talebox-chats-summary"), None);
		// A bare prefix names nobody, and neither does nonsense.
		assert_eq!(chat_room_of_bubble("talebox-chat-"), None);
		assert_eq!(chat_room_of_bubble(""), None);
		// …and the two directions agree, which is what makes the pair safe.
		for room in ["babab_dabab", "dabab_babab", "c"] {
			assert_eq!(chat_room_of_bubble(&chat_id(room)), Some(room));
		}
	}

	#[test]
	fn the_chat_sentence_names_the_room_and_the_voice() {
		let finished = chat_notice(&chat("c", "Groceries", "Lyra", &["me", "anna", "bo"]));
		assert_eq!(finished.title, "Lyra finished in Groceries.");
		assert_eq!(
			finished.body.as_deref(),
			Some(LINE),
			"the bubble carries the newest line it shows",
		);
		assert_eq!(finished.path, "/app/tavla?c=c");
		assert_eq!(finished.id, "talebox-chat-c", "a bubble per room");

		let wrote = chat_notice(&chat("c", "the kitchen", "anna", &["me", "anna", "bo"]));
		assert_eq!(wrote.title, "anna wrote in the kitchen.");

		// Nobody the view could name: the room is still worth naming, and the
		// verb must not claim the box answered.
		let mut nameless = chat("c", "Groceries", "anna", &["me", "anna", "bo"]);
		nameless.who = None;
		nameless.by_box = true;
		assert_eq!(chat_notice(&nameless).title, "Someone wrote in Groceries.");
	}

	/// **An unnamed room is never named in the sentence** (`docs/tavla.md` §6): a
	/// room that wears no name — `named` false, the box's own derivation and not a
	/// name it was given — is not named, so the sentence says that somebody spoke
	/// and not the room's first line (the owner, seeing `milo wrote in Hi there.`).
	#[test]
	fn an_unnamed_room_is_not_named_in_the_sentence() {
		let said = chat_notice(&chat_unnamed("c", "Hi there", "milo", &["me", "milo"]));
		assert_eq!(said.title, "milo said something.");
		assert_eq!(
			said.body.as_deref(),
			Some(LINE),
			"the room is not named, but the newest line still shows",
		);
		assert_eq!(said.path, "/app/tavla?c=c");

		// The box's last word gets the same treatment: unnamed is unnamed.
		let said = chat_notice(&chat_unnamed("c", "Hi there", "Lyra", &["me", "milo"]));
		assert_eq!(said.title, "Lyra said something.");

		// Nobody the view could name, in a room with no name: still honest.
		let mut nobody = chat_unnamed("c", "Hi there", "milo", &["me", "milo"]);
		nobody.who = None;
		assert_eq!(chat_notice(&nobody).title, "Someone said something.");

		// A room that *wears* a name is untouched.
		let named = chat("c", "Groceries", "anna", &["me", "anna", "bo"]);
		assert_eq!(chat_notice(&named).title, "anna wrote in Groceries.");
	}

	/// **A pair's sentence names no room** (`docs/tavla.md` §6): a pair's row
	/// title is the other person (`conversation::view::row_title`), so a sentence
	/// that named the room would say `milo wrote in milo.` — the bug the owner
	/// read (2026-10-09). `pair` (`Summary::pair`) drops the room clause whole,
	/// and **the bubble's own title still reads that person** (`Notice::room`).
	#[test]
	fn a_pairs_sentence_names_no_room() {
		let wrote = chat_notice(&chat("c", "milo", "milo", &["me", "milo"]));
		assert_eq!(wrote.title, "milo said something.");
		assert_eq!(
			wrote.room.as_deref(),
			Some("milo"),
			"the bubble is still headed by the person the row is"
		);
		assert_eq!(
			wrote.body.as_deref(),
			Some(LINE),
			"the newest line still shows"
		);

		// The box's own last word in that pair: no room clause either.
		let finished = chat_notice(&chat("c", "milo", "Lyra", &["me", "milo"]));
		assert_eq!(finished.title, "Lyra said something.");
		assert_eq!(finished.room.as_deref(), Some("milo"));

		// **A pair the box never titled is still the person**: `named` false, so
		// the bubble's `room` would read `None` and lose the phone's own
		// conversation title — `pair` keeps it.
		let bare = chat_notice(&chat_unnamed("c", "milo", "milo", &["me", "milo"]));
		assert_eq!(bare.title, "milo said something.");
		assert_eq!(
			bare.room.as_deref(),
			Some("milo"),
			"a pair's title is a name even when nothing was stored"
		);

		// A group keeps its room clause — the pair rule is a pair's alone.
		let kitchen = chat_notice(&chat("c", "the kitchen", "anna", &["me", "anna", "bo"]));
		assert_eq!(kitchen.title, "anna wrote in the kitchen.");
	}

	#[test]
	fn a_room_row_says_whether_its_title_is_a_name() {
		assert!(chat("c", "Groceries", "anna", &["me"]).named);
		assert!(!chat_unnamed("c", "Hi there", "anna", &["me"]).named);
	}

	/// **The row's own word on a pair** (`Summary::pair`): exactly one other
	/// person, the member out — what a sentence reads to refuse the room clause
	/// (`chat_notice`), and never a redefinition of `named`, which stays true of
	/// a pair whose title was decided.
	#[test]
	fn a_boxs_row_says_a_pair() {
		assert!(chat("c", "milo", "milo", &["me", "milo"]).pair);
		// The row still says its title was a name: the two facts are apart.
		assert!(chat("c", "milo", "milo", &["me", "milo"]).named);
		assert!(!chat("c", "the kitchen", "anna", &["me", "anna", "bo"]).pair);
		assert!(
			!chat("c", "Groceries", "anna", &["me"]).pair,
			"the box's own thread"
		);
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
		assert_eq!(
			chat_unnamed("c", "New chat", "anna", &["me"]).what,
			"a chat"
		);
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
		assert_eq!(notices.len(), 3, "two bubbles and the group's header");
		assert_eq!(notices[0].id, "talebox-chat-babab_dabab");
		assert_eq!(notices[1].id, "talebox-chat-dabab_babab");
		assert_eq!(notices[0].path, "/app/tavla?c=babab_dabab");
		assert_eq!(notices[1].path, "/app/tavla?c=dabab_babab");
		// The header names the room with the newest word, and the count rides
		// the body when there is more than one.
		let header = &notices[2];
		assert!(header.summary);
		assert_eq!(header.id, SUMMARY_ID);
		assert!(!header.alert, "a header never buzzes");
		assert!(header.tail.is_empty());
		assert!(header.room.is_none());
		assert_eq!(header.group, "talebox:chats");
		assert_eq!(header.title, "Groceries has new messages.");
		assert_eq!(header.body.as_deref(), Some("2 chats have new messages."));
	}

	/// **Every kind stands in its own group** (`Notices.kt` `setGroup`): an
	/// update bubble has its own key, so a burst of chats can never swallow it.
	#[test]
	fn every_kind_stands_in_its_own_group() {
		let groups: Vec<&str> = [Kind::Shared, Kind::Conflict, Kind::Update, Kind::Chats]
			.iter()
			.map(|k| k.group())
			.collect();
		let unique: HashSet<&str> = groups.iter().copied().collect();
		assert_eq!(unique.len(), groups.len(), "one key per kind");
		assert_eq!(Kind::Update.group(), "talebox:update");
		assert_eq!(Kind::Chats.group(), "talebox:chats");
		// The room's bubbles share a group; an update does not.
		let rooms = compose(Kind::Chats, &[chat("c", "Groceries", "anna", &["me"])]);
		assert_eq!(rooms[0].group, Kind::Chats.group());
		assert_ne!(rooms[0].group, Kind::Update.group());
	}

	/// **The group header names the room with the newest word** (the owner's
	/// ask), not merely the first one offered: a windowed desktop look can hold
	/// two rooms whose arrival order is not their stamp order, so the header
	/// reads the keys' stamps.
	#[test]
	fn the_group_header_names_the_newest_room() {
		let mut older = chat("babab_dabab", "Groceries", "anna", &["me"]);
		older.key = "babab_dabab:5".to_owned();
		let mut newer = chat("dabab_babab", "the kitchen", "milo", &["me"]);
		newer.key = "dabab_babab:9".to_owned();
		let said = compose(Kind::Chats, &[older, newer]);
		let header = said.iter().find(|n| n.summary).expect("the header");
		assert_eq!(header.title, "the kitchen has new messages.");
		assert_eq!(header.body.as_deref(), Some("2 chats have new messages."));
		// One room: no count to add.
		let said = compose(Kind::Chats, &[chat("c", "Groceries", "anna", &["me"])]);
		assert_eq!(said.last().unwrap().title, "Groceries has new messages.");
		assert_eq!(said.last().unwrap().body, None);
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
		let announced =
			HashMap::from([("babab_dabab".to_owned(), 2), ("dabab_babab".to_owned(), 2)]);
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
		let current =
			HashMap::from([("babab_dabab".to_owned(), 3), ("dabab_babab".to_owned(), 2)]);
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
		assert_eq!(
			heard.0.mlock().len(),
			2,
			"the room's bubble and the group's header"
		);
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
		assert_eq!(gone.len(), 2, "the room's bubble and the group's header");
		let room = gone
			.iter()
			.find(|n| n.id == "talebox-chat-dabab_babab")
			.expect("the room");
		assert!(room.clear);
		assert!(gone.iter().any(|n| n.id == SUMMARY_ID && n.clear));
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
		assert_eq!(
			notify.withdraw(&gone.read).len(),
			2,
			"the room and the header"
		);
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
			HashMap::from([("babab_dabab".to_owned(), 5), ("dabab_babab".to_owned(), 2),])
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
		assert_eq!(
			again.chat_watermarks(),
			HashMap::from([("c".to_owned(), 5)])
		);
		assert_eq!(chat_id("c"), "talebox-chat-c");
		std::fs::remove_file(&path).ok();
	}

	#[test]
	fn a_chat_record_keeps_its_shape() {
		let notice = chat_notice(&chat("babab_dabab", "Groceries", "anna", &[
			"me", "anna", "bo",
		]));
		let printed = notice.record();
		assert_eq!(printed["event"], "notice");
		assert_eq!(printed["kind"], "chats");
		assert_eq!(printed["id"], "talebox-chat-babab_dabab");
		assert_eq!(printed["title"], "anna wrote in Groceries.");
		// **A silent update is a visible one**: the bubble carries the newest
		// line the row knows, so a later message in a spell changes it.
		assert_eq!(printed["body"], LINE);
		assert_eq!(printed["path"], "/app/tavla?c=babab_dabab");
		assert_eq!(printed["alert"], true);
		assert_eq!(printed["clear"], false);
		// **The bubble says who and what it is in** (`Notices.kt` reads all
		// three): the group it stands in, the room's own name for a
		// `MessagingStyle` conversation title, and the speaker it is from.
		assert_eq!(printed["group"], "talebox:chats");
		// **The newest node the bubble drew** (`Summary::last.node`): a read marks
		// a node and not a time, so this is the one field a `Mark as read` action
		// spends (`crate::wake::mark_seen`).
		assert_eq!(printed["node"], NODE);
		assert_eq!(printed["room"], "Groceries");
		assert_eq!(printed["who"], "anna");
		// **The row's own preview names no picture**: the wake found none for
		// this speaker, so the bubble and its one line carry `null` and the
		// phone draws its bundled default face. The keys are the record's all the
		// same: a missing one reads exactly like a null one.
		assert!(
			printed.get("face").is_some(),
			"the record carries the field"
		);
		assert_eq!(printed["face"], Value::Null);
		assert_eq!(printed["summary"], false);
		// The row's own newest line seeds the tail, so even a room whose tail
		// was not fetched has a `MessagingStyle` with something in it.
		assert_eq!(printed["tail"].as_array().unwrap().len(), 1);
		assert_eq!(printed["tail"][0]["who"], "anna");
		assert_eq!(printed["tail"][0]["text"], LINE);
		assert!(
			printed["tail"][0].get("face").is_some(),
			"each line carries it"
		);
		assert_eq!(printed["tail"][0]["face"], Value::Null);
	}

	/// **What one line wears is one of three states, never two at once**
	/// ([`worn_by`]): its sender's own picture where the wake found one, their
	/// own mark ([`crate::marks::of`]) where it found none, and nothing where the
	/// line names nobody. A picture outranks a mark — the order
	/// `web/common/comps/UserImg.svelte` draws a person in, and the order
	/// `Notices.kt::face` must draw in: the phone may never show a disc over
	/// somebody's photograph.
	#[test]
	fn a_picture_outranks_a_mark() {
		let photo = || Some("/blobs/face.bin".to_owned());
		let mark = || {
			Some(Mark::Disc {
				mark: 1,
				tint: "#4ac06c".to_owned(),
			})
		};
		assert_eq!(worn_by(photo(), mark()), (photo(), None));
		assert_eq!(worn_by(None, mark()), (None, mark()));
		assert_eq!(worn_by(None, None), (None, None));
		// **A photo outranks the box's lyre too**: a real picture is a real
		// picture, and the order the phone draws in may not special-case her.
		assert_eq!(
			worn_by(photo(), crate::marks::worn("Lyra", true)),
			(photo(), None)
		);
	}

	/// **A line the core calls the box's wears her lyre, and a person's line
	/// keeps the disc of their name** ([`Bubble::by_box`], [`wear`]): the
	/// transcript's own `role` is the judgement, and `wear` is the rule — never
	/// `of("Lyra")`, the plate the old round drew for her.
	#[test]
	fn a_box_line_wears_her_lyre_and_a_persons_keeps_their_disc() {
		let transcript = serde_json::json!({
			"messages": [
				{"name": "anna", "role": "user", "content": "did you get the milk?", "at": 1},
				{"name": "Lyra", "role": "assistant", "content": "got it", "at": 2},
			]
		})
		.to_string();
		let mut tail = tail_lines(&transcript);
		assert_eq!(tail.len(), 2);
		assert!(!tail[0].by_box, "a person's line is not the box's");
		assert!(tail[1].by_box, "the assistant's own turn is the box's");
		// No roster named a picture, so what each wears is the rule's answer.
		wear(&mut tail, &HashMap::new());
		assert_eq!(tail[0].mark, crate::marks::of("anna"));
		assert_ne!(tail[0].mark, Some(Mark::Lyre), "a person is not the box");
		assert_eq!(tail[1].mark, Some(Mark::Lyre), "the box wears her lyre");
		assert_ne!(
			tail[1].mark,
			crate::marks::of("Lyra"),
			"her face is not the disc of her name"
		);
		// A box too old to carry a role reads as a person, exactly as it drew:
		// the plate, never a lyre guessed from a name.
		let old =
			serde_json::json!({ "messages": [{"name": "Lyra", "content": "hi", "at": 1}] })
				.to_string();
		assert!(!tail_lines(&old)[0].by_box, "no role, no judgement");
	}

	/// **The line that names nobody keeps the bundled disc** (`Notices.kt::face`'s
	/// third case): [`crate::marks`] derives a face for every name, and nobody
	/// speaking is the one line with neither a picture nor a mark.
	#[test]
	fn only_a_line_that_names_nobody_keeps_the_bundled_disc() {
		let (_, mark) = worn_by(None, crate::marks::worn("anna", false));
		assert!(mark.is_some(), "a name wears its own mark");
		// A picture still outranks it.
		let photo = Some("/blobs/face.bin".to_owned());
		assert_eq!(
			worn_by(photo.clone(), crate::marks::worn("anna", false)),
			(photo, None)
		);
		// …and nobody speaking is the one line with no mark at all.
		assert_eq!(worn_by(None, crate::marks::worn("", false)), (None, None));
	}

	/// **A mark reaches the record on the line that wears it, and the bubble's
	/// header wears its newest speaker's** (`Bubble::mark`, `Notice::mark`): the
	/// phone reads exactly these two fields (`Notices.kt::face`), so their shape
	/// is the contract — and the owner's ruling is that the header wears one too.
	#[test]
	fn a_line_and_the_header_carry_the_wakes_mark() {
		let line = |who: &str, mark: Option<Mark>| Bubble {
			who: who.to_owned(),
			by_box: false,
			text: "hi".to_owned(),
			at: 5,
			node: None,
			media: None,
			image: None,
			face: None,
			mark,
		};
		let mut item = chat("c", "Groceries", "milo", &["me", "milo"]);
		item.tail = vec![
			line(
				"anna",
				Some(Mark::Disc {
					mark: 2,
					tint: "#c26a3a".to_owned(),
				}),
			),
			line(
				"milo",
				Some(Mark::Disc {
					mark: 3,
					tint: "#7b74d8".to_owned(),
				}),
			),
		];
		let printed = chat_notice(&item).record();
		assert_eq!(printed["tail"][0]["mark"]["mark"], 2);
		assert_eq!(printed["tail"][0]["mark"]["tint"], "#c26a3a");
		assert_eq!(printed["tail"][0]["mark"]["kind"], "disc");
		assert_eq!(printed["tail"][1]["mark"]["mark"], 3);
		// The notification's own face is the newest line's — the very speaker
		// `face` is — and here she is a person's, so a disc.
		assert_eq!(printed["mark"]["kind"], "disc");
		assert_eq!(printed["mark"]["mark"], 3);
		assert_eq!(printed["mark"]["tint"], "#7b74d8");
		// **The box's own line carries her lyre, and the notification's own
		// face follows its newest speaker** ([`crate::marks::worn`]): one `kind`
		// tag, no fifth glyph, and `mark`/`tint` are not on a lyre at all.
		let lyre = chat_notice(&{
			let mut boxed = item.clone();
			boxed.tail = vec![
				line("anna", crate::marks::of("anna")),
				line("Lyra", Some(Mark::Lyre)),
			];
			boxed
		})
		.record();
		assert_eq!(
			lyre["tail"][0]["mark"]["kind"], "disc",
			"a person keeps their disc"
		);
		assert_eq!(lyre["tail"][1]["mark"]["kind"], "lyre");
		assert!(
			lyre["tail"][1]["mark"].get("tint").is_none(),
			"her face is not a plate, so it has no tint"
		);
		assert_eq!(
			lyre["mark"]["kind"], "lyre",
			"the bubble's own face follows her"
		);
		// A line the cache did not name still carries the field, as `null`:
		// a half-mark is not a shape this record has.
		let mut bare = chat("c", "Groceries", "anna", &["me", "anna"]);
		bare.tail = vec![line("anna", None)];
		let printed = chat_notice(&bare).record();
		assert!(printed["tail"][0].get("mark").is_some());
		assert_eq!(printed["tail"][0]["mark"], Value::Null);
		assert_eq!(printed["mark"], Value::Null);
	}

	/// **A bubble carries the room's tail** (`Notices.kt` folds it into a
	/// `MessagingStyle`): each line's speaker, words, stamp, picture and face —
	/// and the working `media` field never reaches the record.
	#[test]
	fn a_chat_record_carries_the_rooms_tail() {
		let mut item = chat("c", "Groceries", "anna", &["me", "anna"]);
		item.tail = vec![
			Bubble {
				who: "anna".to_owned(),
				by_box: false,
				text: "did you get the milk?".to_owned(),
				at: 5,
				node: Some("kajad_dokot".to_owned()),
				media: None,
				image: None,
				face: None,
				mark: None,
			},
			Bubble {
				who: "milo".to_owned(),
				by_box: false,
				text: "got it".to_owned(),
				at: 6,
				node: Some("bafab_zumiv".to_owned()),
				media: Some(Media {
					id: "kajad_dokot".to_owned(),
					name: Some("cat.jpg".to_owned()),
					count: 1,
					words: true,
					kind: None,
				}),
				image: Some("/blobs/x.bin".to_owned()),
				face: Some("/blobs/face.bin".to_owned()),
				mark: None,
			},
		];
		let printed = chat_notice(&item).record();
		assert_eq!(printed["tail"][0]["who"], "anna");
		assert_eq!(printed["tail"][0]["text"], "did you get the milk?");
		assert_eq!(printed["tail"][0]["face"], Value::Null, "anna has no face");
		assert_eq!(printed["tail"][1]["at"], 6);
		assert_eq!(printed["tail"][1]["image"], "/blobs/x.bin");
		assert_eq!(
			printed["tail"][1]["face"], "/blobs/face.bin",
			"a line's own face is the record's, like its image"
		);
		assert!(printed["tail"][1].get("media").is_none());
		// The working `node` never reaches a line either — it rides the record's
		// own top-level field, and it is the **newest** line's.
		assert!(printed["tail"][0].get("node").is_none());
		assert_eq!(printed["node"], "bafab_zumiv");
		// **The bubble's own face is its speaker's**: the newest line's, and the
		// phone draws it as the notification's own (the shade's large icon) — the
		// style's user person is the member's now.
		assert_eq!(printed["face"], "/blobs/face.bin");
	}

	/// **The user person is the member holding the phone, never the newest
	/// speaker** ([`Notice::me`], `Notices.kt::member`): Android reads a
	/// `MessagingStyle`'s user person as the phone's owner, so a reply typed into
	/// the shade is drawn as theirs — naming the sender there put the member's
	/// own words under somebody else's name and face.
	#[test]
	fn the_user_person_is_the_member_never_the_newest_speaker() {
		let mut item = chat("c", "Groceries", "anna", &["me", "anna", "bo"]);
		item.me = Some("momo".to_owned());
		item.me_face = Some("/blobs/momo.bin".to_owned());
		let notice = chat_notice(&item);
		// The sentence and the bubble's own face are the sender's still…
		assert_eq!(notice.who.as_deref(), Some("anna"));
		assert_eq!(notice.title, "anna wrote in Groceries.");
		// …and the user person is the phone's owner, with their own face.
		assert_eq!(notice.me.as_deref(), Some("momo"));
		assert_eq!(notice.me_face.as_deref(), Some("/blobs/momo.bin"));
		assert_eq!(notice.me_mark, crate::marks::of("momo"));
		assert_ne!(notice.me, notice.who, "the owner is never the speaker");
		// A device that never learned who holds it keeps no name and no face:
		// the phone falls back to the app's own name (androidx refuses an empty
		// one) rather than to the speaker's.
		let bare = chat_notice(&chat("c", "Groceries", "anna", &["me", "anna", "bo"]));
		assert_eq!(bare.me, None);
		assert_eq!(bare.me_face, None);
		assert_eq!(bare.me_mark, None);
	}

	/// **The member's own identity is read off the claims this device cached**
	/// ([`member`], `crate::http::WHOAMI`): the name the phone's owner answers to
	/// and the media id of their own picture — never the speaker's, and nothing at
	/// all when the box never said who.
	#[test]
	fn the_member_is_read_off_the_cached_claims() {
		let dir =
			std::env::temp_dir().join(format!("talebox_notify_member_{}", std::process::id()));
		std::fs::remove_dir_all(&dir).ok();
		std::fs::create_dir_all(&dir).unwrap();
		let shell = Arc::new(Shell::open_bare(dir));
		assert_eq!(member(&shell), (None, None), "nothing cached, nobody named");
		shell.cache_set(
			crate::http::WHOAMI,
			r#"{"user":"momo","photo":"kajad_dokot"}"#,
		);
		assert_eq!(
			member(&shell),
			(Some("momo".to_owned()), Some("kajad_dokot".to_owned()))
		);
		// A member with no picture is still a member; a blank name is nobody.
		shell.cache_set(crate::http::WHOAMI, r#"{"user":"momo"}"#);
		assert_eq!(member(&shell), (Some("momo".to_owned()), None));
		shell.cache_set(crate::http::WHOAMI, r#"{"user":"  "}"#);
		assert_eq!(member(&shell), (None, None));
	}

	/// **The tail is the room's last few lines** (`docs/notifications.md`,
	/// "The phone"): the newest displayed messages, oldest first, each with its
	/// speaker — and the newest line's picture is the one the record points at.
	#[test]
	fn the_tail_is_the_rooms_last_few_lines() {
		let messages: Vec<Value> = (1..=7)
			.map(|n| {
				serde_json::json!({
					"name": if n % 2 == 0 { "anna" } else { "milo" },
					"content": "hi",
					"at": n,
				})
			})
			.collect();
		let transcript = serde_json::json!({ "messages": messages }).to_string();
		let tail = tail_lines(&transcript);
		assert_eq!(
			tail.len(),
			TAIL_MESSAGES,
			"a bubble is a glance, not a scroll"
		);
		// The newest few, oldest first: stamps 3 through 7.
		assert_eq!(tail.first().unwrap().at, 3);
		assert_eq!(tail.last().unwrap().at, 7);
		assert_eq!(tail.last().unwrap().who, "milo");
		// A line that carried a picture but said nothing shows the file's name,
		// and keeps the media id for the bytes to be looked up by.
		let shot = serde_json::json!({
			"messages": [{
				"name": "anna",
				"content": "",
				"at": 9,
				"attachments": [
					{"id": "kajad_dokot", "name": "cat.jpg", "url": "/kurji/kajad_dokot"}
				]
			}]
		})
		.to_string();
		let tail = tail_lines(&shot);
		assert_eq!(tail.len(), 1);
		assert_eq!(tail[0].text, "cat.jpg", "a picture says its file's name");
		assert_eq!(
			tail[0].media.as_ref().map(|media| media.id.as_str()),
			Some("kajad_dokot")
		);
		assert!(tail[0].image.is_none(), "the image is looked up later");
		// A message with neither words nor a file is nothing said.
		assert!(tail_lines(r#"{"messages":[{"name":"x","content":" "}]}"#).is_empty());
	}

	/// **A bubble's line is the box's preview, not the markdown it drew.** An
	/// answer that said `**bold**` reaches the shade as `bold`: [`tail_lines`]
	/// reads `ViewMessage::preview` (`view::readable_markdown`'s one line), and
	/// the raw `content` — what the web renders as markdown — is only the
	/// fallback for a box too old to carry a preview.
	#[test]
	fn a_tail_line_reads_the_boxes_preview_not_the_markdown() {
		let transcript = serde_json::json!({
			"messages": [
				{"name": "Lyra", "content": "**bold** and `code`", "preview": "bold and code", "at": 1},
				{"name": "Lyra", "content": "# a heading", "at": 2},
			]
		})
		.to_string();
		let tail = tail_lines(&transcript);
		assert_eq!(
			tail[0].text, "bold and code",
			"the box's own words, not the markers that drew them"
		);
		assert_eq!(
			tail[1].text, "# a heading",
			"with no preview the raw content stands, so an old box loses nothing"
		);
	}

	/// **A line that carried files knows what it carried** ([`tail_lines`]): the
	/// newest attachment — an album's last upload is the one a glance can show —
	/// its own name, and how many there were. The kind is `None` here: it is the
	/// box's to say ([`kind`]), and a name's extension never answers.
	#[test]
	fn a_line_carries_the_files_its_message_had() {
		let transcript = serde_json::json!({
			"messages": [{
				"name": "milo", "content": "", "at": 9,
				"attachments": [
					{"id": "hobab", "name": "one.jpg", "url": "/kurji/hobab"},
					{"id": "kajad", "name": "two.jpg", "url": "/kurji/kajad"},
					{"id": "dokot", "name": "three.jpg", "url": "/kurji/dokot"},
				]
			}]
		})
		.to_string();
		let tail = tail_lines(&transcript);
		let media = tail[0]
			.media
			.as_ref()
			.expect("the files stay with the line");
		assert_eq!(media.id, "dokot", "the newest attachment is the one shown");
		assert_eq!(media.name.as_deref(), Some("three.jpg"));
		assert_eq!(media.count, 3);
		assert!(!media.words, "the message said nothing of its own");
		assert_eq!(media.kind, None, "the box has not been asked yet");
		assert_eq!(
			tail[0].text, "three.jpg",
			"the name stands until the box says what it is"
		);
	}

	/// **A `Content-Type` names a kind, and nothing else does** ([`kind_of`]) —
	/// never the extension on the name (the tree carries no kind on purpose,
	/// `conversation::view::AttachmentView`).
	#[test]
	fn a_content_type_names_what_a_file_is() {
		assert_eq!(kind_of("image/jpeg"), Some(MediaKind::Photo));
		assert_eq!(
			kind_of("image/webp; charset=binary"),
			Some(MediaKind::Photo),
			"a parameter is not part of the type"
		);
		assert_eq!(kind_of(" VIDEO/mp4"), Some(MediaKind::Video));
		assert_eq!(kind_of("audio/wav"), Some(MediaKind::Audio));
		assert_eq!(kind_of("application/pdf"), Some(MediaKind::File));
		assert_eq!(kind_of(""), None, "an answer with no type says nothing");
	}

	/// **A message that carried files and said nothing says what a person
	/// would** ([`speak`], [`Media::said`]): the words instead of a filename,
	/// counted when there are several, and naming the one file where a name is
	/// the useful thing about it.
	#[test]
	fn a_media_only_line_says_what_a_person_would() {
		let line = |kind: Option<MediaKind>, count: usize, name: Option<&str>| {
			let mut tail = [Bubble {
				who: "milo".to_owned(),
				by_box: false,
				text: "morning_song.wav".to_owned(),
				at: 1,
				node: None,
				media: Some(Media {
					id: "kajad_dokot".to_owned(),
					name: name.map(str::to_owned),
					count,
					words: false,
					kind,
				}),
				image: None,
				face: None,
				mark: None,
			}];
			speak(&mut tail);
			tail
		};
		let said = |kind, count, name| line(kind, count, name)[0].text.clone();
		assert_eq!(
			said(Some(MediaKind::Photo), 1, Some("cat.jpg")),
			"sent you a photo"
		);
		assert_eq!(said(Some(MediaKind::Photo), 4, None), "sent you 4 photos");
		assert_eq!(
			said(Some(MediaKind::Video), 1, Some("clip.mp4")),
			"sent you a video"
		);
		assert_eq!(said(Some(MediaKind::Video), 2, None), "sent you 2 videos");
		assert_eq!(
			said(Some(MediaKind::Audio), 1, Some("morning_song.wav")),
			"sent you an audio"
		);
		assert_eq!(
			said(Some(MediaKind::File), 1, Some("report.pdf")),
			"sent you a file: report.pdf",
			"one file's name is the useful thing about it"
		);
		assert_eq!(said(Some(MediaKind::File), 4, None), "sent you 4 files");
	}

	/// **A line's own words are never replaced, and an unresolved kind changes
	/// nothing** ([`speak`]): the picture still rides with the words, and a box
	/// that answered nothing leaves the file's own name where it stood — the
	/// silent degradation this road falls back on.
	#[test]
	fn a_line_keeps_its_words_and_an_unresolved_kind_changes_nothing() {
		let bubble = |words: bool, kind: Option<MediaKind>, text: &str| Bubble {
			who: "milo".to_owned(),
			by_box: false,
			text: text.to_owned(),
			at: 1,
			node: None,
			media: Some(Media {
				id: "kajad_dokot".to_owned(),
				name: Some("cat.jpg".to_owned()),
				count: 1,
				words,
				kind,
			}),
			image: None,
			face: None,
			mark: None,
		};
		let mut wrote = [bubble(true, Some(MediaKind::Photo), "look at this")];
		speak(&mut wrote);
		assert_eq!(
			wrote[0].text, "look at this",
			"the member's own words stand, the picture rides along"
		);
		assert!(
			wrote[0]
				.media
				.as_ref()
				.and_then(Media::poster_key)
				.is_some(),
			"a known photo still gets its picture"
		);

		let mut unknown = [bubble(false, None, "report.pdf")];
		speak(&mut unknown);
		assert_eq!(unknown[0].text, "report.pdf", "the filename, as before");
		assert_eq!(
			unknown[0].media.as_ref().and_then(Media::poster_key),
			None,
			"no kind, no picture"
		);
	}

	/// **A photo and a video have a picture; audio and a file do not**
	/// ([`Media::poster_key`]): the poster rung the box pre-warms, and for a
	/// video the `ss=1` key — frame zero of real-world video is routinely black
	/// (`web/common/utils/media.js::VIDEO_POSTER_Q`).
	#[test]
	fn the_picture_is_the_pre_warmed_poster() {
		let key = |kind| {
			Media {
				id: "kajad_dokot".to_owned(),
				name: Some("clip.mp4".to_owned()),
				count: 1,
				words: false,
				kind: Some(kind),
			}
			.poster_key()
		};
		assert_eq!(
			key(MediaKind::Photo).as_deref(),
			Some("/kurji/kurji/kajad_dokot?type=image/webp&max=500_2")
		);
		assert_eq!(
			key(MediaKind::Video).as_deref(),
			Some("/kurji/kurji/kajad_dokot?type=image/webp&max=500_2&ss=1"),
			"a video's still is one millisecond in, not frame zero"
		);
		assert_eq!(key(MediaKind::Audio), None, "words, not a waveform");
		assert_eq!(key(MediaKind::File), None, "words, not a file glyph");
	}

	/// **The record the phone reads carries the composed words and the picture**
	/// — the only two things Kotlin needs for a media message — and never the
	/// media id or kind themselves: the words already said what it is, and the
	/// phone composes nothing (docs/notifications.md, "The record").
	#[test]
	fn a_media_record_speaks_and_shows_its_picture() {
		let mut item = chat("c", "the kitchen", "milo", &["me", "milo", "anna"]);
		item.tail = vec![Bubble {
			who: "milo".to_owned(),
			by_box: false,
			text: "cat.jpg".to_owned(),
			at: 9,
			node: Some(NODE.to_owned()),
			media: Some(Media {
				id: "kajad_dokot".to_owned(),
				name: Some("cat.jpg".to_owned()),
				count: 1,
				words: false,
				kind: Some(MediaKind::Photo),
			}),
			image: Some("/blobs/poster.bin".to_owned()),
			face: None,
			mark: None,
		}];
		speak(&mut item.tail);
		let printed = chat_notice(&item).record();
		assert_eq!(printed["title"], "milo wrote in the kitchen.");
		assert_eq!(
			printed["body"], "sent you a photo",
			"the bubble's body says what arrived"
		);
		assert_eq!(printed["tail"][0]["text"], "sent you a photo");
		assert_eq!(printed["tail"][0]["image"], "/blobs/poster.bin");
		assert!(
			printed["tail"][0].get("media").is_none(),
			"the id and the kind stay on this side of the door"
		);
	}

	/// **A room with a read mark asks only for what is new** (`notify::tails`,
	/// `notify::tail_ask`): the fetch carries the member's own watermark as
	/// `since`, so the box answers the displayed messages after it and never the
	/// ones already read. A room the box holds no mark for asks for the newest
	/// few, byte for byte what it asked before.
	#[test]
	fn a_room_with_a_read_mark_asks_only_for_what_is_new() {
		let marked = chat_marked("c", "Groceries", "anna", &["me", "anna"], NODE);
		let ask: Value = serde_json::from_str(&tail_ask(&marked)).expect("an ask is json");
		assert_eq!(ask["since"], NODE, "the mark rides the ask");
		assert_eq!(ask["limit"], TAIL_MESSAGES);
		assert!(
			ask.get("around").is_none(),
			"a since read is the tail, not a centred page"
		);

		// No mark: today's ask, exactly.
		let plain = chat("c", "Groceries", "anna", &["me", "anna"]);
		assert_eq!(
			serde_json::from_str::<Value>(&tail_ask(&plain)).unwrap(),
			serde_json::json!({ "limit": TAIL_MESSAGES })
		);

		// The mark is somebody's node key, never a shape to splice: json quotes
		// whatever it is.
		let odd = Item {
			since: Some("a\"b{}".to_owned()),
			..marked
		};
		assert_eq!(
			serde_json::from_str::<Value>(&tail_ask(&odd)).unwrap()["since"],
			"a\"b{}"
		);
	}

	/// **The row's own `seen` rides the item** (`Summary::seen`, `Item::since`):
	/// the node the member's watermark has reached, and only that node. A row from
	/// a box holding no mark reads `None`.
	#[test]
	fn a_chat_item_reads_the_members_own_read_mark() {
		assert!(
			chat("c", "Groceries", "anna", &["me", "anna"])
				.since
				.is_none(),
			"no mark on the row, none on the item"
		);
		let marked = chat_marked("c", "Groceries", "anna", &["me", "anna"], NODE);
		assert_eq!(marked.since.as_deref(), Some(NODE));
	}

	/// **A since answer leaves only the new lines** (`notify::tails`,
	/// `notify::tail_of`): the read the box answers a `since` ask with holds the
	/// messages after the mark, so the bubble can never show a line already read —
	/// and a read that found **nothing new** empties the tail rather than keeping
	/// the row's seeded preview, so the bubble falls back to its one sentence and
	/// offers no read or reply (`Notice::node` is then `None`).
	#[test]
	fn a_since_answer_leaves_only_the_new_lines() {
		// A room whose row seeded an already-read line, and the box's answer of
		// what is new past the mark.
		let mut item = chat("c", "Groceries", "anna", &["me", "anna"]);
		assert_eq!(item.tail.len(), 1, "the row's own preview seeded a line");
		let answer = serde_json::json!({
			"messages": [
				{"name": "anna", "content": "did you get the milk?", "at": 5,
					"node": "kajad_dokot"},
				{"name": "milo", "content": "got it", "at": 6, "node": "bafab_zumiv"},
			]
		})
		.to_string();
		tail_of(&mut item, &answer);
		assert_eq!(
			item
				.tail
				.iter()
				.map(|b| b.text.as_str())
				.collect::<Vec<_>>(),
			["did you get the milk?", "got it"],
			"only the new lines, oldest first"
		);
		assert!(
			item.tail.iter().all(|b| b.text != LINE),
			"never the preview the member had already read"
		);

		// Nothing new after the mark: the tail empties, and the bubble is its one
		// sentence with no node to mark or reply to.
		let mut quiet = chat("c", "Groceries", "anna", &["me", "anna"]);
		tail_of(
			&mut quiet,
			&serde_json::json!({ "messages": [] }).to_string(),
		);
		assert!(
			quiet.tail.is_empty(),
			"the seeded preview is gone, not kept"
		);
		let notice = chat_notice(&quiet);
		assert_eq!(notice.node, None, "nothing drawn, nothing to mark");
		assert_eq!(notice.body, None, "the sentence stands alone");
	}

	/// **The last room read takes the group's header down** (`Notify::withdraw`):
	/// a summary with nothing behind it is a bubble about nothing.
	#[test]
	fn reading_the_last_room_takes_the_summary_down() {
		let (notify, _) =
			announced(&sidebar(&[("babab_dabab", true), ("dabab_babab", true)]));
		// One room read, one still standing: no header clear.
		let gone = notify.withdraw(&["babab_dabab".to_owned()]);
		assert_eq!(gone.len(), 1);
		assert!(!gone.iter().any(|n| n.id == SUMMARY_ID));
		// The last room read: the header comes down with it.
		let gone = notify.withdraw(&["dabab_babab".to_owned()]);
		assert_eq!(gone.len(), 2);
		let header = gone
			.iter()
			.find(|n| n.id == SUMMARY_ID)
			.expect("the header");
		assert!(header.clear);
		assert!(header.summary);
	}

	/// **`forget` ends a room's spell now, and knows what else that takes down**
	/// (`crate::wake::mark_seen`, `crate::wake::reply`): the room's announcements
	/// leave the told-set without waiting for the next look, and the group's
	/// header comes down **only when that room was the last one announced** —
	/// *the header stands iff a room does* (`Notify::withdraw`).
	#[test]
	fn forgetting_a_room_takes_the_header_only_when_it_was_the_last() {
		let (notify, _) =
			announced(&sidebar(&[("babab_dabab", true), ("dabab_babab", true)]));
		// One of two rooms announced: the room's bubble's own id is the whole
		// answer, and the header stays for the room still standing.
		assert_eq!(notify.forget("babab_dabab"), Vec::<String>::new());
		// The spell really ended now, not on the next look: the same stamp is
		// news again and buzzes.
		let again = notify.chat_look(&sidebar(&[("babab_dabab", true)]));
		assert!(
			again
				.risen
				.iter()
				.any(|i| i.key == "babab_dabab:1" && i.alert),
			"the forgotten room is news again, now"
		);
		// The last room announced: the header must come down with it, or it
		// would stand in the shade with nothing behind it.
		assert_eq!(notify.forget("dabab_babab"), vec![SUMMARY_ID.to_owned()]);
		// A room nobody announced takes nothing down — no header of its own to
		// clear, and never another room's.
		assert_eq!(notify.forget("nothing"), Vec::<String>::new());
	}

	/// **The forget is kept on disk**, so the action that ends a spell survives a
	/// process started cold by it: the told-set lives beside the family's journal
	/// (`Shell::notices`), and a second reader sees the room gone
	/// ([`Told::save`]).
	#[test]
	fn forgetting_a_room_is_kept_on_disk() {
		let path = std::env::temp_dir()
			.join(format!("talebox_forget_{}", std::process::id()))
			.join("notices.json");
		std::fs::remove_dir_all(path.parent().unwrap()).ok();
		let mut told = Told::open(Some(path.clone()));
		assert!(told.mark("chats:c:5"));
		told.save();
		let notify = Notify::new(Box::new(Quiet));
		notify.point_at(Some(path.clone()));
		assert_eq!(notify.forget("c"), vec![SUMMARY_ID.to_owned()]);
		// A process that comes back to the same file, cold, sees the spell ended.
		assert!(Told::open(Some(path.clone())).chat_watermarks().is_empty());
		std::fs::remove_dir_all(path.parent().unwrap()).ok();
	}

	/// **No rooms is no header** ([`compose`]): the chat group's header exists to
	/// summarise a room, so an empty chat row composes nothing at all — the same
	/// rule `Notify::withdraw` reads in the other direction, and the one a
	/// re-post after a clear would otherwise break.
	#[test]
	fn no_rooms_is_no_header() {
		assert!(compose(Kind::Chats, &[]).is_empty());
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
		assert_eq!(printed["room"], Value::Null);
		assert_eq!(printed["who"], Value::Null);
		// A bubble coming down carries nothing new, so there is nothing to mark
		// and no face to show — but both fields are still the record's.
		assert_eq!(printed["node"], Value::Null);
		assert!(
			printed.get("face").is_some(),
			"the record carries the field"
		);
		assert_eq!(printed["face"], Value::Null);
		assert_eq!(printed["tail"], serde_json::json!([]));
		assert_eq!(printed["clear"], true);
		assert_eq!(printed["alert"], false);
	}

	/// **Only a room's own bubble names a node** (`Notice::node`): the newest line
	/// the tail drew, and `null` for every row that is not one — a shared note, a
	/// copy, an update, the chat group's header, and both withdrawals, which
	/// carry nothing new. A phone that found a node on any of those would offer
	/// to mark a room read that it is not showing.
	#[test]
	fn only_a_rooms_bubble_names_a_node() {
		let one = |kind| {
			let rows = compose(kind, &[shared_item("babab_dabab", "anna")]);
			rows[0].record()["node"].clone()
		};
		assert_eq!(one(Kind::Shared), Value::Null);
		assert_eq!(one(Kind::Conflict), Value::Null);
		assert_eq!(one(Kind::Update), Value::Null);
		// The room's bubble names it; its header behind does not.
		let rooms = compose(Kind::Chats, &[chat("c", "Groceries", "anna", &["me"])]);
		assert_eq!(rooms[0].record()["node"], NODE);
		assert_eq!(
			rooms[1].record()["node"],
			Value::Null,
			"a header is no room"
		);
		assert_eq!(Notice::clearing("c").record()["node"], Value::Null);
		assert_eq!(Notice::clearing_summary().record()["node"], Value::Null);
		// A face belongs to a room's speaker, so it appears where the node does
		// and nowhere else: a header and a clear fall back to the phone's
		// bundled default.
		for printed in [
			rooms[1].record(),
			Notice::clearing("c").record(),
			Notice::clearing_summary().record(),
		] {
			assert!(
				printed.get("face").is_some(),
				"the record carries the field"
			);
			assert_eq!(printed["face"], Value::Null, "no room, no face");
		}
	}

	/// **The roster names a face or none** ([`faces`], [`roster`]): a `/auth/fed`
	/// answer's `members` become `user -> photo id` for the speakers a bubble may
	/// wear, and a member with no photo — or a body that isn't this shape at all —
	/// names nobody, so the phone draws its bundled default rather than a broken
	/// face.
	#[test]
	fn the_roster_names_a_face_or_none() {
		let body = serde_json::json!({
			"members": [
				{"user": "anna", "photo": "kajad_dokot"},
				{"user": "milo"},
				{"user": "lyra", "photo": Value::Null},
			]
		})
		.to_string();
		let roster = faces(body.as_bytes());
		assert_eq!(roster.get("anna").map(String::as_str), Some("kajad_dokot"));
		assert_eq!(roster.get("milo"), None, "no photo, no face");
		assert_eq!(roster.get("lyra"), None, "an explicit null is no photo");
		// A body that isn't the roster, or isn't json at all, is no roster.
		assert!(faces(br#"{"people": []}"#).is_empty());
		assert!(faces(b"not json").is_empty());
	}

	/// **Every line wears its own sender's face** ([`speakers`], [`tails`]): the
	/// people a tail shows and the roster names, each **once** however many lines
	/// they said — so a wake spends one picture fetch per person the bubble
	/// actually quotes, not one per line and not one for the newest speaker only.
	/// A line with no speaker, and a sender the roster does not name (milo),
	/// keeps none and falls to the phone's bundled default.
	#[test]
	fn a_tail_spends_one_face_per_person_its_lines_show() {
		let photos = HashMap::from([
			("anna".to_owned(), "kajad_dokot".to_owned()),
			("rubend".to_owned(), "pifav_dodoh".to_owned()),
		]);
		let said = |who: &str| Bubble {
			who: who.to_owned(),
			by_box: false,
			text: "hi".to_owned(),
			at: 1,
			node: None,
			media: None,
			image: None,
			face: None,
			mark: None,
		};
		let face = |who: &str, id: &str| (who.to_owned(), id.to_owned());
		// The bubble seen on the phone: milo, milo, rubend, milo — the roster
		// names rubend alone, and he is the one fetch this tail is worth. The
		// newest speaker (milo, and so the bubble's own face) names no picture.
		let tail = vec![said("milo"), said("milo"), said("rubend"), said("milo")];
		assert_eq!(
			speakers(&tail, &photos),
			vec![face("rubend", "pifav_dodoh")],
			"the newest speaker is not the only sender a line can wear"
		);
		// Three lines from one person are one entry — in the order they first
		// speak, never one fetch per line.
		let tail = vec![said("anna"), said("milo"), said("anna"), said("rubend")];
		assert_eq!(
			speakers(&tail, &photos),
			vec![face("anna", "kajad_dokot"), face("rubend", "pifav_dodoh")],
			"one entry per person, in first-speech order"
		);
		// A line that names no speaker is nobody's face, and no roster at all
		// spends no fetch.
		assert!(speakers(&[said("")], &photos).is_empty());
		assert!(speakers(&tail, &HashMap::new()).is_empty());
	}

	/// **A read is consumed only where the look's clearing can land**
	/// (`Notify::spend`, `notify::chats`). A desk's ping has a voice
	/// ([`Native`] delivers the clear) and takes the room down at once. A phone's
	/// ping has none — its notices reach [`Quiet`] and nowhere else — so it must
	/// leave the watermark standing, or the read is forgotten with the bubble
	/// still up and no later look able to withdraw it (the phone log,
	/// 2026-10-09). The doorbell is the phone's road: `crate::wake::once`
	/// withdraws the read it finds and returns the clear to Kotlin.
	#[test]
	fn a_read_is_withdrawn_only_where_the_clearing_can_land() {
		// A look with a voice: the room and the header it was the last of come
		// down, delivered, not merely returned.
		let (notify, heard) = announced(&sidebar(&[("babab_dabab", true)]));
		let read = notify.chat_look(&sidebar(&[("babab_dabab", false)]));
		assert!(read.risen.is_empty(), "nothing rose");
		assert_eq!(read.read, vec!["babab_dabab".to_owned()]);
		let (risen, gone) = notify.spend(read, true);
		assert!(risen.is_empty(), "no rise said");
		assert_eq!(gone.len(), 2, "the room and the header it was the last of");
		assert!(heard.0.mlock().iter().any(|n| n.clear));
		// A look with no voice (a phone's ping): nothing is consumed, so the
		// wake behind it still finds the read and withdraws it.
		let quiet = quiet_announced(&sidebar(&[("babab_dabab", true)]));
		let read = quiet.chat_look(&sidebar(&[("babab_dabab", false)]));
		assert_eq!(read.read, vec!["babab_dabab".to_owned()]);
		let (risen, gone) = quiet.spend(read, false);
		assert!(risen.is_empty(), "no voice, no rise");
		assert!(gone.is_empty(), "no voice, nothing consumed");
		assert_eq!(
			quiet.chat_look(&sidebar(&[("babab_dabab", false)])).read,
			vec!["babab_dabab".to_owned()],
			"the watermark stands, so the next wake still withdraws the room"
		);
	}

	/// **A silent update is still a visible one** (§6). A later message in a
	/// spell never buzzes (`alert` false), but it must change what the bubble
	/// says — the newest line, composed here and never in Kotlin — or a member
	/// cannot tell the bubble moved on (the owner, 2026-10-09: *if i don't know
	/// what they said, basically the bubble would stay the same*).
	#[test]
	fn a_silent_update_changes_what_the_bubble_says() {
		let now = |preview: &str, updated: u64| {
			serde_json::json!([{
				"id": "c", "title": "the kitchen", "named": true,
				"unread": true, "updated": updated, "members": ["me", "anna"],
				"last": {"author": "anna", "name": "anna", "preview": preview, "at": updated},
			}])
			.to_string()
		};
		let (notify, heard) = notifier();
		notify.offer(Kind::Chats, notify.chat_look(&now("on my way", 2)).risen);
		notify.flush(Kind::Chats);
		assert_eq!(heard.0.mlock()[0].body.as_deref(), Some("on my way"));
		// A later message in the same spell: the same bubble, a newer line, and
		// no second buzz.
		let again = notify.chat_look(&now("at the door", 3));
		assert_eq!(again.risen.len(), 1);
		assert!(!again.risen[0].alert, "no second buzz");
		notify.offer(Kind::Chats, again.risen);
		let said = notify.flush(Kind::Chats);
		let bubble = said
			.iter()
			.find(|n| n.id == "talebox-chat-c")
			.expect("the room's bubble");
		assert_eq!(
			bubble.body.as_deref(),
			Some("at the door"),
			"the bubble moved on, even though nothing buzzed"
		);
	}

	// ── the saying happens off the reactor ────────────────────────────

	/// The seam's recording twin: what it was asked to say, whether it ran on a
	/// thread that owned a runtime, and a ping per post so a test can wait for
	/// the delivery thread instead of sleeping.
	#[cfg(desktop)]
	#[derive(Default)]
	struct Recorded {
		posts: Mutex<Vec<Post>>,
		on_a_runtime: Mutex<Vec<bool>>,
		ping: Mutex<Option<std::sync::mpsc::Sender<()>>>,
	}

	#[cfg(desktop)]
	impl Speaker for Recorded {
		fn show(&self, post: Post) -> Option<u32> {
			let on_a_runtime = tokio::runtime::Handle::try_current().is_ok();
			self.on_a_runtime.mlock().push(on_a_runtime);
			self.posts.mlock().push(post);
			if let Some(ping) = self.ping.mlock().as_ref() {
				let _ = ping.send(());
			}
			// Any id will do: the bookkeeping is `tell`'s, not the seam's.
			Some(7)
		}
	}

	/// **A bubble is said on a thread that owns no reactor.** The doorbell says
	/// its sentence from inside a tokio task ([`say`]'s two-second window), and
	/// notify-rust's D-Bus call is std-blocking — and zbus's bridge may want a
	/// runtime of its own, which a `block_on` from a worker answers with
	/// "Cannot start a runtime from within a runtime". So the saying happens on
	/// a thread that owns no runtime, and this is the invariant, not the
	/// plumbing: `deliver` hands the notice over and returns.
	#[cfg(desktop)]
	#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
	async fn a_bubble_is_said_on_a_thread_that_owns_no_runtime() {
		let recorded = Arc::new(Recorded::default());
		let (said, heard) = std::sync::mpsc::channel();
		recorded.ping.mlock().replace(said);
		let native = Arc::new(Native::speaking(recorded.clone()));
		let notice = compose(Kind::Shared, &[shared_item("babab_dabab", "anna")]).remove(0);
		tokio::spawn(async move { native.deliver(&notice) })
			.await
			.expect("deliver says its piece on the worker and returns");
		heard
			.recv_timeout(Duration::from_secs(10))
			.expect("the delivery thread says the bubble");
		assert_eq!(
			recorded.posts.mlock()[0].title,
			"anna shared a note with you.",
			"the bubble reached the seam"
		);
		assert!(
			recorded.on_a_runtime.mlock().iter().all(|on| !on),
			"the saying happens on a thread that owns no runtime"
		);
	}

	/// **A clear is handled in the order it was delivered.** One delivery thread
	/// is what keeps a `clear` from racing the sentence behind it: the next
	/// bubble under the same id arrives after the clear ran, so it is fresh
	/// (nothing to replace) instead of replacing a bubble already taken down.
	#[cfg(desktop)]
	#[test]
	fn a_clear_is_handled_in_the_order_it_was_delivered() {
		let recorded = Arc::new(Recorded::default());
		let (said, heard) = std::sync::mpsc::channel();
		recorded.ping.mlock().replace(said);
		let native = Native::speaking(recorded.clone());
		let bubble =
			compose(Kind::Chats, &[chat("c", "Groceries", "anna", &["me"])]).remove(0);
		native.deliver(&bubble);
		native.deliver(&Notice::clearing("c"));
		native.deliver(&bubble);
		for _ in 0..2 {
			heard
				.recv_timeout(Duration::from_secs(10))
				.expect("the delivery thread says both bubbles");
		}
		let posts = recorded.posts.mlock();
		assert_eq!(posts.len(), 2, "a clear is not a bubble");
		assert_eq!(posts[0].replaces, None);
		assert_eq!(
			posts[1].replaces, None,
			"the clear ran first, so the bubble behind it is fresh"
		);
	}
}
