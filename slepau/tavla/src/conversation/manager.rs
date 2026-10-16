use std::{
	collections::HashMap,
	fs,
	path::{Path, PathBuf},
	sync::{Arc, Mutex},
	time::{SystemTime, UNIX_EPOCH},
};

use common::{
	init::write_atomic,
	utils::{LockRecover, MutexRecover},
};
use sha2::{Digest, Sha256};

use super::{
	markdown::{from_markdown, to_markdown, unreadable_reason},
	proquint::u32_to_proquint,
	spine::{self, Op, Stamped},
	tree::{ClientMetrics, ConversationTree},
	view,
};
use crate::config::data_dir;

/// Default "to" value for conversations (configurable in future)
const DEFAULT_TO: &str = "localhost";

/// Every user's folder: [`user_dir`]'s parent, and the root [`survey`] walks.
/// One name for it, so the walk and the doors cannot disagree about where a
/// transcript lives.
pub fn conversations_dir() -> PathBuf { data_dir().join("conversations") }

/// Where `user`'s conversations live. Conversations are per-user: whose
/// token asked is whose transcript loads, never one global dir.
///
/// Usernames come out of a verified token and match auth's username regex,
/// but a path component is a path component — refuse separators anyway.
fn user_dir(user: &str) -> PathBuf {
	assert!(
		!user.is_empty() && !user.contains(['/', '\\', '.']),
		"'{user}' isn't a username"
	);
	conversations_dir().join(user)
}

/// Write the tree to its file. Every save is a new version: `seq` is
/// recomputed from the log, so the view a device fetches after the ping
/// carries a number it can compare with the one it holds.
///
/// **The local write is a fact** (`docs/family_services.md`, tavla): every
/// node the log doesn't hold yet and every register that moved is committed
/// through [`spine::commit`] on the `writer` the caller was handed, and the
/// files are then rendered from what the log folds to — the very bytes a
/// replica materializes, so every box reads the same files. A room is one
/// file per member (`docs/tavla.md` §1), so a save lands the room on this
/// box ([`spine::materialize_room`]); the parse refusal above is this
/// member's own copy of it. Without a writer (tests, the CLI, a box with no
/// node key) the file is the live tree's, exactly as it always was.
///
/// Whole or not at all (`write_atomic`: tmp, fsync, rename), so a crash
/// mid-write can't leave a torn transcript. And never over one: a file
/// that is there but won't parse is refused, `InvalidData` — it is
/// somebody's conversation and the only copy, whatever this tree
/// believes it is.
pub fn save_conversation(
	writer: Option<&spine::Writer>,
	user: &str,
	tree: &mut ConversationTree,
) -> std::io::Result<()> {
	save_with(writer, user, tree, true)
}

/// **A turn's own intermediate save** (`proxy::TurnState::save_step`): the same
/// durable write, and the same ping to the room's live sockets, but **no wake is
/// armed** (`socket::ping_users_quiet`). A turn still answering will say more — a
/// tool call, a step's thinking, a partial burst — and the phone is to be rung
/// for the answer when the turn ends and it stands, never at each landing; the
/// person's own message and the answer keep [`save_conversation`]'s wake (the
/// owner's report: the notification arrived while Lyra was still calling tools).
pub fn save_conversation_quiet(
	writer: Option<&spine::Writer>,
	user: &str,
	tree: &mut ConversationTree,
) -> std::io::Result<()> {
	save_with(writer, user, tree, false)
}

/// The one save both entry points run: every fact committed, every copy
/// materialized, and the room told — `wake` alone deciding whether that telling
/// may ring a phone or only reaches the sockets already watching.
fn save_with(
	writer: Option<&spine::Writer>,
	user: &str,
	tree: &mut ConversationTree,
	wake: bool,
) -> std::io::Result<()> {
	let dir = user_dir(user);
	if !dir.exists() {
		fs::create_dir_all(&dir)?;
	}
	let md_path = dir.join(format!("{}.md", tree.id));
	if let Ok(existing) = fs::read_to_string(&md_path)
		&& from_markdown(&existing).is_none()
	{
		return Err(std::io::Error::new(
			std::io::ErrorKind::InvalidData,
			"That conversation's file is damaged; not writing over it.",
		));
	}

	// Who hears the save: **every member's device** — a live socket must fetch
	// the view its seq moved, or a ghost never dies — with the members whose own
	// watermark already covers the newest word named apart, so the wake can skip
	// them (`docs/tavla.md` §2/§6). The log is the last word on the room *and* on
	// every watermark, so the fold the save itself committed is the one to ask
	// (`view::caught_up`, `view::due`'s complement). Without a writer, or for a
	// conversation the fold does not hold, the live tree's own room is all there
	// is — the file's members, with no watermark to ask, and nobody caught up
	// (the safe direction for a wake is *more* unread, never less).
	let mut audience: Option<(Vec<String>, Vec<String>)> = None;
	match writer {
		Some(writer) => {
			// The write lock is the relay's too: an adoption and a save can
			// never interleave their fold-and-write, so the file a race leaves
			// behind is never the older fold's.
			let guard = writer.spine.wlock();
			let folded = match spine::commit(user, &writer.box_name, tree, &guard) {
				Ok((_, folded)) => folded,
				Err(why) => {
					log::warn!(
						"couldn't commit conversation {} to the spine: {why}",
						tree.id
					);
					guard.fold()
				},
			};
			if let Some(conversation) = folded.get(&tree.id) {
				tree.metrics.seq = conversation.metrics.seq;
				let markdown = to_markdown(conversation).map_err(damaged)?;
				write_atomic(&md_path, markdown.as_bytes())?;
				// The rest of the room, from the same fold: every member's copy
				// on this box, and nothing left in the folder of a member the
				// room has let go (§1). A failure here is a stale copy, not a
				// lost message — the facts landed, and the next pass repairs
				// them ([`spine::materialize_all`] at boot).
				if let Err(why) = spine::materialize_room(&folded, &tree.id, &data_dir()) {
					log::warn!("couldn't write the room's copies of {}: {why}", tree.id);
				}
				// The audiences too: no second fold, and no second lock, for an
				// answer this save already holds.
				audience = folded.conversations.get(&tree.id).map(|owned| {
					(
						owned.room.members.iter().cloned().collect(),
						view::caught_up(owned),
					)
				});
			} else {
				// The commit didn't land (a disk failure): the file keeps the
				// live tree so the next save has a state to retry from.
				tree.metrics.seq += 1;
				let markdown = to_markdown(tree).map_err(damaged)?;
				write_atomic(&md_path, markdown.as_bytes())?;
			}
		},
		None => {
			tree.metrics.seq += 1;
			let markdown = to_markdown(tree).map_err(damaged)?;
			write_atomic(&md_path, markdown.as_bytes())?;
		},
	}

	// The reference registry rides the save: kurji learns what this
	// conversation now points at (crate::claims).
	crate::claims::notify_saved();
	// And so do the devices of **every member**: a room's change is the room's
	// (`docs/tavla.md` §2/§6), so every durable change pings `conversations` and
	// then `conversations/<id>` — the room last, because that is the resource the
	// pusher keeps for the wake it arms (`common::push::settle` settles a wake
	// owed for that very room) — and the sidebar and this transcript re-request
	// themselves (crate::socket). The members already caught up ride the ping and
	// only the wake skips them (`view::caught_up`).
	//
	// **The author is who wrote the newest word, not the saver.** On the
	// person's own message that is the person — so excluding them wakes
	// nobody in a one-to-one, and arms no wake ahead of the answer. On the
	// box's answer it is the box (`view::last_speaker`), which is no member's
	// name, so the person *is* woken — the notification this feature exists
	// for (docs/notifications.md). The saver is only ever the file's owner,
	// and guessing them here would silence exactly that answer.
	let (members, caught_up) = audience.unwrap_or_else(|| {
		let members: Vec<String> = tree.metrics.room(user).members.into_iter().collect();
		(members, Vec::new())
	});
	let author = view::last_speaker(tree);
	// Both resources, in that order, and the wake's own question on each: a
	// socket only ever hears a ping, and only a wake ever rings a phone.
	let resources = [
		"conversations".to_string(),
		format!("conversations/{}", tree.id),
	];
	for resource in &resources {
		if wake {
			crate::socket::ping_users(
				members.iter().map(String::as_str),
				resource,
				author.as_deref(),
				caught_up.iter().map(String::as_str),
			);
		} else {
			crate::socket::ping_users_quiet(
				members.iter().map(String::as_str),
				resource,
				author.as_deref(),
				caught_up.iter().map(String::as_str),
			);
		}
	}

	Ok(())
}

/// A rendering refusal is this conversation's own damage, not a disk fault:
/// `InvalidData`, the same kind an unreadable file wears (`save_conversation`).
fn damaged(why: String) -> std::io::Error {
	std::io::Error::new(std::io::ErrorKind::InvalidData, why)
}

/// Every conversation `user` has, newest first. Small markdown files and
/// few of them (one person's chats), so reading the lot is the honest
/// index; a file that no longer parses is skipped, not fatal — but never
/// silently: it is that conversation gone from the drawer and from search
/// while its file is still there, so it is said in the log, by name.
///
/// **The read is per fetch; the parse behind it is not** ([`load_conversation`]
/// keeps one per unchanged file), so a drawer nothing has moved costs one
/// memory lookup per chat and no parse at all (`socket.rs::dispatch`).
pub fn list_conversations(user: &str) -> Vec<ConversationTree> {
	let dir = user_dir(user);
	let Ok(entries) = fs::read_dir(&dir) else {
		return Vec::new();
	};
	let mut ids: Vec<String> = entries
		.flatten()
		.filter_map(|e| {
			let path = e.path();
			// The markdown file is the conversation. A pre-`family.md` `.json`
			// savefile is not read (`docs/family_services.md`, tavla) — nothing
			// lists one.
			if path.extension().and_then(|x| x.to_str()) != Some("md") {
				return None;
			}
			path
				.file_stem()
				.and_then(|s| s.to_str())
				.map(str::to_string)
		})
		.collect();
	ids.sort();
	ids.dedup();
	let mut trees: Vec<ConversationTree> = ids
		.iter()
		.filter_map(|id| match load_conversation(user, id) {
			Ok(tree) => Some(tree),
			Err(why) => {
				log::warn!("conversation {id}: {why}");
				None
			},
		})
		.collect();
	trees.sort_by(|a, b| {
		b.metrics
			.last_seen
			.cmp(&a.metrics.last_seen)
			.then_with(|| a.id.cmp(&b.id))
	});
	trees
}

/// One conversation file as the disk holds it, readable or not.
#[derive(Debug, Clone)]
pub struct StoredConversation {
	/// The folder's name: whose copy this is (`conversations/<user>/<id>.md`).
	pub user: String,
	/// The file's stem, the conversation id.
	pub id: String,
	/// The file's size on disk, for an operator reading the inventory.
	pub bytes: u64,
	/// `Ok(())` when the reader takes the file; `Err(reason)` when it refuses
	/// ([`unreadable_reason`]) — the same refusal [`load_conversation`] gives,
	/// said in one sentence.
	pub readable: Result<(), String>,
}

/// **Every conversation file on this box**, sorted by user then id — the
/// inventory a surface names the unreadable ones from.
///
/// [`list_conversations`] answers "what can be shown", and a file it cannot
/// parse is exactly the one it drops: one `warn!`, and only if somebody opens
/// that drawer. The file is still there — invisible to the sidebar, to
/// search, to the export door and to `DELETE`, all of which read through
/// [`open_conversation`] first — so an operator has nothing to find, count or
/// act on. This is the one walk that asks the disk instead, and it asks it
/// with the reader's own verdict ([`from_markdown`]).
///
/// It walks `conversations/**` itself rather than through
/// [`load_conversation`]'s [`user_dir`]: the walk must survive a folder name
/// the doors' path guard would assert on, and a file nothing can read is the
/// one thing it exists to name.
///
/// `root` is [`conversations_dir`]; taking it rather than reading
/// `data_dir()` here is what lets a test own its folder.
pub fn survey(root: &Path) -> Vec<StoredConversation> {
	let Ok(users) = fs::read_dir(root) else {
		return Vec::new();
	};
	let mut files = Vec::new();
	for user in users.flatten() {
		let dir = user.path();
		let Some(name) = dir.file_name().and_then(|n| n.to_str()) else {
			continue;
		};
		// A dotfile is not a user, and neither is a plain file: the doors'
		// own `user_dir` would refuse both names.
		if name.starts_with('.') || !dir.is_dir() {
			continue;
		}
		let Ok(entries) = fs::read_dir(&dir) else {
			continue;
		};
		for entry in entries.flatten() {
			let path = entry.path();
			// The markdown file is the conversation; a pre-`family.md` `.json`
			// beside it is deleted, not read (`list_conversations`).
			if path.extension().and_then(|x| x.to_str()) != Some("md") {
				continue;
			}
			let Some(id) = path
				.file_stem()
				.and_then(|s| s.to_str())
				.map(str::to_string)
			else {
				continue;
			};
			let (bytes, readable) = match fs::read_to_string(&path) {
				Ok(md) => {
					let bytes = md.len() as u64;
					match from_markdown(&md) {
						Some(_) => (bytes, Ok(())),
						None => (bytes, Err(unreadable_reason(&md))),
					}
				},
				Err(why) => (
					fs::metadata(&path).map(|m| m.len()).unwrap_or(0),
					Err(format!("its bytes won't read: {why}")),
				),
			};
			files.push(StoredConversation {
				user: name.to_string(),
				id,
				bytes,
				readable,
			});
		}
	}
	files.sort_by(|a, b| a.user.cmp(&b.user).then_with(|| a.id.cmp(&b.id)));
	files
}

/// Remove a conversation for good. Its generated images are kurji's
/// records and follow kurji's own rules (the registry is restated, so
/// their claim lapses); the transcript itself is gone.
pub fn delete_conversation(
	writer: Option<&spine::Writer>,
	user: &str,
	id: &str,
) -> std::io::Result<()> {
	if id.is_empty() || id.contains(['/', '\\', '.']) {
		return Err(std::io::Error::new(
			std::io::ErrorKind::InvalidInput,
			"That isn't a conversation id",
		));
	}
	let dir = user_dir(user);
	let md = dir.join(format!("{id}.md"));
	if !md.exists() {
		return Err(std::io::Error::new(
			std::io::ErrorKind::NotFound,
			"Conversation not found",
		));
	}
	// The deletion is a word for the log before it is a missing file, so a
	// replica folds the conversation away too; a box with no writer simply
	// removes its own copy. The room the tombstone takes away is read before it
	// lands: after it the fold has nobody left to ping.
	let mut members = vec![user.to_string()];
	match writer {
		Some(writer) => {
			let guard = writer.spine.wlock();
			let folded = guard.fold();
			members = folded.members_of(id, user);
			let owner = folded
				.conversations
				.get(id)
				.map_or(user, |owned| owned.user.as_str())
				.to_string();
			let counter = guard.next_counter(user);
			let op = Stamped::new(counter, Op::ConversationDeleted {
				conversation: id.to_string(),
				user: owner,
			});
			guard.try_commit((), vec![op], user, true).map_err(|e| {
				std::io::Error::other(format!("Couldn't write down the deletion: {e}"))
			})?;
			// The tombstone is the file's absence: this member's own copy first
			// — a delete that didn't take their file is an error, as it always
			// was — then every other folder the room held, where a failure is a
			// stale copy for the boot's repair, not a lie about the delete. A
			// room is more than one file (`spine::materialize_room`).
			fs::remove_file(&md)?;
			if let Err(why) = spine::materialize_room(&guard.fold(), id, &data_dir()) {
				log::warn!("couldn't take {id}'s copies away: {why}");
			}
		},
		None => {
			fs::remove_file(&md)?;
		},
	}
	crate::claims::notify_saved();
	// The deleter is the author: every member's device hears it on the socket,
	// and the pusher leaves the deleter's endpoint alone
	// (`crate::socket::ping_users` — nobody here is caught up, a delete has no
	// watermark to answer).
	crate::socket::ping_users(
		members.iter().map(String::as_str),
		"conversations",
		Some(user),
		[],
	);
	Ok(())
}

/// **Open a conversation's doors to `member` — or not at all**
/// (`docs/tavla.md` §1/§2). The one membership question every door asks, and
/// the tree the door then works on.
///
/// `None` is the 404 every door answers **and never a 403**: whether a room
/// exists is the household's business. A non-member is answered exactly like
/// a stranger, and a room that isn't theirs has nothing to open.
///
/// Two walls, one answer. The member's own copy is the one that never lies —
/// [`spine::materialize_room`] writes one per member and takes it away from a
/// member the room has let go — and the log has the last word where this box
/// writes to one, so a stale file a crash left behind is still not a key. A
/// box with no writer (tests, the CLI, a box with no identity yet) answers off
/// the file alone, which is the same wall one step down.
pub fn open_conversation(
	writer: Option<&spine::Writer>,
	member: &str,
	id: &str,
) -> Option<ConversationTree> {
	let tree = load_conversation(member, id).ok()?;
	holds_member(writer, member, id).then_some(tree)
}

/// **The membership wall without the read** — [`open_conversation`]'s second
/// half alone, for a door that already knows the file will not parse and must
/// still ask whether this member may touch it (`ends::delete_conversation`).
/// `true` when the log has no word on the conversation (a box with no writer,
/// an id it never held) or when the log holds this member; `false` only when
/// the log holds the conversation and says they are not in it. It opens no
/// file, so the read path is not bent for it.
pub fn holds_member(writer: Option<&spine::Writer>, member: &str, id: &str) -> bool {
	let Some(writer) = writer else {
		return true;
	};
	let guard = writer.spine.rlock();
	!guard
		.fold()
		.conversations
		.get(id)
		.is_some_and(|owned| !owned.holds(member))
}

/// **A file only its owner can act on**: the transcript at
/// `conversations/<member>/<id>.md` when it is there and nothing on this box
/// can read it ([`from_markdown`] refuses it). A file that is not there is
/// `false`, and a file that reads is `false`: a readable copy is governed by
/// [`open_conversation`], and this is not a way around it.
pub fn unreadable_copy(member: &str, id: &str) -> bool {
	let md = user_dir(member).join(format!("{id}.md"));
	match fs::read_to_string(&md) {
		Ok(text) => from_markdown(&text).is_none(),
		// There and not even text: unreadable too. NotFound is the one answer
		// that means the file is not there at all.
		Err(why) => why.kind() != std::io::ErrorKind::NotFound,
	}
}

/// `NotFound` means exactly that — no file under `id` — so a caller may
/// start a conversation there. A file that is there but won't parse is
/// `InvalidData`: never something to write over.
///
/// One folder, one member: a room's other copies sit in the other members'
/// folders, and a room this member was let go of has no file here to find
/// (`docs/tavla.md` §1 — the doors check membership, and this absence is the
/// second wall behind them).
///
/// The markdown file is the conversation's materialized view
/// (`conversation::spine`): the spine is the truth and this is where the
/// view is read. A pre-`family.md` `.json` beside it is not a fallback —
/// those savefiles are deleted, not read.
///
/// **The parse is kept by the bytes it was made from** ([`PARSED`]): the
/// read happens either way, and a file whose bytes are the ones already
/// parsed answers the tree those bytes parsed to, so a fetch of a drawer
/// nothing has touched re-parses nothing
/// (`docs/tavla.md` §3, and the cost of a ping that only moved a watermark:
/// `ends.rs::post_seen`). The guard is the content itself, never
/// `(size, mtime)` — see [`PARSED`]. A file that is there but will not parse
/// keeps nothing: a refusal is a refusal every time it is asked.
///
/// **A person's line carries their name** (`docs/tavla.md` §0,
/// `ConversationNode`): the doors sign the asker's message and the fold puts
/// every fact's author on its node, so a user line nobody signed is not this
/// shape — `from_markdown` refuses the file rather than guessing an owner for
/// somebody's words. The box's own words may stay unsigned: a box with no log
/// has no name to sign them with, and the role already makes an answer the
/// box's ([`super::view::speaker_name`]).
pub fn load_conversation(user: &str, id: &str) -> std::io::Result<ConversationTree> {
	let conv_dir = user_dir(user);
	let md_path = conv_dir.join(format!("{}.md", id));

	let bytes = fs::read_to_string(&md_path)?;
	// The memo, when the file's bytes are the ones it parsed — the very bytes
	// `from_markdown` would be handed below, so the very tree it would build.
	{
		let parsed = PARSED.mlock();
		if let Some((held, tree)) = parsed.get(&md_path)
			&& *held == bytes
		{
			return Ok(tree.as_ref().clone());
		}
	}
	let tree = from_markdown(&bytes).ok_or_else(|| {
		// The refusal names the line it refused ([`unreadable_reason`]), so the
		// drawer's one `warn!` (`list_conversations`) and the inventory
		// ([`survey`]) say the same thing, and both say a line an operator can
		// go and look at.
		std::io::Error::new(
			std::io::ErrorKind::InvalidData,
			format!(
				"Conversation file doesn't parse — {}",
				unreadable_reason(&bytes)
			),
		)
	})?;
	#[cfg(test)]
	PARSES.with(|parses| parses.set(parses.get() + 1));
	PARSED
		.mlock()
		.insert(md_path, (bytes, Arc::new(tree.clone())));
	Ok(tree)
}

/// **The parses this process has already paid for, by file.** `from_markdown`
/// is a function of the bytes it is handed and of nothing else, so a file
/// whose bytes are the ones held here parses to exactly the tree held beside
/// them — that is the whole guard, and it is the file's own content.
///
/// Nothing here watches a size or a clock, and nothing here is invalidated by
/// hand. `(size, mtime)` is the smaller guard and it cannot be trusted: a
/// transcript is replaced whole (`common/src/init/mod.rs::write_atomic`), two
/// saves of one chat can land the same size inside one filesystem mtime tick,
/// and the file a device would then be shown is yesterday's — a stale tree is
/// worse than the parse it saves. Nor is this box's own save the only writer
/// to watch: a save (`save_conversation`), another box's adoption
/// materialized here (`spine::materialize_room`) and a human with an editor
/// all land in these files, and a stat guard would have to trust each of them
/// to have moved the mtime into a new tick.
///
/// What stays is the read — the memo saves the parse, never the I/O. One
/// entry per path, holding the bytes it compared and the tree they parsed to;
/// a conversation whose file goes away keeps its entry until the process
/// ends (one tree, under a path nothing reads again).
static PARSED: std::sync::LazyLock<Mutex<Parses>> =
	std::sync::LazyLock::new(|| Mutex::new(HashMap::new()));

/// The map [`PARSED`] locks: one entry per file, the bytes that were read
/// beside the tree they parsed to. The pair is the point — the bytes are the
/// guard and the tree is the answer, and neither is worth holding alone.
type Parses = HashMap<PathBuf, (String, Arc<ConversationTree>)>;

// How many parses this thread has paid ([`load_conversation`]'s cache misses).
#[cfg(test)]
thread_local! {
	/// Test-only, so production pays nothing for a number nobody reads.
	static PARSES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The parses this thread has paid since [`parses_reset`]. Test-only.
#[cfg(test)]
pub fn parses_taken() -> usize { PARSES.with(std::cell::Cell::get) }

/// Forget this thread's count ([`parses_taken`]). Test-only.
#[cfg(test)]
pub fn parses_reset() { PARSES.with(|parses| parses.set(0)) }

/// Generate the "from" string from IP and user agent.
/// Format: "<ip> + <user_agent>" or just "<ip>" if no user agent.
fn generate_from(ip: &str, user_agent: Option<&str>) -> String {
	match user_agent {
		Some(ua) => format!("{} + {}", ip, ua),
		None => ip.to_string(),
	}
}

/// The metrics a conversation starts with: who it is from, first seen now.
pub fn new_metrics(ip: &str, user_agent: Option<&str>) -> ClientMetrics {
	let now = SystemTime::now()
		.duration_since(UNIX_EPOCH)
		.unwrap()
		.as_secs();
	ClientMetrics {
		from: Some(generate_from(ip, user_agent)),
		to: Some(DEFAULT_TO.to_string()),
		first_seen: now,
		last_seen: now,
		turn_count: 0,
		branch_count: 1,
		last_context: None,
		..Default::default()
	}
}

pub fn get_or_create_conversation(
	user: &str,
	ip: &str,
	initial_message: &str,
	user_agent: Option<String>,
) -> ConversationTree {
	let mut collision_counter = 0u32;

	// Generate from/to values
	let from_str = generate_from(ip, user_agent.as_deref());
	let to_str = DEFAULT_TO.to_string();

	loop {
		// Hash: from + to + initial_message + counter
		let mut hasher = Sha256::new();
		hasher.update(from_str.as_bytes());
		hasher.update(to_str.as_bytes());
		hasher.update(initial_message.as_bytes());
		hasher.update(collision_counter.to_le_bytes());
		let hash = hasher.finalize();

		// Take first 4 bytes for proquint (32 bits)
		let val = u32::from_le_bytes(hash[0..4].try_into().unwrap());
		let id = u32_to_proquint(val);

		// An id nobody has is the one to start at. One whose file won't
		// parse is taken all the same — it is somebody's conversation, and
		// the next save must not land on it — so it counts as a collision.
		let tree = match load_conversation(user, &id) {
			Ok(tree) => Some(tree),
			Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
			Err(_) => {
				collision_counter += 1;
				continue;
			},
		};
		if let Some(mut tree) = tree {
			// Match heuristic
			let mut match_found = false;

			if tree.nodes.is_empty() {
				match_found = true;
			} else {
				// Find first user message in tree
				let first_user_msg = tree
					.nodes
					.iter()
					.find(|n| n.message.role == crate::types::Role::User)
					.and_then(|n| n.message.content.as_ref());

				if let Some(content) = first_user_msg {
					if content == initial_message {
						match_found = true;
					}
				} else {
					// Tree has nodes but no user message (e.g. only system).
					// If we are starting with "default" (no user msg in request), match.
					if initial_message == "default" {
						match_found = true;
					}
				}
			}

			if match_found {
				// Update metrics
				tree.metrics.last_seen = SystemTime::now()
					.duration_since(UNIX_EPOCH)
					.unwrap()
					.as_secs();
				if tree.metrics.to.is_none() {
					tree.metrics.to = Some(to_str);
				}
				return tree;
			}

			// Collision detected
			collision_counter += 1;
		} else {
			return ConversationTree::new(id, new_metrics(ip, user_agent.as_deref()));
		}
	}
}
