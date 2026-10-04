//! **tavla's spine** — the transcripts as facts
//! (`docs/family_services.md`, "tavla — the transcripts").
//!
//! A message is a fact: `MessageAdded { conversation, user, node, parent,
//! message, at }`, carried whole with its author's counter. Head, title and
//! effort are small registers, and `ConversationDeleted` is a tombstone. The
//! fold is a function of the *set*: a transcript is the union of its
//! messages, attached by `parent` and ordered at every fork by `(counter,
//! author, op_id)`; the registers are last-writer-wins under the same order;
//! and `ConversationDeleted` is terminal — a conversation is never
//! re-created under its device-minted id, and comparing a tombstone's
//! counter against another author's would be comparing two runs that never
//! saw each other. A user's message and the box's answer are two facts from
//! two authors, ordered by the same rule — and because every node hangs off
//! its parent's key, the tree reads ask-then-answer even when the box
//! answered before the union saw the ask.
//!
//! **Node keys are content-derived.** A node's key is `node_key(parent,
//! author, counter, canonical message)` — never "count of nodes", which
//! handed two boxes the same key for two concurrent children. One fact
//! computes one key on every replica, so the union is a union of nodes and
//! not a collision.
//!
//! **The op carries its owner.** The plan's op shapes name the conversation
//! and not whose it is; the assistant's finished answer is authored by the
//! running box, so authorship cannot say who the transcript belongs to.
//! Every op therefore carries `user` — the person whose conversation it is —
//! which is what lets the fold materialize `conversations/<user>/<id>.md`
//! from any subset of the facts, an answer-only cargo included.
//!
//! **The log is the state.** redb holds the fact log and nothing else:
//! `Rows = ()`, `export` is the empty [`Folded`], and the way to ask for a
//! transcript is [`Spine::fold`] (or a fold's `Data` out of an adoption).
//! The markdown files are that fold's materialized view ([`materialize`]) —
//! rendered whole per changed conversation and written only when the bytes
//! differ, `write_atomic`, so re-materializing changes no file.
//!
//! **First boot is empty.** There is no savefile import: old `.json`
//! conversations and their markdown migration are pre-`family.md`
//! spellings, deleted not read. A box that once had files and now has an
//! empty log keeps them untouched (nothing in the fold speaks for them);
//! [`materialize_all`] is the repair entry point for a crash between an
//! adoption's log commit and its file writes.
//!
//! **A room is the special case made general** (`docs/tavla.md` §1).
//! `MembersSet` says who is in the conversation and whether the box is one of
//! them, LWW under the same order as the other registers; `Seen` is a
//! member's own watermark, the place the unread dot is computed from. A log
//! that holds no `MembersSet` reads as §1's special case — `[the owner]`,
//! box in — which is a rule of this fold, not a compat reader. Materialization
//! writes one file **per member** (`conversations/<member>/<id>.md`, the same
//! bytes), so [`crate::conversation::load_conversation`], the per-user cache
//! and the export door are all unchanged, and a member the room has let go
//! keeps no readable copy. A watermark never reaches a file: the file is
//! every member's bytes, and whose place you are at is nobody else's business.
//!
//! **Nothing here trims.** The log's front stays until cutover gates
//! `oplog_trim` (`docs/family_services.md`, checklist 7); a dataset's whole
//! history is what a late joiner's first union is built from.

use std::{
	collections::{BTreeMap, BTreeSet},
	fs,
	path::{Path, PathBuf},
	sync::{Arc, Mutex, RwLock},
};

use common::{
	federation::Doc,
	init::write_atomic,
	proquint::Proquint,
	spine::{Fact, FactKey, Fold, Schema},
	utils::{LockRecover, LockedAtomic, MutexRecover},
};
use log::info;
use redb::{ReadTransaction, WriteTransaction};
use serde::{Deserialize, Serialize};

use super::{
	markdown::to_markdown,
	tree::{ClientMetrics, ConversationNode, ConversationTree, Room},
};
use crate::types::{Message, Role};

/// tavla's spine: the generic core carrying [`TavlaSchema`].
pub type Spine = common::spine::Spine<TavlaSchema>;

/// The domain string `node_key` hashes under, so a node's key can never be
/// confused with another content-derived id in the tree.
const NODE_DOMAIN: &[u8] = b"talebox-tavla-node-v1";

/// **A node's key, derived from what makes it that node** — its parent, its
/// author, the author's ordinal for the fact, and the message itself.
///
/// Derivation is what makes a union a union: two boxes that mint a child
/// under one parent independently compute two different keys, and two
/// replicas handed the same fact compute the same one. [`blake3`] over a
/// domain-framed tuple, spelled as a proquint — 64 bits, because a family's
/// worth of nodes must not collide the way 16 bits would.
///
/// **Derived once, then kept.** A drop moves a node — and the tail under it —
/// to another parent without re-deriving anything ([`ConversationTree::drop_message`],
/// `Op::MessageDropped`): the key is identity from the moment it is minted,
/// and a device keys its log, its read marks and its notices by it.
///
/// **Kept only while the fold holds it.** The markdown line stores `timestamp
/// key author` and never the `counter` hashed here, so a box that still has
/// the conversation in its log re-derives the same key, while one that lost
/// the log — the file alone, then a writer — re-mints the whole history on its
/// next save, and the keys need not come back the same. Stable across a save
/// and load, not across a spine loss.
pub fn node_key(
	parent: Option<&str>,
	author: &str,
	counter: u64,
	message: &Message,
) -> String {
	let mut h = blake3::Hasher::new();
	h.update(NODE_DOMAIN);
	h.update(parent.unwrap_or("").as_bytes());
	h.update(&[0]);
	h.update(author.as_bytes());
	h.update(&[0]);
	h.update(&counter.to_le_bytes());
	h.update(&[0]);
	h.update(&serde_json::to_vec(message).expect("a message is JSON"));
	let hash = h.finalize();
	let mut head = [0u8; 8];
	head.copy_from_slice(&hash.as_bytes()[..8]);
	Proquint::from(u64::from_le_bytes(head)).to_quint()
}

/// **tavla's fact vocabulary** (`docs/family_services.md`, tavla): the
/// messages, the drops that move a read, the registers, and the tombstone.
#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Op {
	/// One tree node, carried whole: the conversation it belongs to, its
	/// owner, its content-derived key, the parent it hangs off (`None` for a
	/// root), the message, and the payload time the node was said at.
	MessageAdded {
		conversation: String,
		/// The person whose transcript this is — the op's owner, never
		/// [`Fact::author`]: the assistant's answer is the box's.
		user: String,
		/// [`node_key`] of this message, computed by its writer.
		node: String,
		#[serde(default, skip_serializing_if = "Option::is_none")]
		parent: Option<String>,
		message: Message,
		/// Seconds since the epoch, from the writer's clock — payload, never
		/// a merge key across authors.
		at: u64,
	},
	/// **A message taken out of the read** (`docs/tavla.md` §2/§4): a person's
	/// own line with what it brought, or a whole answer run. The nodes stay in
	/// the log — a fact is never taken back — and the read moves: the tail that
	/// followed the span hangs where the span began, **under the keys it
	/// already had**, and the head names the tail's end (or where the span
	/// began, when it ran to the end).
	///
	/// The shape is carried rather than re-derived from `node`: the fold must
	/// not guess a span from a head the log may have moved past, and a device
	/// keys its log, its read marks and its notices by these keys — a replay
	/// that minted fresh ones would re-mount every message after the dropped
	/// one, which reads as a re-send. `head` is what the door read afterwards;
	/// the fold keeps its own head where that was outside the span (a message
	/// that landed after the tail follows the move and is newer).
	MessageDropped {
		conversation: String,
		/// The conversation's owner, the convention the registers keep.
		user: String,
		/// [`node_key`] of the dropped span's first node.
		node: String,
		/// The node the tail hangs under: the node before the span, `None`
		/// when the span began the conversation.
		#[serde(default, skip_serializing_if = "Option::is_none")]
		parent: Option<String>,
		/// The keys that followed the span on the head path, in order.
		#[serde(default, skip_serializing_if = "Vec::is_empty")]
		tail: Vec<String>,
		/// Where the conversation reads afterwards.
		#[serde(default, skip_serializing_if = "Option::is_none")]
		head: Option<String>,
	},
	/// Where the conversation reads. `None` empties the visible path without
	/// touching the nodes (what dropping the last message looks like).
	HeadMoved {
		conversation: String,
		user: String,
		#[serde(default, skip_serializing_if = "Option::is_none")]
		head: Option<String>,
	},
	/// The name the user gave the conversation; `None` clears it back to the
	/// derived first question.
	TitleSet {
		conversation: String,
		user: String,
		#[serde(default, skip_serializing_if = "Option::is_none")]
		title: Option<String>,
	},
	/// The reasoning effort this conversation runs at, and the effort its
	/// last turn actually used — two fields because the gap between them is
	/// the "next reply re-reads the whole chat" warning.
	EffortSet {
		conversation: String,
		user: String,
		#[serde(default, skip_serializing_if = "Option::is_none")]
		effort: Option<String>,
		#[serde(default, skip_serializing_if = "Option::is_none")]
		used: Option<String>,
	},
	/// The tombstone: the conversation is gone, and stays gone — the id is
	/// device-minted and never reused.
	ConversationDeleted { conversation: String, user: String },
	/// **The room's people** (`docs/tavla.md` §1): who the conversation is
	/// with, and whether the box is one of them. A register like head, title
	/// and effort — last writer wins under the canonical order — and any
	/// member may write it.
	MembersSet {
		conversation: String,
		/// The conversation's owner, the convention every other op keeps —
		/// never the member who wrote this set.
		user: String,
		/// Who is in the room. The fold writes the canonical order (sorted, no
		/// duplicates) and the file does too, so two replicas render one list
		/// however a door spelled it.
		members: Vec<String>,
		/// Whether the box is in it. In a room it answers when named
		/// (`docs/tavla.md` §0); in a one-to-one it answers every message.
		assistant: bool,
	},
	/// **The member's own watermark**: the last node they have seen
	/// (`docs/tavla.md` §5), which is what the unread dot is computed from.
	///
	/// `user` here is the **member**, not the conversation's owner — the one
	/// op whose `user` is not the owner's, because a watermark is nobody
	/// else's business. Only that member writes it, the fact's author is the
	/// same name, and the fold keys watermarks by it instead of reading it as
	/// the transcript's placement. It never reaches a file.
	Seen {
		conversation: String,
		user: String,
		/// [`ConversationNode::key`] of the last node that member saw.
		node: String,
	},
}

impl Op {
	/// The conversation this op is about.
	pub fn conversation(&self) -> &str {
		match self {
			Op::MessageAdded { conversation, .. }
			| Op::MessageDropped { conversation, .. }
			| Op::HeadMoved { conversation, .. }
			| Op::TitleSet { conversation, .. }
			| Op::EffortSet { conversation, .. }
			| Op::MembersSet { conversation, .. }
			| Op::Seen { conversation, .. }
			| Op::ConversationDeleted { conversation, .. } => conversation,
		}
	}

	/// The person whose transcript this op is about — except for [`Op::Seen`],
	/// whose `user` is the member the watermark belongs to (§1).
	pub fn user(&self) -> &str {
		match self {
			Op::MessageAdded { user, .. }
			| Op::MessageDropped { user, .. }
			| Op::HeadMoved { user, .. }
			| Op::TitleSet { user, .. }
			| Op::EffortSet { user, .. }
			| Op::MembersSet { user, .. }
			| Op::Seen { user, .. }
			| Op::ConversationDeleted { user, .. } => user,
		}
	}
}

/// **One fact's counter, beside its body**, as auth's and zarci's `Stamped`
/// are. The merge orders every fork by `(counter, author, op_id)`, and the
/// counter is the author's own ordinal — never a wall clock and never an
/// arrival order. A box derives its next counter from every fact of that
/// author its log already holds ([`common::spine::Spine::next_counter`]), so
/// a write made after seeing a peer's fact sorts after it.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Stamped {
	/// The author's ordinal for this fact.
	pub counter: u64,
	#[serde(flatten)]
	pub op: Op,
}

impl Stamped {
	pub fn new(counter: u64, op: Op) -> Self { Self { counter, op } }
}

/// One conversation as the fold holds it: whose it is, its room, and the
/// tree.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Owned {
	/// The person whose transcript this is — the first word's `user`, so
	/// every replica places the file in the same folder.
	pub user: String,
	pub tree: ConversationTree,
	/// **The room** (§1): who is in it and whether the box is. Resolved — a
	/// log that holds no `MembersSet` reads as the special case, [`Owned.user`]
	/// alone with the box in it.
	pub room: Room,
	/// Every name this transcript has ever been written under: the owner, and
	/// every name a `MembersSet` ever held. Where a copy for this room can be,
	/// because [`materialize`] writes one per member — which is also how a
	/// member the room has let go loses theirs.
	pub folders: BTreeSet<String>,
	/// Each member's watermark: the last node they have seen ([`Op::Seen`]).
	/// Kept here, never in a file — the file is every member's bytes, and
	/// whose place you are at is nobody else's business (§5). A member's own
	/// view reads it through [`Owned::seen_of`].
	pub seen: BTreeMap<String, String>,
}

impl Owned {
	/// Is `user` in this room?
	pub fn holds(&self, user: &str) -> bool { self.room.members.contains(user) }

	/// `user`'s watermark: the node they last saw, when they have one. `None`
	/// means they have seen nothing here, which the dot reads as unread.
	pub fn seen_of(&self, user: &str) -> Option<&str> {
		self.seen.get(user).map(String::as_str)
	}
}

/// Everything the log folds to: `conversation id → owned tree`. A tombstoned
/// conversation is absent, which is what "deleted" means to every reader.
#[derive(Default, Clone, Debug, Serialize, Deserialize)]
pub struct Folded {
	pub conversations: BTreeMap<String, Owned>,
}

impl Folded {
	pub fn get(&self, id: &str) -> Option<&ConversationTree> {
		self.conversations.get(id).map(|owned| &owned.tree)
	}

	/// **Who hears about this conversation** (`docs/tavla.md` §2/§6): the room's
	/// people, in the canonical order — every durable change pings them all.
	/// `fallback` alone when the log does not hold it, which is the shape of a
	/// box with no writer and of a conversation that only ever had files.
	pub fn members_of(&self, id: &str, fallback: &str) -> Vec<String> {
		match self.conversations.get(id) {
			Some(owned) => owned.room.members.iter().cloned().collect(),
			None => vec![fallback.to_string()],
		}
	}
}

/// tavla's [`Schema`]: the log is the state, so there are no state tables
/// and no savefile. `import`'s only real effect is the initialized marker;
/// `export` is deliberately empty — a reader asks [`Spine::fold`], never the
/// rows, because there are none.
pub struct TavlaSchema;

impl Schema for TavlaSchema {
	const SERVICE: &'static str = "tavla";
	type Data = Folded;
	type Op = Stamped;
	/// Nothing to write into redb — [`materialize`] owns the files.
	type Rows = ();

	fn rows_empty(_rows: &()) -> bool { true }

	fn apply_rows(_txn: &WriteTransaction, _rows: &()) -> Result<(), String> { Ok(()) }

	fn import(_txn: &WriteTransaction, _data: &Folded) -> Result<(), String> { Ok(()) }

	fn export(_txn: &ReadTransaction) -> Result<Folded, String> { Ok(Folded::default()) }

	fn tables() -> &'static [&'static str] { &[] }

	fn table_len(_txn: &ReadTransaction, name: &str) -> Result<u64, String> {
		Err(format!("tavla's spine has no table named '{name}'"))
	}

	fn cat(_txn: &ReadTransaction, _id: &str) -> Result<Option<serde_json::Value>, String> {
		Ok(None)
	}
}

impl Fold for TavlaSchema {
	/// The fact's stable name under its author: its canonical bytes hashed,
	/// auth's and zarci's spelling. `(author, op_id)` is the whole identity,
	/// so a re-delivery appends nothing.
	fn op_id(op: &Stamped) -> String {
		blake3::hash(&serde_json::to_vec(op).expect("a tavla op is JSON"))
			.to_hex()
			.to_string()
	}

	fn fold(facts: &[Fact<Stamped>]) -> Folded { fold_conversations(facts) }
}

/// One fact's place in the order two replicas fold in: its counter, its
/// author, and its id — the doc's `(counter, author)` with the id as the
/// final tie-break (two boxes can mint the same counter for one author).
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Order {
	counter: u64,
	author: String,
	op: String,
}

fn order(fact: &Fact<Stamped>) -> Order {
	Order {
		counter: fact.op.counter,
		author: fact.author.clone(),
		op: TavlaSchema::op_id(&fact.op),
	}
}

/// **The fold itself**: a set of facts to the conversations they build.
///
/// Facts are deduped by `(author, op_id)` and grouped by conversation, each
/// group sorted by [`Order`]. A conversation any tombstone names is absent —
/// deletion is terminal, because the id is device-minted and never reused.
/// Otherwise its owner is the earliest word's `user`; messages become nodes
/// in that order and re-attach by key; the registers are applied in the same
/// order, so the last word wins — including the room, and each member's
/// watermark. `seq` — the view counter a device compares — is the number of
/// facts the conversation holds, recomputed here and never a fact;
/// `first_seen`/`last_seen`/`turn_count` derive from the message payload
/// times.
pub fn fold_conversations(facts: &[Fact<Stamped>]) -> Folded {
	// A fact is its `(author, op_id)`. The spine hands a deduped slice, but
	// the fold's contract is the set — a caller may hand it a torn cargo.
	let mut seen: BTreeSet<(String, String)> = BTreeSet::new();
	let mut unique: Vec<&Fact<Stamped>> = Vec::new();
	for fact in facts {
		let id = TavlaSchema::op_id(&fact.op);
		if seen.insert((fact.author.clone(), id)) {
			unique.push(fact);
		}
	}

	let mut by_conversation: BTreeMap<&str, Vec<&Fact<Stamped>>> = BTreeMap::new();
	for fact in &unique {
		by_conversation
			.entry(fact.op.op.conversation())
			.or_default()
			.push(fact);
	}

	let mut folded = Folded::default();
	for (id, mut group) in by_conversation {
		// Cached: `order` hashes the op, and a comparison-driven key would
		// hash every fact many times over.
		group.sort_by_cached_key(|fact| order(fact));

		// A tombstone is terminal: the id is device-minted and never reused,
		// and a counter from one author cannot speak for another's run.
		if group
			.iter()
			.any(|fact| matches!(fact.op.op, Op::ConversationDeleted { .. }))
		{
			continue;
		}

		let owned = owned_from(&group);
		folded.conversations.insert(id.to_string(), owned);
	}
	folded
}

/// The node a read ends at while the fold walks its facts: the head register
/// when it names a node, else the newest leaf — the same answer
/// [`ConversationTree::head_idx`] gives once the tree is whole.
fn read_at(
	nodes: &[ConversationNode],
	head: Option<&str>,
	index: &BTreeMap<&str, usize>,
) -> Option<usize> {
	head.and_then(|key| index.get(key).copied()).or_else(|| {
		let mut curr = nodes
			.iter()
			.filter(|node| node.parent_id.is_none())
			.map(|node| node.id)
			.max()?;
		while let Some(&next) = nodes[curr].children.iter().max() {
			curr = next;
		}
		Some(curr)
	})
}

/// Is `start` on the way up from `at` (itself included)?
fn on_the_way(nodes: &[ConversationNode], at: Option<usize>, start: usize) -> bool {
	let mut curr = at;
	while let Some(idx) = curr {
		if idx == start {
			return true;
		}
		curr = nodes[idx].parent_id;
	}
	false
}

/// One conversation's ordered facts to its room and tree: nodes attached by
/// parent key, metrics and watermarks derived from the same set.
fn owned_from(group: &[&Fact<Stamped>]) -> Owned {
	// Pass one: every message becomes a node, first word wins a duplicate
	// key. Pass two attaches parents — a parent may sort after its child, so
	// the whole key table has to exist before anything is linked.
	let mut index_by_key: BTreeMap<&str, usize> = BTreeMap::new();
	let mut links: Vec<Option<&str>> = Vec::new();
	let mut nodes: Vec<ConversationNode> = Vec::new();
	for fact in group {
		let Op::MessageAdded {
			node,
			parent,
			message,
			at,
			..
		} = &fact.op.op
		else {
			continue;
		};
		if index_by_key.contains_key(node.as_str()) {
			continue;
		}
		index_by_key.insert(node.as_str(), nodes.len());
		links.push(parent.as_deref());
		nodes.push(ConversationNode {
			id: nodes.len(),
			key: node.clone(),
			parent_id: None,
			children: Vec::new(),
			// **The fact's author is who said it** (`docs/tavla.md` §0): a
			// person's username, or the box that answered. The fact is where
			// authorship lives; the node carries it from here so a view and a
			// file read who spoke without walking the log.
			author: fact.author.clone(),
			message: message.clone(),
			timestamp: *at,
		});
	}
	// **The drops**, before the parents are hung: a drop moves a tail the
	// nodes already have — same keys, new place. Applied in the same order
	// as the registers, so the last word moves the read. The moved tail is
	// remembered so it can stand in front of the span in the file, the way
	// the live tree wrote it: the main line is the read, and the dropped
	// thread is the branch it became.
	let mut moved: Vec<(Option<&str>, &str)> = Vec::new();
	for fact in group {
		if let Op::MessageDropped {
			node, parent, tail, ..
		} = &fact.op.op
		{
			// **A key the log does not hold is a loud miss, never a quiet
			// no-op**: a drop whose keys are stale would leave the span on
			// the read and the tail where it was, and the read it moved
			// would silently come back.
			for key in std::iter::once(node.as_str())
				.chain(parent.as_deref())
				.chain(tail.iter().map(String::as_str))
			{
				if !index_by_key.contains_key(key) {
					log::warn!(
						"conversation {}: a drop names a key the log does not hold: {key}",
						fact.op.op.conversation()
					);
				}
			}
			for (i, key) in tail.iter().enumerate() {
				if let Some(&idx) = index_by_key.get(key.as_str()) {
					links[idx] = match i {
						0 => parent.as_deref(),
						_ => Some(tail[i - 1].as_str()),
					};
				}
			}
			if let Some(first) = tail.first() {
				moved.push((parent.as_deref(), first.as_str()));
			}
		}
	}
	for (idx, parent) in links.iter().enumerate() {
		if let Some(parent) = parent
			&& let Some(&pid) = index_by_key.get(parent)
		{
			nodes[idx].parent_id = Some(pid);
			nodes[pid].children.push(idx);
		}
	}
	for (parent, first) in moved {
		if let (Some(parent), Some(first)) = (
			parent.and_then(|key| index_by_key.get(key).copied()),
			index_by_key.get(first).copied(),
		) {
			nodes[parent].children.retain(|&child| child != first);
			nodes[parent].children.insert(0, first);
		}
	}

	// **The owner is the first *word*'s name** ([`Owned::user`]): the earliest
	// message, by its own stamp — the same word `metrics.first_seen` names, and
	// the name every replica places the file by. Never the earliest *fact*: the
	// merge order sorts by `counter`, which is each author's own ordinal, so the
	// first fact can be any member's [`Op::Seen`] — whose `user` is that member
	// ([`Op::user`]) — and the pen would pass to whoever's counter runs lowest.
	// That name then writes the registers ([`commit`]), under a counter below
	// the ones the owner has already written, and loses the fold's
	// last-writer-wins for good: the head stops moving and every message after
	// it lands as a branch of the one it stopped at (the human's live bug,
	// `c=bobuj_rujos`).
	let user = group
		.iter()
		.filter_map(|fact| match &fact.op.op {
			Op::MessageAdded { user, at, .. } => Some((*at, user)),
			_ => None,
		})
		.min_by_key(|(at, _)| *at)
		.map(|(_, user)| user.clone())
		// A conversation with no word at all is nobody's (nothing births it
		// without a message); the earliest fact is the last honest answer.
		.unwrap_or_else(|| group[0].op.op.user().to_string());

	// The registers, in the same order, so the last word is the one held.
	// The room's names are gathered over the whole group, not just the last
	// word: where a file for this conversation can be is a fact about its
	// history, and a member who left is exactly the name the last word
	// leaves out.
	let mut folders: BTreeSet<String> = BTreeSet::from([user.clone()]);
	let mut seen: BTreeMap<String, String> = BTreeMap::new();
	let mut metrics = ClientMetrics {
		first_seen: u64::MAX,
		last_seen: 0,
		turn_count: nodes
			.iter()
			.filter(|node| node.message.role == Role::User)
			.count() as u32,
		branch_count: if nodes.is_empty() {
			0
		} else {
			nodes.iter().filter(|node| node.children.is_empty()).count() as u32
		},
		seq: group.len() as u64,
		..Default::default()
	};
	if nodes.is_empty() {
		metrics.first_seen = 0;
	}
	for fact in group {
		match &fact.op.op {
			Op::MessageAdded { at, .. } => {
				metrics.first_seen = metrics.first_seen.min(*at);
				metrics.last_seen = metrics.last_seen.max(*at);
			},
			Op::MessageDropped { node, head, .. } => {
				// **The drop's read stands only where the log's own read was
				// inside the span it took out** — `node` still on the way up
				// from the head after the move. A message that landed after the
				// span follows the tail's move (its parent is in it) and is
				// newer; moving the read back to the tail's end would bury it
				// (`docs/tavla.md` §4: the head register always names the
				// newest message).
				let span = index_by_key.get(node.as_str()).copied();
				let here = read_at(&nodes, metrics.head.as_deref(), &index_by_key);
				if span.is_some_and(|span| on_the_way(&nodes, here, span)) {
					metrics.head = head.clone();
				}
			},
			Op::HeadMoved { head, .. } => metrics.head = head.clone(),
			Op::TitleSet { title, .. } => metrics.title = title.clone(),
			Op::EffortSet { effort, used, .. } => {
				metrics.effort = effort.clone();
				metrics.effort_used = used.clone();
			},
			Op::MembersSet {
				members, assistant, ..
			} => {
				metrics.members = Some(Room::canonical(members).into_iter().collect());
				metrics.assistant = Some(*assistant);
				folders.extend(members.iter().cloned());
			},
			// The member's own place: the last word under the order wins, so a
			// re-delivery and a late one both fold to the same mark.
			Op::Seen { node, .. } => {
				seen.insert(fact.op.op.user().to_string(), node.clone());
			},
			Op::ConversationDeleted { .. } => {},
		}
	}

	Owned {
		room: metrics.room(&user),
		tree: ConversationTree {
			id: group[0].op.op.conversation().to_string(),
			metrics,
			nodes,
			dropped: Vec::new(),
		},
		user,
		folders,
		seen,
	}
}

/// Where a conversation's materialized file lives: `dir` is the data folder
/// (`config::data_dir`), and the file is `conversations/<user>/<id>.md` —
/// the layout the service has always read.
pub fn conversation_path(dir: &Path, user: &str, id: &str) -> PathBuf {
	dir
		.join("conversations")
		.join(user)
		.join(format!("{id}.md"))
}

/// Is `s` a path component? Ids and usernames arrive off a wire inside
/// facts, and a separator or a `.` is a path traversal with better manners.
pub(crate) fn path_component(s: &str) -> bool {
	!s.is_empty() && !s.contains(['/', '\\', '.'])
}

/// **Materialize the fold's affected conversations to their markdown
/// files** — one pass, changed files only.
///
/// `fresh` is the batch an adoption just landed; the conversations it names
/// are what changed. Each one is rendered whole and written into every
/// member's folder — §1's placement, the same bytes for everyone — and only
/// where the bytes differ from the file's, so a re-delivery (which lands
/// nothing, and therefore never reaches here) and a repair pass are both
/// no-ops. A conversation the fold no longer holds is deleted: the tombstone
/// became this file's absence, in every folder it could be in. Answers how
/// many files changed.
///
/// The log is the truth and the file is its view: a failure here is an
/// error the caller may log, not a reason to unland the facts — a re-fold
/// re-materializes.
pub fn materialize(
	fresh: &[Fact<Stamped>],
	folded: &Folded,
	dir: &Path,
) -> Result<usize, String> {
	let affected: BTreeSet<&str> =
		fresh.iter().map(|fact| fact.op.op.conversation()).collect();
	let mut changed = 0;
	for id in affected {
		changed += materialize_room(folded, id, dir)?;
	}
	Ok(changed)
}

/// **One conversation's files, from the fold** — the room's own half of
/// [`materialize`], so a local save can land a whole room on this box
/// without waiting for an adoption (`crate::conversation::save_conversation`).
/// Answers how many files changed.
pub fn materialize_room(folded: &Folded, id: &str, dir: &Path) -> Result<usize, String> {
	if !path_component(id) {
		return Err(format!(
			"'{id}' isn't a conversation id a file can be named."
		));
	}
	match folded.conversations.get(id) {
		Some(owned) => write_room(owned, dir),
		None => remove_everywhere(id, dir),
	}
}

/// One room's files: the fold's bytes in every member's folder, and no copy
/// left in the folder of a name the room has let go. A stale readable
/// transcript in a member's folder is a leak every door would have to
/// remember to plug, so the fold does not leave one — the same absence a
/// tombstone is (§1).
fn write_room(owned: &Owned, dir: &Path) -> Result<usize, String> {
	for user in owned.room.members.iter().chain(owned.folders.iter()) {
		if !path_component(user) {
			return Err(format!(
				"'{user}' isn't a username a transcript can live under."
			));
		}
	}
	let markdown = to_markdown(&owned.tree)?;
	let mut changed = 0;
	for user in &owned.room.members {
		let path = conversation_path(dir, user, &owned.tree.id);
		if fs::read_to_string(&path).ok().as_deref() == Some(markdown.as_str()) {
			continue;
		}
		if let Some(parent) = path.parent() {
			fs::create_dir_all(parent).map_err(|e| format!("Couldn't make {parent:?}: {e}"))?;
		}
		write_atomic(&path, markdown.as_bytes())
			.map_err(|e| format!("Couldn't write {path:?}: {e}"))?;
		changed += 1;
	}
	for user in owned.folders.difference(&owned.room.members) {
		let path = conversation_path(dir, user, &owned.tree.id);
		match fs::remove_file(&path) {
			Ok(()) => changed += 1,
			Err(e) if e.kind() == std::io::ErrorKind::NotFound => {},
			Err(e) => return Err(format!("Couldn't remove {path:?}: {e}")),
		}
	}
	Ok(changed)
}

/// **A tombstone's files**: the id is gone, so no copy may be left in any
/// folder. The fold no longer holds the conversation, so no member list says
/// where its copies are — and the id is device-minted and never reused, so
/// nothing else's file can be wearing it (`docs/family_services.md`, tavla).
fn remove_everywhere(id: &str, dir: &Path) -> Result<usize, String> {
	let Ok(users) = fs::read_dir(dir.join("conversations")) else {
		return Ok(0);
	};
	let mut changed = 0;
	for user in users.flatten() {
		let path = user.path().join(format!("{id}.md"));
		match fs::remove_file(&path) {
			Ok(()) => changed += 1,
			Err(e) if e.kind() == std::io::ErrorKind::NotFound => {},
			Err(e) => return Err(format!("Couldn't remove {path:?}: {e}")),
		}
	}
	Ok(changed)
}

/// **The repair entry point**: every conversation the fold holds, written
/// only where the file differs. What a boot runs to heal a crash between an
/// adoption's log commit and its file writes. It never deletes a file no fact
/// speaks for — a pre-spine conversation survives exactly as it stands, which
/// is also what first boot empty means — but a copy the room itself has let
/// go (a member who left) goes as part of the repair.
pub fn materialize_all(folded: &Folded, dir: &Path) -> Result<usize, String> {
	let mut changed = 0;
	for id in folded.conversations.keys() {
		changed += materialize_room(folded, id, dir)?;
	}
	Ok(changed)
}

/// Where tavla's spine lives: [`common::home::spine`] —
/// `<home>/tavla.spine.redb`, flat in the home, **not** inside
/// [`crate::config::data_dir`] with the `conversations/` tree it
/// materializes. The markdown is a human's to read and edit; the spine is
/// the fold's truth, and the two are separate names for that reason.
pub fn path() -> PathBuf { common::home::spine("tavla") }

/// **The box's local writer**: the spine every save commits through, and
/// the name its answers are authored under. Built by the boot that opens
/// the spine, and only when the box has a node key — a keyless spine is the
/// tests' shape, and a box with no identity cannot author the assistant's
/// half of a transcript.
///
/// A handle, not a process global: it rides the service's typed state
/// ([`crate::serve::AppState`]) and is passed to every save, so a test can
/// install its own writer by building state. The spine is the *same* handle
/// the union relay holds, so a save and an adoption can never interleave
/// their fold-and-write.
#[derive(Clone)]
pub struct Writer {
	/// The lock the save and the relay both take.
	pub spine: LockedAtomic<Arc<Spine>>,
	/// What [`commit`] authors the assistant's nodes under
	/// ([`Doc::node_name`] of the key that signs its facts).
	pub box_name: String,
	/// **The fold a fetch reads, kept between fetches** ([`Writer::folded`]):
	/// the whole log's last fold and the log version it was taken at. Shared
	/// by every clone of this writer, so a device's connection — and the next
	/// device's — reads the fold the box already took.
	fold: Arc<FoldMemo>,
}

/// **A fold of the whole log, held beside the version of the log it was taken
/// at** — what [`Writer::folded`] answers a fetch with while the log stands
/// still.
///
/// The fold is a *pure* function of the facts (`Fold::fold` reads no clock and
/// no arrival order), so a held fold taken at the log's current version is
/// exactly the fold a fresh one would produce — the memo changes the cost of a
/// fetch, never its answer.
///
/// **The stamp is `oplog_end`** (`common/src/spine/facts.rs::oplog_end`) — the
/// seq the log's next entry would take, the in-memory mirror of `K_NEXT_SEQ`.
/// (One handle per log: the box opens tavla's spine once, at [`boot`], and
/// hands that one handle to the writer and the union relay — so the mirror is
/// the log's own end and not one reader's idea of it.) It is exactly "the log
/// changed", from both sides:
///
/// - **the log cannot change without it.** Every append raises it in the call
///   that writes the entries (`common/src/spine/mod.rs::try_commit`,
///   `common/src/spine/facts.rs::apply_facts` and
///   `facts.rs::union_facts_with` through
///   `facts.rs::append_facts_txn`), and nothing else in the spine ever writes
///   it. Nothing here removes an entry either: this schema has no
///   `Fold::fold_over`, so the seal lane installs no checkpoint base and the
///   trim gate's cap is zero — the module doc's "Nothing here trims". The log
///   only grows.
/// - **it cannot rise without the log changing.** A re-appended duplicate
///   (`try_commit` writes what it is handed and does not dedupe) raises the
///   stamp while folding to the same state: a refold, never a stale answer —
///   the safe direction for a cache.
///
/// `try_commit` raises it just *before* its transaction lands, so the stamp
/// alone is not enough: [`Writer::folded`] reads the stamp and folds under
/// **one** read lock, and every writer of this box's log holds the box's own
/// write lock across its whole commit — `manager::save_conversation`,
/// `spine::mark_seen`, `manager::delete_conversation`, and the relay's
/// adoption (`relay.rs::absorb_facts`) — so a fetch can never read a raised
/// stamp beside the log it was folded from.
#[derive(Default)]
struct FoldMemo {
	/// The fold last taken, and the log's end when it was: a stamp that is not
	/// the log's now is not an answer, it is a stale one.
	held: Mutex<Option<(u64, Arc<Folded>)>>,
}

impl FoldMemo {
	/// The held fold, when it was taken at exactly this log version.
	fn at(&self, stamp: u64) -> Option<Arc<Folded>> {
		match self.held.mlock().as_ref() {
			Some((at, folded)) if *at == stamp => Some(folded.clone()),
			_ => None,
		}
	}

	/// Keep `folded` as the fold of the log at `stamp`, replacing whatever was
	/// held — one fold per log version is all a fetch can ask for.
	fn keep(&self, stamp: u64, folded: &Arc<Folded>) {
		*self.held.mlock() = Some((stamp, folded.clone()));
	}
}

impl Writer {
	/// The box's writer over `spine`, authoring as `box_name`.
	pub fn new(spine: LockedAtomic<Arc<Spine>>, box_name: String) -> Self {
		Self {
			spine,
			box_name,
			fold: Arc::new(FoldMemo::default()),
		}
	}

	/// **The fold a sidebar fetch reads** (`socket.rs::dispatch`), taken once
	/// per version of the log and answered from the memo while the log stands
	/// still.
	///
	/// The stamp and the fold are taken under one read lock, which is what
	/// makes the pair honest (see `FoldMemo`: every writer holds the write lock
	/// across its commit), and it is the lock a fetch already took — hit or
	/// miss, one per fetch, exactly as before. A miss folds under it and keeps
	/// the answer; a hit returns the same `Arc` the last fetch read.
	pub fn folded(&self) -> Arc<Folded> {
		let guard = self.spine.rlock();
		let stamp = guard.oplog_end();
		if let Some(held) = self.fold.at(stamp) {
			return held;
		}
		let folded = Arc::new(guard.fold());
		self.fold.keep(stamp, &folded);
		#[cfg(test)]
		FOLDS.with(|folds| folds.set(folds.get() + 1));
		folded
	}
}

// How many folds this thread's [`Writer::folded`] calls have taken — the
// witness a cell pins the saving by: two fetches with no commit between them
// take one.
#[cfg(test)]
thread_local! {
	/// Test-only, so production pays nothing for a number nobody reads.
	static FOLDS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The folds taken through [`Writer::folded`] on this thread since
/// [`folds_reset`]. Test-only.
#[cfg(test)]
pub fn folds_taken() -> usize { FOLDS.with(std::cell::Cell::get) }

/// Forget this thread's count ([`folds_taken`]). Test-only.
#[cfg(test)]
pub fn folds_reset() { FOLDS.with(|folds| folds.set(0)) }

/// **Where a save's new nodes hang** (`docs/tavla.md` §4): under the newest
/// node the log holds, brought into the live tree if the tree is behind it.
///
/// A tree is loaded at a door and saved later — a turn holds its own for
/// minutes — so a message can land in the log in between. Attaching the new
/// tail to the tree's own head would put that message on a branch and move
/// the head register back off it; attaching it here instead keeps the room
/// linear: the answer (or the message) lands *after* the newer message, and
/// the head register then names it. Nothing is ever buried.
///
/// Answers the live index the new tail was hung under, or `None` when the
/// tree was already where the log is — every save whose conversation nobody
/// else has written to.
fn attach_under(
	live: &mut ConversationTree,
	held: &ConversationTree,
	known: &BTreeSet<String>,
) -> Option<usize> {
	// The tree's own new tail: the first node the log does not hold. Nothing
	// new means nothing to attach — a save that only moves registers touches
	// no node.
	let tail = live
		.nodes
		.iter()
		.position(|node| !known.contains(&node.key))?;
	let parent = live.nodes[tail].parent_id?;
	let head = held.head_idx()?;
	let held_head = &held.nodes[head].key;
	if &live.nodes[parent].key == held_head {
		return None;
	}
	// A head the tree already leads past is not a newer message: it is the
	// tree's own last write, and this save is the one moving the head onto the
	// tail. (A tail re-rooted by a drop keeps its new root either way.)
	if let Some(idx) = live.node_by_key(held_head)
		&& ancestor(live, idx, parent)
	{
		return None;
	}
	let anchor = bring_in(live, held, head)?;
	live.nodes[parent].children.retain(|&child| child != tail);
	live.nodes[anchor].children.push(tail);
	live.nodes[tail].parent_id = Some(anchor);
	Some(anchor)
}

/// Is `ancestor` on the way up from `node` (itself included)?
fn ancestor(tree: &ConversationTree, ancestor: usize, node: usize) -> bool {
	let mut curr = Some(node);
	while let Some(idx) = curr {
		if idx == ancestor {
			return true;
		}
		curr = tree.nodes[idx].parent_id;
	}
	false
}

/// The held head's path, appended to `live` wherever it is missing — the
/// newer messages' side of [`attach_under`]. Every node keeps the key the log
/// gave it: the key is what a fact and a file agree on. Answers the live index
/// of the held head, or `None` when the path cannot be hung (a parent the live
/// tree never held — a torn load, and not a tree to attach anything to).
fn bring_in(
	live: &mut ConversationTree,
	held: &ConversationTree,
	head: usize,
) -> Option<usize> {
	let mut last = None;
	for idx in held.path_to(head) {
		let node = &held.nodes[idx];
		if let Some(mine) = live.node_by_key(&node.key) {
			last = Some(mine);
			continue;
		}
		let parent = match node.parent_id {
			Some(p) => Some(live.node_by_key(&held.nodes[p].key)?),
			None => None,
		};
		let mine = live.nodes.len();
		live.nodes.push(ConversationNode {
			id: mine,
			key: node.key.clone(),
			parent_id: parent,
			children: Vec::new(),
			author: node.author.clone(),
			message: node.message.clone(),
			timestamp: node.timestamp,
		});
		if let Some(p) = parent {
			live.nodes[p].children.push(mine);
		}
		last = Some(mine);
	}
	last
}

/// **A person's message the finished turn never saw** (`docs/tavla.md` §4):
/// one that landed above the prompt's anchor while the box was answering.
#[derive(Clone, Debug)]
pub struct Unseen {
	/// The node the message landed at.
	pub node: String,
	/// Who said it — the node's author, which the fold takes off the fact.
	pub member: String,
	/// What they said.
	pub message: Message,
}

/// **Who is waiting to be answered**: the room, and every person's message
/// above `anchor` on the head path, newest first — the chain rule's whole
/// question (`docs/tavla.md` §4, "a mention is never dropped").
///
/// The anchor is what the prompt saw, so everything above it is a message the
/// finished answer says nothing about. An anchor the room no longer reads —
/// somebody dropped around it while the box was answering — says nothing at
/// all: a stale anchor is not a licence to answer the whole transcript.
///
/// Authorship is the node's, carried off the facts ([`ConversationNode::author`]),
/// so the waiting messages read straight out of the tree. `None` for a
/// conversation the log does not hold.
pub fn waiting_after(
	spine: &Spine,
	conversation: &str,
	anchor: Option<&str>,
) -> Option<(Room, Vec<Unseen>)> {
	let folded = spine.fold();
	let owned = folded.conversations.get(conversation)?;
	let room = owned.room.clone();
	let Some(head) = owned.tree.head_idx() else {
		return Some((room, Vec::new()));
	};
	let path = owned.tree.path_to(head);
	let start = match anchor {
		Some(key) => match path.iter().position(|&i| owned.tree.nodes[i].key == key) {
			Some(pos) => pos + 1,
			None => return Some((room, Vec::new())),
		},
		None => 0,
	};
	let waiting = path[start..]
		.iter()
		.map(|&idx| &owned.tree.nodes[idx])
		.filter(|node| node.message.role == Role::User)
		.map(|node| Unseen {
			node: node.key.clone(),
			member: node.author.clone(),
			message: node.message.clone(),
		})
		.rev()
		.collect();
	Some((room, waiting))
}

/// **The room the log holds for `conversation`**, and the version it reads
/// at — when this box writes to a log and the log has met it. `None` is
/// "nobody here has saved it" (the shape a door may treat as a device-minted
/// new chat), and a box with no writer always answers `None`, because it has
/// no log to ask.
pub fn held_room(writer: Option<&Writer>, conversation: &str) -> Option<(Room, u64)> {
	let writer = writer?;
	let guard = writer.spine.rlock();
	let folded = guard.fold();
	folded
		.conversations
		.get(conversation)
		.map(|owned| (owned.room.clone(), owned.tree.metrics.seq))
}

/// **The local writer's half**: every node the log doesn't hold yet, and the
/// registers when they moved, as facts under their own authors.
///
/// Nodes added since the last save are rekeyed in place to their
/// content-derived spelling ([`node_key`]) so the fact and the file agree,
/// and a parent that was itself rekeyed hands its new key down (tree order
/// guarantees parents come first). Facts land one transaction per author,
/// because an op-log entry carries one actor. Answers how many facts landed
/// and the fold the whole log now says; a call over an unchanged tree lands
/// none, so a retry is free.
///
/// `user` is whoever is saving — a member of the room, so the file lands in
/// their folder. The ops' own `user` is the conversation's *owner* (§1's
/// placement: the first word's name, wherever the room moves), which the
/// fold is asked for; a brand-new conversation's creator is their own owner.
///
/// **A tree is loaded at a door and saved later** — a turn holds its own for
/// minutes — so a message may land in the log in between. The save's new tail
/// hangs under the newest node the log holds ([`attach_under`]), never under
/// the tree's own stale head, and the head register then names the tail
/// (§4's "the head register always names the newest message").
pub fn commit(
	user: &str,
	box_name: &str,
	tree: &mut ConversationTree,
	spine: &Spine,
) -> Result<(usize, Folded), String> {
	let folded = spine.fold();
	let holder = folded.conversations.get(&tree.id);
	let owner = holder.map_or(user, |owned| owned.user.as_str()).to_string();
	let known: BTreeSet<String> = holder
		.map(|owned| {
			owned
				.tree
				.nodes
				.iter()
				.map(|node| node.key.clone())
				.collect()
		})
		.unwrap_or_default();
	if let Some(held) = holder {
		attach_under(tree, &held.tree, &known);
	}

	let mut counters: BTreeMap<String, u64> = BTreeMap::new();
	let mut remap: BTreeMap<String, String> = BTreeMap::new();
	let mut by_author: BTreeMap<String, Vec<Stamped>> = BTreeMap::new();
	let mut landed = 0;
	for idx in 0..tree.nodes.len() {
		let old_key = tree.nodes[idx].key.clone();
		if known.contains(&old_key) {
			continue;
		}
		// The person says their own messages; everything else is the box
		// answering — the plan's authorship rule, made concrete.
		let author = if tree.nodes[idx].message.role == Role::User {
			user
		} else {
			box_name
		};
		let counter = next_counter(spine, &mut counters, author);
		let parent = tree.nodes[idx]
			.parent_id
			.map(|pid| tree.nodes[pid].key.clone());
		let key = node_key(parent.as_deref(), author, counter, &tree.nodes[idx].message);
		by_author
			.entry(author.to_string())
			.or_default()
			.push(Stamped::new(counter, Op::MessageAdded {
				conversation: tree.id.clone(),
				user: owner.clone(),
				node: key.clone(),
				parent,
				message: tree.nodes[idx].message.clone(),
				at: tree.nodes[idx].timestamp,
			}));
		tree.nodes[idx].key = key.clone();
		// The live tree says who said it too, so a save that writes it without
		// a log — or a commit that never landed — leaves a file that does
		// (`ConversationNode::author`).
		tree.nodes[idx].author = author.to_string();
		remap.insert(old_key, key);
		landed += 1;
	}

	// The head may name the very node this commit rekeyed.
	if let Some(old) = tree.metrics.head.clone()
		&& let Some(new) = remap.get(&old)
	{
		tree.metrics.head = Some(new.clone());
	}

	// The registers, as the members' words: emitted only where the live tree
	// and the log disagree, so a save that moved nothing adds nothing. The
	// room is one of them — a plain conversation's live tree says nothing
	// about a room, which is §1's special case, so a save that never met one
	// writes no `MembersSet`.
	let held = folded.conversations.get(&tree.id);
	let held_head = held.and_then(|owned| owned.tree.metrics.head.clone());
	let held_title = held.and_then(|owned| owned.tree.metrics.title.clone());
	let (held_effort, held_used) = held.map_or((None, None), |owned| {
		(
			owned.tree.metrics.effort.clone(),
			owned.tree.metrics.effort_used.clone(),
		)
	});
	let live_room = tree.metrics.room(&owner);
	let held_room = held.map_or_else(|| Room::of(&owner), |owned| owned.room.clone());
	let mut registers: Vec<Op> = Vec::new();
	// **A drop is a word about the shape** ([`ConversationTree::dropped`]):
	// the tail keeps every key it had, so its nodes need no fact of their own
	// — the read moves and the log says where. Written before the registers,
	// under the owner like them, so a head this same save also moves has the
	// last word.
	//
	// **The keys a drop names go through the same `remap` as the head.** A
	// drop recorded before this save holds the keys the tree was built with,
	// and a node this commit rekeys no longer answers to them: emitted raw,
	// the fold's move misses, the tail slides back behind the span, and the
	// read a person made is silently undone in the file the fold renders.
	// A key that maps to nothing is named, never dropped quietly.
	let live: BTreeSet<&str> = tree.nodes.iter().map(|node| node.key.as_str()).collect();
	let rekeyed = |key: &str| remap.get(key).cloned().unwrap_or_else(|| key.to_string());
	let mut drops: Vec<Op> = Vec::new();
	for drop in &tree.dropped {
		let node = rekeyed(&drop.node);
		let parent = drop.parent.as_deref().map(&rekeyed);
		let tail: Vec<String> = drop.tail.iter().map(|key| rekeyed(key)).collect();
		let head = drop.head.as_deref().map(&rekeyed);
		for key in std::iter::once(node.as_str())
			.chain(parent.as_deref())
			.chain(tail.iter().map(String::as_str))
		{
			if !live.contains(key) {
				log::warn!(
					"conversation {}: a drop names a key this tree does not hold: {key}",
					tree.id
				);
			}
		}
		drops.push(Op::MessageDropped {
			conversation: tree.id.clone(),
			user: owner.clone(),
			node,
			parent,
			tail,
			head,
		});
	}
	registers.extend(drops);
	if tree.metrics.head != held_head && !stale_head(tree, &known, held) {
		registers.push(Op::HeadMoved {
			conversation: tree.id.clone(),
			user: owner.clone(),
			head: tree.metrics.head.clone(),
		});
	}
	if tree.metrics.title != held_title {
		registers.push(Op::TitleSet {
			conversation: tree.id.clone(),
			user: owner.clone(),
			title: tree.metrics.title.clone(),
		});
	}
	if tree.metrics.effort != held_effort || tree.metrics.effort_used != held_used {
		registers.push(Op::EffortSet {
			conversation: tree.id.clone(),
			user: owner.clone(),
			effort: tree.metrics.effort.clone(),
			used: tree.metrics.effort_used.clone(),
		});
	}
	if live_room != held_room {
		registers.push(Op::MembersSet {
			conversation: tree.id.clone(),
			user: owner.clone(),
			members: live_room.members.iter().cloned().collect(),
			assistant: live_room.assistant,
		});
	}
	// **The registers are the conversation's own words, under its owner's
	// name** — never the saving member's. The fold merges registers
	// last-writer-wins under `(counter, author, op_id)`, and counters are per
	// author: were they written under whoever saved, the member who has said
	// the most would out-vote every later save, and a message could be left
	// off the head path by a register that had nothing to do with it
	// (`docs/tavla.md` §4 — the room is linear). Under the owner they are one
	// sequence, whichever device or member is saving, so the newest word is
	// the one that stands. The messages keep their own authors: a person says
	// their own words.
	for op in registers {
		let counter = next_counter(spine, &mut counters, &owner);
		by_author
			.entry(owner.clone())
			.or_default()
			.push(Stamped::new(counter, op));
		landed += 1;
	}

	for (author, ops) in by_author {
		spine.try_commit((), ops, &author, true)?;
	}
	// The drops are in the log now: the live tree has nothing left to say
	// about them.
	tree.dropped.clear();
	// A landed batch moved the log, so the fold has to be taken again; a
	// no-op save's first fold is still the current state.
	if landed == 0 {
		return Ok((0, folded));
	}
	Ok((landed, spine.fold()))
}

/// Is the live tree's head a node the log already holds and does not read as
/// its head? Then it is a tree loaded before a message landed — a stale copy,
/// not a move — and writing it would bury that message on a branch. Only a
/// node this save brings (a new message, a replay's tail) or an explicitly
/// emptied head (`None`, dropping the last message) moves the head
/// (`docs/tavla.md` §4: the head register always names the newest message).
fn stale_head(
	tree: &ConversationTree,
	known: &BTreeSet<String>,
	held: Option<&Owned>,
) -> bool {
	let Some(key) = tree.metrics.head.as_deref() else {
		return false;
	};
	if !known.contains(key) {
		return false;
	}
	// The log's own head, resolved: the register it holds, and the newest leaf
	// it falls back to when no head was recorded.
	let held_head = held.and_then(|owned| {
		owned
			.tree
			.head_idx()
			.map(|idx| owned.tree.nodes[idx].key.clone())
	});
	held_head.as_deref() != Some(key)
}

/// **Write down that `member` has seen `node`** — the watermark the unread dot
/// is computed from (`docs/tavla.md` §5), and the verb the `/seen` door calls.
///
/// Idempotent and monotone: a mark at or before the one already held is a
/// no-op, so a device may send the node it rendered as often as it likes.
/// "At or before" is a place on the head path — the room's own order — not a
/// counter, because a device that kept its own counters can send an older
/// mark with a bigger number. Whoever writes it, the mark never goes
/// backwards on this box either: a `Seen` with a lower counter loses the
/// fold's last-writer-wins whatever order it arrives in (`docs/tavla.md` §1's
/// "LWW; monotone in practice"), and losing costs the reader a dot, never a
/// message.
///
/// **A watermark is the member's own.** `Seen.user` is the member and the
/// fact's author is the same name: nobody marks another person's place, and
/// the mark lives in the fold's [`Owned::seen`], never in a file — the file
/// is every member's bytes. The door pings the member's own devices (§2);
/// this verb writes the fact and answers whether the mark moved.
pub fn mark_seen(
	writer: Option<&Writer>,
	member: &str,
	conversation: &str,
	node: &str,
) -> Result<bool, String> {
	let Some(writer) = writer else {
		return Err("This box can't write down a read.".into());
	};
	let guard = writer.spine.wlock();
	let folded = guard.fold();
	let Some(owned) = folded.conversations.get(conversation) else {
		return Err(format!("There's no conversation {conversation}."));
	};
	if !owned.holds(member) {
		return Err(format!("{member} isn't in this room."));
	}
	if !advances(&owned.tree, owned.seen_of(member), node) {
		return Ok(false);
	}
	let counter = guard.next_counter(member);
	let op = Stamped::new(counter, Op::Seen {
		conversation: conversation.to_string(),
		user: member.to_string(),
		node: node.to_string(),
	});
	guard.try_commit((), vec![op], member, true)?;
	Ok(true)
}

/// Would marking `node` advance a mark the room already holds?
///
/// Places, not numbers: the head path is the room's own order, so anything
/// after the held mark advances, the held mark itself or anything before it
/// is a no-op, and a node that is not on the path at all never advances — a
/// device that rendered something the room no longer reads has to refetch
/// before it may mark. A mark that fell off the path (someone dropped or
/// edited around it) holds nothing to move past, so the next rendered node
/// takes it.
fn advances(tree: &ConversationTree, held: Option<&str>, node: &str) -> bool {
	let Some(head) = tree.head_idx() else {
		return false;
	};
	let path = tree.path_to(head);
	let seat = |key: &str| path.iter().position(|&idx| tree.nodes[idx].key == key);
	let Some(at) = seat(node) else {
		return false;
	};
	held.and_then(seat).is_none_or(|held| at > held)
}

/// `author`'s next counter for this commit: the log's mark the first time,
/// one past the last fact minted in this batch after that.
fn next_counter(
	spine: &Spine,
	counters: &mut BTreeMap<String, u64>,
	author: &str,
) -> u64 {
	match counters.entry(author.to_string()) {
		std::collections::btree_map::Entry::Occupied(mut held) => {
			*held.get_mut() += 1;
			*held.get()
		},
		std::collections::btree_map::Entry::Vacant(vacant) => {
			*vacant.insert(spine.next_counter(author))
		},
	}
}

/// Installs this box's fact key, when it has one, so every op committed
/// from here on carries a proof (`docs/replication.md`, "Idempotence"). A node
/// key in reach that is unreadable is neither shape — a keyless test spine or a
/// signing box — and is fatal, as chunk's, zarci's and vreji's boots have
/// it. Answers the box's name when a key was installed.
fn sign_facts_at(spine: &Spine, path: &Path) -> Option<String> {
	match FactKey::load(path) {
		Ok(key) => {
			let name = Doc::node_name(&key.public());
			spine.sign_facts_with(key);
			Some(name)
		},
		Err(pool::PoolError::NotFound(_)) => None,
		Err(e) => panic!("Couldn't load the node key at {path:?}: {e}"),
	}
}

/// Opens tavla's spine at `path`, signs it with the box's node key when it
/// has one, and writes the initialized marker on a fresh file. No recovery
/// ladder — there is no savefile to import, because the plan's first boot is
/// empty and the markdown files are this fold's view, not its input. Answers
/// the box's name when a key was installed.
fn open_signed(path: &Path) -> (Spine, Option<String>) {
	let spine = Spine::open(path)
		.unwrap_or_else(|e| panic!("Couldn't open tavla's spine at {path:?}: {e}"));
	let name = sign_facts_at(&spine, &common::home::file("node.k"));
	if !spine.initialized() {
		spine
			.import(&Folded::default())
			.unwrap_or_else(|e| panic!("Couldn't initialize tavla's spine at {path:?}: {e}"));
	}
	(spine, name)
}

/// [`open_signed`] at a caller's path — the tests' shape.
pub fn boot_at(path: &Path) -> Spine { open_signed(path).0 }

/// [`open_signed`] at the box's own path: builds the local writer when the
/// box has a key, then runs the repair pass — every conversation the log
/// holds is materialized where it is missing or stale. Answers the one lock
/// handle both the local writer and the union relay hold, and the writer
/// itself for whoever owns saves.
pub fn boot() -> (LockedAtomic<Arc<Spine>>, Option<Writer>) {
	let (spine, name) = open_signed(&path());
	let spine: LockedAtomic<Arc<Spine>> = Arc::new(RwLock::new(Arc::new(spine)));
	let writer = name.map(|box_name| Writer::new(spine.clone(), box_name));
	match materialize_all(&spine.rlock().fold(), &crate::config::data_dir()) {
		Ok(0) => {},
		Ok(n) => info!("Materialized {n} transcript file(s) from the spine."),
		Err(why) => log::warn!("Couldn't repair the transcript files from the spine: {why}"),
	}
	(spine, writer)
}

#[cfg(test)]
mod tests {
	use common::test_env::TmpDir;

	use super::*;

	fn tmp(test: &str) -> TmpDir { TmpDir::new("tavla_spine", test) }

	/// One message fact, its node key computed the way every writer must.
	fn added(
		author: &str,
		counter: u64,
		conversation: &str,
		user: &str,
		parent: Option<&str>,
		message: Message,
		at: u64,
	) -> Fact<Stamped> {
		let node = node_key(parent, author, counter, &message);
		Fact::new(
			author,
			Stamped::new(counter, Op::MessageAdded {
				conversation: conversation.into(),
				user: user.into(),
				node,
				parent: parent.map(str::to_string),
				message,
				at,
			}),
		)
	}

	fn head(counter: u64, author: &str, head: Option<&str>) -> Fact<Stamped> {
		Fact::new(
			author,
			Stamped::new(counter, Op::HeadMoved {
				conversation: "conv".into(),
				user: "anna".into(),
				head: head.map(str::to_string),
			}),
		)
	}

	/// The room's people, as any member writes them (`docs/tavla.md` §1).
	fn members(
		counter: u64,
		author: &str,
		conversation: &str,
		owner: &str,
		list: &[&str],
		assistant: bool,
	) -> Fact<Stamped> {
		Fact::new(
			author,
			Stamped::new(counter, Op::MembersSet {
				conversation: conversation.into(),
				user: owner.into(),
				members: list.iter().map(|name| name.to_string()).collect(),
				assistant,
			}),
		)
	}

	/// A member's own watermark — the one op whose `user` is the member.
	fn seen(counter: u64, member: &str, conversation: &str, node: &str) -> Fact<Stamped> {
		Fact::new(
			member,
			Stamped::new(counter, Op::Seen {
				conversation: conversation.into(),
				user: member.into(),
				node: node.into(),
			}),
		)
	}

	/// **Two boxes converge on membership** (`docs/tavla.md` §9, step 1). The
	/// same facts folded in any order — a cargo reversed, a fact re-delivered —
	/// build one room: `MembersSet` is last-writer-wins under the canonical
	/// order, so a tie is broken by the author and not by who told whom first.
	/// Materialized on two boxes, every member's copy is the same bytes.
	#[test]
	fn two_boxes_converge_on_the_rooms_people() {
		let ask = Message::user("hello");
		let root = node_key(None, "anna", 1, &ask);
		let set = vec![
			added("anna", 1, "conv", "anna", None, ask, 100),
			added(
				"bob",
				1,
				"conv",
				"anna",
				Some(&root),
				Message::user("hi all"),
				101,
			),
			members(1, "anna", "conv", "anna", &["anna", "bob"], true),
			// Two members set the room at once: one counter, two authors, and
			// `bob` sorts last on both boxes.
			members(1, "bob", "conv", "anna", &["carol", "bob", "anna"], true),
			seen(1, "anna", "conv", &root),
			seen(1, "bob", "conv", &root),
		];

		let forward = fold_conversations(&set);
		let mut reversed = set.clone();
		reversed.reverse();
		reversed.push(set[0].clone()); // a torn cargo re-offers one fact
		let backward = fold_conversations(&reversed);
		assert_eq!(
			serde_json::to_value(&forward).unwrap(),
			serde_json::to_value(&backward).unwrap(),
			"one set of facts, one room"
		);

		let conv = forward
			.conversations
			.get("conv")
			.expect("the room survives");
		assert_eq!(conv.user, "anna", "the owner is the earliest word's");
		assert_eq!(
			conv
				.room
				.members
				.iter()
				.map(String::as_str)
				.collect::<Vec<_>>(),
			["anna", "bob", "carol"],
			"the greater author's set is the one held, in canonical order"
		);
		assert!(conv.room.assistant, "the box is in it");
		assert_eq!(conv.seen_of("bob"), Some(root.as_str()));
		assert!(
			forward.get("conv").unwrap().nodes.len() == 2,
			"membership is a register, never a node"
		);

		// Two boxes: the same room materialized twice, one folder each per
		// member, and the bytes agree.
		let (dir_a, dir_b) = (tmp("room_a"), tmp("room_b"));
		materialize(&set, &forward, &dir_a).unwrap();
		materialize(&set, &backward, &dir_b).unwrap();
		for member in ["anna", "bob", "carol"] {
			let a = fs::read_to_string(conversation_path(&dir_a, member, "conv")).unwrap();
			let b = fs::read_to_string(conversation_path(&dir_b, member, "conv")).unwrap();
			assert_eq!(a, b, "{member}'s copy is the same on both boxes");
			assert!(a.contains("members: anna, bob, carol"), "{a}");
			assert!(a.contains("assistant: yes"), "{a}");
			assert!(a.contains("hi all"), "the whole room, not a slice");
		}
	}

	/// **A member the room let go keeps no transcript.** A room is one file
	/// per member (§1), and a readable copy left in the folder of someone the
	/// room no longer holds would be a leak every door had to remember to
	/// plug — so the copy goes, the way a tombstone's file is an absence. A
	/// conversation with no `MembersSet` is §1's special case: one file, the
	/// owner's, box in.
	#[test]
	fn every_member_gets_a_copy_and_a_leaver_keeps_none() {
		let dir = tmp("room_leaver");
		let solo = vec![added(
			"anna",
			1,
			"solo",
			"anna",
			None,
			Message::user("hi"),
			100,
		)];
		let folded = fold_conversations(&solo);
		assert_eq!(
			materialize(&solo, &folded, &dir).unwrap(),
			1,
			"one file, the owner's"
		);
		assert!(conversation_path(&dir, "anna", "solo").exists());
		assert_eq!(
			folded.conversations["solo"]
				.room
				.members
				.iter()
				.map(String::as_str)
				.collect::<Vec<_>>(),
			["anna"],
			"no `MembersSet` reads as the special case, not as nobody"
		);

		let set = vec![
			added("anna", 1, "conv", "anna", None, Message::user("hello"), 100),
			members(1, "anna", "conv", "anna", &["anna", "bob"], true),
		];
		let folded = fold_conversations(&set);
		assert_eq!(
			materialize(&set, &folded, &dir).unwrap(),
			2,
			"one copy each"
		);
		let theirs = conversation_path(&dir, "bob", "conv");
		assert_eq!(
			fs::read_to_string(&theirs).unwrap(),
			fs::read_to_string(conversation_path(&dir, "anna", "conv")).unwrap(),
			"the same bytes, one file per member"
		);

		// Bob is let go; the next pass takes his copy away and leaves Anna's.
		let mut left = set.clone();
		left.push(members(2, "bob", "conv", "anna", &["anna"], true));
		let folded = fold_conversations(&left);
		assert_eq!(materialize(&[left[2].clone()], &folded, &dir).unwrap(), 2);
		assert!(!theirs.exists(), "a room you left leaves nothing readable");
		let ours = conversation_path(&dir, "anna", "conv");
		assert!(ours.exists());
		assert!(
			fs::read_to_string(&ours)
				.unwrap()
				.contains("members: anna\n"),
			"and the room's own file says who is in it"
		);
		assert!(
			folded.conversations["conv"].folders.contains("bob"),
			"the folder the copy could be in is remembered, so the sweep finds it"
		);
		assert_eq!(
			materialize_all(&folded, &dir).unwrap(),
			0,
			"and the repair pass leaves it gone"
		);
	}

	/// **A tombstone takes every member's copy away.** A room is more than one
	/// file, and the fold no longer holds the conversation, so no member list
	/// says where its copies are: every folder is swept, and the id is
	/// device-minted and never reused (`docs/family_services.md`, tavla).
	#[test]
	fn a_tombstone_takes_every_members_copy_away() {
		let dir = tmp("room_tombstone");
		let set = vec![
			added("anna", 1, "conv", "anna", None, Message::user("hello"), 100),
			members(1, "anna", "conv", "anna", &["anna", "bob"], true),
		];
		let folded = fold_conversations(&set);
		assert_eq!(materialize(&set, &folded, &dir).unwrap(), 2);
		assert!(conversation_path(&dir, "bob", "conv").exists());

		let deleted = vec![Fact::new(
			"bob",
			Stamped::new(2, Op::ConversationDeleted {
				conversation: "conv".into(),
				user: "anna".into(),
			}),
		)];
		let folded = fold_conversations(&deleted);
		assert_eq!(materialize(&deleted, &folded, &dir).unwrap(), 2);
		assert!(!conversation_path(&dir, "anna", "conv").exists());
		assert!(!conversation_path(&dir, "bob", "conv").exists());
	}

	/// **A watermark never unreads** (`docs/tavla.md` §5's safe direction,
	/// §9 step 1's cell). A member's mark only moves forwards: the fold keeps
	/// the greater counter whatever order the facts arrive in — a device that
	/// kept its own counters can send an older mark late — and the writer
	/// refuses a node at or before the one held, because a read you did not do
	/// costs a dot and a read you did costs a message.
	#[test]
	fn a_late_watermark_never_moves_the_mark_backwards() {
		let first = Message::user("one");
		let root = node_key(None, "anna", 1, &first);
		let second = node_key(Some(&root), "bob", 1, &Message::user("two"));
		let third = node_key(Some(&second), "anna", 2, &Message::user("three"));
		let mut facts = vec![
			added("anna", 1, "conv", "anna", None, first, 100),
			added(
				"bob",
				1,
				"conv",
				"anna",
				Some(&root),
				Message::user("two"),
				101,
			),
			added(
				"anna",
				2,
				"conv",
				"anna",
				Some(&second),
				Message::user("three"),
				102,
			),
			seen(5, "anna", "conv", &third),
		];

		let held = fold_conversations(&facts);
		assert_eq!(
			held.conversations["conv"].seen_of("anna"),
			Some(third.as_str())
		);

		// The device that was away sends the node it rendered long ago, under
		// a counter of its own that sorts below the mark already held.
		facts.push(seen(2, "anna", "conv", &root));
		let late = fold_conversations(&facts);
		assert_eq!(
			late.conversations["conv"].seen_of("anna"),
			Some(third.as_str()),
			"the older mark loses, however late it arrives"
		);
		let mut backwards = facts.clone();
		backwards.reverse();
		assert_eq!(
			serde_json::to_value(&late).unwrap(),
			serde_json::to_value(fold_conversations(&backwards)).unwrap(),
			"and the fold is a function of the set, not the slice"
		);

		// The writer's half of the promise: nothing at or before the held mark
		// is written down at all. The spine is opened keyless on purpose — the
		// facts above are this test's own, and a signing spine refuses them
		// (`boot_signs_with_the_node_key_when_one_is_there`).
		let dir = tmp("watermark");
		let spine = Spine::open(&dir.join("tavla.spine.redb")).unwrap();
		let spine: LockedAtomic<Arc<Spine>> = Arc::new(RwLock::new(Arc::new(spine)));
		let writer = Writer::new(spine.clone(), "box".into());
		spine.rlock().apply_facts(&facts).unwrap();
		let held = spine.rlock().facts().len();
		assert!(
			!mark_seen(Some(&writer), "anna", "conv", &root).unwrap(),
			"before the mark: a no-op"
		);
		assert!(
			!mark_seen(Some(&writer), "anna", "conv", &third).unwrap(),
			"at the mark: a no-op, twice over"
		);
		assert!(
			!mark_seen(Some(&writer), "anna", "conv", "babad_babad").unwrap(),
			"a node this room doesn't read never advances"
		);
		assert_eq!(spine.rlock().facts().len(), held, "and no fact landed");
		assert!(
			mark_seen(Some(&writer), "roommate", "conv", &third).is_err(),
			"someone who isn't in the room has no place to mark"
		);
		assert!(mark_seen(None, "anna", "conv", &third).is_err());

		let fourth = node_key(Some(&third), "anna", 3, &Message::user("four"));
		let further = vec![added(
			"anna",
			3,
			"conv",
			"anna",
			Some(&third),
			Message::user("four"),
			103,
		)];
		spine.rlock().apply_facts(&further).unwrap();
		assert!(
			mark_seen(Some(&writer), "anna", "conv", &fourth).unwrap(),
			"a node past the mark moves it"
		);
		assert_eq!(
			spine.rlock().fold().conversations["conv"].seen_of("anna"),
			Some(fourth.as_str())
		);
		assert!(
			!mark_seen(Some(&writer), "anna", "conv", &fourth).unwrap(),
			"and the same node again is nothing"
		);
	}

	/// One message fact, its node key computed the way every writer must.
	/// Boot opens, initializes and (where the test process has no node key)
	/// stays keyless; the fresh spine folds to nothing.
	#[test]
	fn boot_opens_and_initializes_a_spine() {
		let dir = tmp("boot");
		let spine = boot_at(&dir.join("tavla.spine.redb"));
		assert!(spine.initialized());
		assert!(spine.fold().conversations.is_empty());
	}

	/// **The box key rides boot** (`docs/replication.md`, "Idempotence"): with a
	/// node key in reach, the spine signs what it commits and refuses an
	/// unsigned fact — the production shape the keyless tests deliberately
	/// do not cover.
	#[test]
	fn boot_signs_with_the_node_key_when_one_is_there() {
		let dir = tmp("signed");
		let key = dir.join("node.k");
		std::fs::write(&key, [7_u8; 32]).unwrap();
		let spine = Spine::open(&dir.join("tavla.spine.redb")).unwrap();
		sign_facts_at(&spine, &key);

		let anna = added("anna", 1, "conv", "anna", None, Message::user("hello"), 100);
		spine.try_commit((), vec![anna.op], "anna", true).unwrap();
		assert!(
			spine.facts()[0].proof.is_some(),
			"a fact this spine commits carries the box's proof"
		);
		let err = spine
			.apply_facts(&[added(
				"bob",
				1,
				"conv",
				"bob",
				None,
				Message::user("hi"),
				101,
			)])
			.expect_err("a signing spine refuses an unsigned fact");
		assert!(err.contains("carries no proof"), "{err}");
	}

	/// **One fact computes one key everywhere.** The same message fact
	/// derives the same node key at two writers; two concurrent children
	/// under one parent, from two authors, derive different ones — the
	/// collision today's "count of nodes" mint cannot avoid.
	#[test]
	fn one_fact_computes_one_key_and_concurrent_children_two() {
		let message = Message::user("hello");
		let first = node_key(None, "anna", 1, &message);
		assert_eq!(first, node_key(None, "anna", 1, &message));
		assert_ne!(
			first,
			node_key(None, "anna", 2, &message),
			"a retry that minted a new counter is a different node"
		);
		assert_ne!(
			first,
			node_key(None, "bob", 1, &message),
			"two authors' identical roots are two nodes"
		);

		let root = node_key(None, "anna", 1, &message);
		let child = Message::assistant(Some("hi".into()));
		assert_ne!(
			node_key(Some(&root), "anna", 2, &child),
			node_key(Some(&root), "bob", 2, &child),
			"two boxes' concurrent children under one parent are two nodes"
		);
	}

	/// The fold's contract is the *set*: the same facts handed in any order
	/// (and with a torn duplicate) fold to the same state.
	#[test]
	fn the_fold_is_a_function_of_the_set_not_the_slice() {
		let set = vec![
			added("anna", 1, "conv", "anna", None, Message::user("ask"), 100),
			added(
				"box",
				1,
				"conv",
				"anna",
				Some(&node_key(None, "anna", 1, &Message::user("ask"))),
				Message::assistant(Some("answer".into())),
				101,
			),
			head(1, "anna", Some("babab_dabab_babab_babab")),
		];

		let forward = serde_json::to_value(fold_conversations(&set)).unwrap();
		let mut reversed = set.clone();
		reversed.reverse();
		reversed.push(set[0].clone()); // a torn cargo re-offers one fact
		let backward = serde_json::to_value(fold_conversations(&reversed)).unwrap();
		assert_eq!(forward, backward, "one set, one fold");

		let tree = fold_conversations(&set);
		let conv = tree.get("conv").expect("the conversation survives");
		assert_eq!(conv.nodes.len(), 2);
		assert_eq!(conv.metrics.turn_count, 1);
		assert_eq!(conv.metrics.seq, 3, "every unique fact is a view step");
		assert_eq!(conv.metrics.first_seen, 100);
		assert_eq!(conv.metrics.last_seen, 101);
	}

	/// A user's message and the box's answer read ask-then-answer even when
	/// the answer's counter sorts first — the parent link is the order that
	/// matters (`docs/family_services.md`, tavla).
	#[test]
	fn an_answer_before_the_ask_still_reads_ask_then_answer() {
		let ask = Message::user("who?");
		let asked = added("anna", 5, "conv", "anna", None, ask.clone(), 100);
		let answer = added(
			"box",
			1,
			"conv",
			"anna",
			Some(&node_key(None, "anna", 5, &ask)),
			Message::assistant(Some("me".into())),
			101,
		);
		// The box's first fact sorts before anna's fifth by counter.
		let folded = fold_conversations(&[answer, asked]);
		let tree = folded.get("conv").unwrap();
		let transcript = crate::conversation::view::project(tree, None);
		let path: Vec<&str> = transcript.iter().map(|m| m.content.as_str()).collect();
		assert_eq!(path, ["who?", "me"]);
	}

	/// Head, title and effort are registers: the last word under
	/// `(counter, author, op_id)` wins on every replica. A delete is terminal
	/// — a conversation is never re-created under its id, and a later message
	/// does not bring it back.
	#[test]
	fn registers_are_last_writer_wins_and_a_delete_is_terminal() {
		let facts = vec![
			added("anna", 1, "conv", "anna", None, Message::user("hi"), 100),
			head(1, "anna", Some("one")),
			head(2, "anna", Some("two")),
			head(2, "bob", Some("three")),
		];
		let folded = fold_conversations(&facts);
		let tree = folded.get("conv").expect("no tombstone yet");
		assert_eq!(
			tree.metrics.head.as_deref(),
			Some("three"),
			"the same counter, the greater author wins"
		);
		assert_eq!(folded.conversations["conv"].user, "anna");

		// The tombstone hides the conversation, and a later message does not
		// revive it.
		let mut deleted = facts.clone();
		deleted.push(Fact::new(
			"anna",
			Stamped::new(9, Op::ConversationDeleted {
				conversation: "conv".into(),
				user: "anna".into(),
			}),
		));
		deleted.push(added(
			"anna",
			10,
			"conv",
			"anna",
			None,
			Message::user("still?"),
			200,
		));
		assert!(fold_conversations(&deleted).get("conv").is_none());
	}

	/// **Materialize changes only changed files.** The first pass writes the
	/// transcript; a second pass over the same fold writes nothing, and a
	/// tombstone takes the file away.
	#[test]
	fn materializing_twice_changes_no_file() {
		let dir = tmp("materialize");
		let facts = vec![
			added("anna", 1, "conv", "anna", None, Message::user("hello"), 100),
			head(1, "anna", None),
		];
		let folded = fold_conversations(&facts);
		assert_eq!(materialize(&facts, &folded, &dir).unwrap(), 1);
		let path = conversation_path(&dir, "anna", "conv");
		let written = fs::read_to_string(&path).unwrap();
		assert!(written.contains("hello"));

		assert_eq!(
			materialize(&facts, &folded, &dir).unwrap(),
			0,
			"nothing changed, nothing written"
		);
		assert_eq!(fs::read_to_string(&path).unwrap(), written);

		// A delete is the file's absence.
		let deleted = vec![Fact::new(
			"anna",
			Stamped::new(2, Op::ConversationDeleted {
				conversation: "conv".into(),
				user: "anna".into(),
			}),
		)];
		let folded = fold_conversations(&deleted);
		assert_eq!(materialize(&deleted, &folded, &dir).unwrap(), 1);
		assert!(!path.exists(), "the tombstone took the file away");
	}

	/// The repair pass writes what is missing and leaves a file no fact
	/// speaks for alone — a pre-spine transcript is not this fold's to
	/// delete.
	#[test]
	fn materialize_all_repairs_and_never_deletes() {
		let dir = tmp("repair");
		let stray = conversation_path(&dir, "bob", "old");
		fs::create_dir_all(stray.parent().unwrap()).unwrap();
		fs::write(&stray, "not ours\n").unwrap();

		let facts = vec![added(
			"anna",
			1,
			"conv",
			"anna",
			None,
			Message::user("hello"),
			100,
		)];
		let folded = fold_conversations(&facts);
		assert!(materialize_all(&folded, &dir).unwrap() >= 1);
		assert!(conversation_path(&dir, "anna", "conv").exists());
		assert_eq!(fs::read_to_string(&stray).unwrap(), "not ours\n");
	}

	/// **A local save is a fact, and a save that moved nothing is none.** The
	/// user's message is committed under their own name with their own
	/// counter, the node key is the derived one, and a second commit over the
	/// same tree appends nothing.
	#[test]
	fn a_local_save_is_a_fact_and_a_second_save_nothing() {
		let dir = tmp("commit");
		let spine = boot_at(&dir.join("tavla.spine.redb"));
		let mut tree = ConversationTree::new("conv".into(), ClientMetrics::default());
		let idx = tree.add_node(None, Message::user("hello"));
		tree.set_head(Some(idx));

		assert_eq!(
			commit("anna", "box", &mut tree, &spine).unwrap().0,
			2,
			"the message and the head it moved"
		);
		let facts = spine.facts();
		assert_eq!(facts.len(), 2);
		assert_eq!(facts[0].author, "anna");
		assert_eq!(facts[0].op.counter, 1);
		assert_eq!(
			tree.nodes[0].key,
			node_key(None, "anna", 1, &Message::user("hello")),
			"the file's key is the fact's"
		);
		assert!(
			matches!(facts[1].op.op, Op::HeadMoved { .. }),
			"the moved head is a register"
		);

		assert_eq!(
			commit("anna", "box", &mut tree, &spine).unwrap().0,
			0,
			"nothing moved, nothing appended"
		);
		assert_eq!(spine.facts().len(), 2);
	}

	/// The assistant's half is the box's: its nodes are authored under the
	/// box's name, with the box's own counters, while the person's messages
	/// stay theirs.
	#[test]
	fn an_answer_is_the_boxs_fact() {
		let dir = tmp("commit_box");
		let spine = boot_at(&dir.join("tavla.spine.redb"));
		let mut tree = ConversationTree::new("conv".into(), ClientMetrics::default());
		let user = tree.add_node(None, Message::user("hello"));
		tree.add_node(Some(user), Message::assistant(Some("hi".into())));

		assert_eq!(commit("anna", "box", &mut tree, &spine).unwrap().0, 2);
		let facts = spine.facts();
		let authors: Vec<&str> = facts.iter().map(|f| f.author.as_str()).collect();
		assert_eq!(authors, ["anna", "box"]);
		assert_eq!(facts[1].op.counter, 1, "the box's run starts at one");
		assert_eq!(
			tree.nodes[1].key,
			node_key(
				Some(&tree.nodes[0].key),
				"box",
				1,
				&Message::assistant(Some("hi".into()))
			),
			"the answer's key is the box's derivation"
		);
	}

	/// Title and effort travel when they move, under the person's name, and
	/// the fold reads them back.
	#[test]
	fn the_registers_travel_when_they_move() {
		let dir = tmp("commit_registers");
		let spine = boot_at(&dir.join("tavla.spine.redb"));
		let mut tree = ConversationTree::new("conv".into(), ClientMetrics::default());
		tree.add_node(None, Message::user("hello"));
		commit("anna", "box", &mut tree, &spine).unwrap();

		tree.metrics.title = Some("a name".into());
		tree.metrics.effort = Some("max".into());
		tree.metrics.effort_used = Some("high".into());
		assert_eq!(
			commit("anna", "box", &mut tree, &spine).unwrap().0,
			2,
			"a title and one effort register carrying both fields"
		);
		let folded = spine.fold();
		let conv = folded.get("conv").unwrap();
		assert_eq!(conv.metrics.title.as_deref(), Some("a name"));
		assert_eq!(conv.metrics.effort.as_deref(), Some("max"));
		assert_eq!(conv.metrics.effort_used.as_deref(), Some("high"));
		assert_eq!(commit("anna", "box", &mut tree, &spine).unwrap().0, 0);
	}

	/// A drop of the first message moves the tail up to a root; the drop is one
	/// fact about the shape, no node is minted, and the old span stays exactly
	/// where it was.
	#[test]
	fn a_dropped_message_moves_the_tail_and_mints_nothing() {
		let dir = tmp("commit_drop");
		let spine = boot_at(&dir.join("tavla.spine.redb"));
		let mut tree = ConversationTree::new("conv".into(), ClientMetrics::default());
		let first = tree.add_node(None, Message::user("first"));
		let answer = tree.add_node(Some(first), Message::assistant(Some("hi".into())));
		let second = tree.add_node(Some(answer), Message::user("second"));
		tree.set_head(Some(second));
		commit("anna", "box", &mut tree, &spine).unwrap();

		let dropped = tree.nodes[first].key.clone();
		let tail = tree.nodes[second].key.clone();
		assert!(tree.drop_message(&dropped));
		assert_eq!(
			commit("anna", "box", &mut tree, &spine).unwrap().0,
			1,
			"the drop is one fact"
		);
		let folded = spine.fold();
		let conv = folded.get("conv").unwrap();
		assert_eq!(conv.nodes.len(), 3, "a drop mints no node");
		assert_eq!(conv.nodes[second].key, tail, "the tail keeps its key");
		let read: Vec<String> = tree_path(conv)
			.iter()
			.map(|&i| conv.nodes[i].message.content.clone().unwrap_or_default())
			.collect();
		assert_eq!(read, ["second"], "the read is the tail alone");
		assert_eq!(conv.nodes[tree_path(conv)[0]].parent_id, None, "re-rooted");
		assert!(
			conv.nodes.iter().any(|node| node.key == dropped),
			"the old thread is still in the log"
		);
	}

	// ========================================================================
	// TAVLA-doors: the save that meets a message it never saw
	// ========================================================================

	/// **A save attaches its new tail to the newest node the log holds**
	/// (`docs/tavla.md` §4). A turn holds its own tree for as long as it is
	/// answering, and a plain message lands in the log in the meantime: the
	/// turn's next save hangs its answer *under* that message rather than under
	/// the head its tree was loaded with, so the answer lands after the newer
	/// message, the head register names it, and nothing is buried on a branch.
	#[test]
	fn a_save_attaches_to_the_newest_node_the_log_holds() {
		let dir = tmp("attach");
		let spine = boot_at(&dir.join("tavla.spine.redb"));

		// The ask, committed — and the turn's copy of the tree it answered from.
		let mut turn = ConversationTree::new("conv".into(), ClientMetrics::default());
		let ask = turn.add_node(None, Message::user("what's the weather?"));
		turn.set_head(Some(ask));
		commit("anna", "box", &mut turn, &spine).unwrap();
		let ask_key = turn.nodes[ask].key.clone();

		// Somebody else's message, through a door holding its own copy of the
		// same conversation: on the head the log holds, as a door's save does.
		let mut door = turn.clone();
		let said = door.add_node(Some(ask), Message::user("and it's raining here"));
		door.set_head(Some(said));
		commit("bob", "box", &mut door, &spine).unwrap();

		// The turn answers, from the tree it has been holding all along.
		let answer = turn.add_node(Some(ask), Message::assistant(Some("Sunny.".into())));
		turn.set_head(Some(answer));
		commit("anna", "box", &mut turn, &spine).unwrap();

		let folded = spine.fold();
		let conv = folded.get("conv").unwrap();
		let head = conv.head_idx().expect("a head");
		let path = conv.path_to(head);
		let said: Vec<&str> = path
			.iter()
			.map(|&i| conv.nodes[i].message.content.as_deref().unwrap_or(""))
			.collect();
		assert_eq!(
			said,
			["what's the weather?", "and it's raining here", "Sunny."],
			"the answer lands after the message it never saw"
		);
		assert_eq!(
			conv.metrics.head.as_deref(),
			Some(conv.nodes[head].key.as_str()),
			"and the head register names it"
		);
		// The older head kept one child: the message. The answer hangs under it.
		let ask_idx = conv.node_by_key(&ask_key).unwrap();
		assert_eq!(conv.nodes[ask_idx].children.len(), 1);
		assert_eq!(
			conv.nodes[conv.nodes[ask_idx].children[0]]
				.message
				.content
				.as_deref(),
			Some("and it's raining here")
		);
	}

	/// **A door's stale head never moves the head backwards** (`docs/tavla.md`
	/// §4, the same promise from the register side): a tree loaded before a
	/// message landed still says the older node is the head, and a save that
	/// only moves a register must not write that down — the message would be
	/// buried on a branch with the head naming its parent.
	#[test]
	fn a_stale_trees_head_never_moves_the_head_backwards() {
		let dir = tmp("stale_head");
		let spine = boot_at(&dir.join("tavla.spine.redb"));
		let mut first = ConversationTree::new("conv".into(), ClientMetrics::default());
		let ask = first.add_node(None, Message::user("hello"));
		first.set_head(Some(ask));
		commit("anna", "box", &mut first, &spine).unwrap();

		// A message lands, through the door: the head is now its node.
		let mut door = first.clone();
		let said = door.add_node(Some(ask), Message::user("still there?"));
		door.set_head(Some(said));
		commit("bob", "box", &mut door, &spine).unwrap();
		let newest = door.nodes[said].key.clone();

		// Another device names the chat, from the copy it loaded first.
		first.metrics.title = Some("the weather, again".into());
		assert_eq!(commit("anna", "box", &mut first, &spine).unwrap().0, 1);
		let folded = spine.fold();
		let conv = folded.get("conv").unwrap();
		assert_eq!(
			conv.metrics.head.as_deref(),
			Some(newest.as_str()),
			"the stale tree's head did not move the log's back"
		);
		assert_eq!(conv.metrics.title.as_deref(), Some("the weather, again"));
	}

	/// **The registers are the conversation's own words, under its owner's
	/// name** (`docs/tavla.md` §2/§4): a member's save moves the head even
	/// though the member has said far fewer things than the owner. Were the
	/// register the saver's, the fold's last-writer-wins order — `(counter,
	/// author, op_id)`, with counters per author — would let the owner's higher
	/// counter out-vote it, and the member's message would be left off the head
	/// path.
	#[test]
	fn a_members_save_moves_the_head_below_the_owners_counter() {
		let dir = tmp("register_owner");
		let spine = boot_at(&dir.join("tavla.spine.redb"));

		// The owner has said a lot: her counters are high before the room is.
		let mut anna = ConversationTree::new("conv".into(), ClientMetrics::default());
		for words in ["one", "two", "three"] {
			let idx = anna.add_node(anna.head_idx(), Message::user(words));
			anna.set_head(Some(idx));
			commit("anna", "box", &mut anna, &spine).unwrap();
		}
		// …and the room is the two of them.
		anna.metrics.members = Some(vec!["anna".into(), "bob".into()]);
		anna.metrics.assistant = Some(true);
		commit("anna", "box", &mut anna, &spine).unwrap();

		// Bob's save, from the copy the room wrote him.
		let mut bob = ConversationTree::new("conv".into(), ClientMetrics::default());
		let held = spine.fold();
		bob.nodes = held.get("conv").unwrap().nodes.clone();
		bob.metrics = held.get("conv").unwrap().metrics.clone();
		let idx = bob.add_node(bob.head_idx(), Message::user("bob's turn"));
		bob.set_head(Some(idx));
		commit("bob", "box", &mut bob, &spine).unwrap();

		let folded = spine.fold();
		let conv = folded.get("conv").unwrap();
		let head = conv.head_idx().expect("a head");
		assert_eq!(
			conv.nodes[head].message.content.as_deref(),
			Some("bob's turn"),
			"the member's message is where the room reads"
		);
		let facts = spine.facts();
		let moves: Vec<&str> = facts
			.iter()
			.filter(|fact| matches!(fact.op.op, Op::HeadMoved { .. }))
			.map(|fact| fact.author.as_str())
			.collect();
		assert!(
			moves.iter().all(|author| *author == "anna"),
			"every head move is the conversation's own word: {moves:?}"
		);
		assert_eq!(
			facts.iter().filter(|fact| fact.author == "bob").count(),
			1,
			"and bob says his own words, once"
		);
	}

	/// **A member's watermark never takes the conversation's pen** — the
	/// human's live bug (`c=bobuj_rujos`): two people sent, every door answered
	/// 202, every message landed in the log, and the room's transcript never
	/// gained one; each message hung as a branch off the head that already
	/// stood (`seq` still stepping, `head` still the first word).
	///
	/// The registers are written under the conversation's owner so they are one
	/// sequence (`a_members_save_moves_the_head_below_the_owners_counter`), and
	/// the owner is the **first word's** `user` ([`Owned::user`]). But
	/// [`Op::Seen`]'s `user` is the *member* the watermark belongs to
	/// ([`Op::user`]), and the fold's `Order` sorts facts by `counter` — each
	/// author's own ordinal — so a watermark the order puts first made the owner
	/// read as that member. Every register after it was then written under the
	/// member's counter, below the registers the owner had already written, and
	/// lost the fold's last-writer-wins for good: the head never moved again and
	/// the room read only what stood before the watermark.
	#[test]
	fn a_members_watermark_never_takes_the_conversations_pen() {
		let dir = tmp("owner_watermark");
		let spine: LockedAtomic<Arc<Spine>> = Arc::new(RwLock::new(Arc::new(boot_at(
			&dir.join("tavla.spine.redb"),
		))));
		let writer = Writer::new(spine.clone(), "box".into());

		// Anna has said a lot in **other** conversations: a counter is its
		// author's own, so hers is already high when this room is born.
		let mut elsewhere =
			ConversationTree::new("elsewhere".into(), ClientMetrics::default());
		for words in ["a", "b", "c", "d"] {
			let idx = elsewhere.add_node(elsewhere.head_idx(), Message::user(words));
			elsewhere.set_head(Some(idx));
			commit("anna", "box", &mut elsewhere, &spine.rlock()).unwrap();
		}
		let mut anna = ConversationTree::new("conv".into(), ClientMetrics::default());
		let idx = anna.add_node(None, Message::user("Hi"));
		anna.set_head(Some(idx));
		anna.metrics.members = Some(vec!["anna".into(), "bob".into()]);
		anna.metrics.assistant = Some(false);
		commit("anna", "box", &mut anna, &spine.rlock()).unwrap();
		let word = anna.metrics.head.clone().expect("the first word");

		// Bob reads the room: his watermark is his own counter, well below the
		// owner's — a member who joined after she had said a lot.
		assert!(mark_seen(Some(&writer), "bob", "conv", &word).unwrap());

		// Bob's message, from the copy the room wrote him.
		let held = spine.rlock().fold();
		let mut bob = held.get("conv").unwrap().clone();
		let idx = bob.add_node(bob.head_idx(), Message::user("hello"));
		bob.set_head(Some(idx));
		commit("bob", "box", &mut bob, &spine.rlock()).unwrap();

		let folded = spine.rlock().fold();
		let conv = folded.conversations.get("conv").unwrap();
		let head = conv.tree.head_idx().expect("a head");
		assert_eq!(
			conv.tree.nodes[head].message.content.as_deref(),
			Some("hello"),
			"the member's message is where the room reads"
		);
		assert_eq!(
			conv.user, "anna",
			"the owner is the first word's name, never a watermark's"
		);
	}

	/// **The chain rule's question** (`docs/tavla.md` §4): who spoke above the
	/// anchor — newest first, with the person who said it (the fact's author,
	/// which the folded tree does not carry). The box's own answer is nobody's
	/// question, and an anchor the room no longer reads says nothing at all.
	#[test]
	fn the_chain_rule_sees_who_spoke_above_the_anchor() {
		let dir = tmp("waiting");
		// Keyless on purpose (the watermark test's shape): the facts here are
		// this test's own, and a signing spine refuses them.
		let spine = Spine::open(&dir.join("tavla.spine.redb")).unwrap();
		let first = Message::user("morning");
		let root = node_key(None, "anna", 1, &first);
		let second = node_key(Some(&root), "bob", 1, &Message::user("@lyra and the news?"));
		let facts = vec![
			added("anna", 1, "conv", "anna", None, first, 100),
			Fact::new(
				"anna",
				Stamped::new(2, Op::HeadMoved {
					conversation: "conv".into(),
					user: "anna".into(),
					head: Some(root.clone()),
				}),
			),
		];
		spine.apply_facts(&facts).unwrap();

		// Nothing above the head: nobody is waiting.
		let (_, waiting) = waiting_after(&spine, "conv", Some(&root)).unwrap();
		assert!(waiting.is_empty());

		// Bob's message lands above the anchor.
		let more = vec![
			added(
				"bob",
				1,
				"conv",
				"anna",
				Some(&root),
				Message::user("@lyra and the news?"),
				101,
			),
			Fact::new(
				"bob",
				Stamped::new(2, Op::HeadMoved {
					conversation: "conv".into(),
					user: "anna".into(),
					head: Some(second.clone()),
				}),
			),
		];
		spine.apply_facts(&more).unwrap();

		let (room, waiting) = waiting_after(&spine, "conv", Some(&root)).unwrap();
		assert_eq!(
			room.members.iter().collect::<Vec<_>>(),
			["anna"],
			"a log with no MembersSet is §1's special case"
		);
		assert_eq!(waiting.len(), 1);
		assert_eq!(waiting[0].member, "bob", "the fact's author, not the owner");
		assert_eq!(waiting[0].node, second);
		assert!(
			waiting[0]
				.message
				.content
				.as_deref()
				.unwrap()
				.contains("@lyra")
		);

		// An anchor the room no longer reads is not a licence to answer the
		// whole transcript; a conversation the log never held is nobody's.
		let (_, gone) = waiting_after(&spine, "conv", Some("babad_babad")).unwrap();
		assert!(gone.is_empty());
		assert!(waiting_after(&spine, "elsewhere", None).is_none());

		// And the node carries it too (`ConversationNode::author`): the fold puts
		// the fact's author on the message, so a view, a file and a prompt read
		// who spoke without walking the log.
		let folded = spine.fold();
		let owned = folded.conversations.get("conv").expect("the conversation");
		let idx = owned
			.tree
			.node_by_key(&second)
			.expect("the node the fact landed at");
		assert_eq!(owned.tree.nodes[idx].author, "bob");
	}

	/// **A drop of a middle message leaves the read the drop made, and every
	/// node it kept keeps its key.** The span stays in the log as the branch it
	/// was; the tail is moved, not replayed — the same nodes under the same
	/// keys, which is what a device's log, its read marks and a notice are all
	/// keyed by. A commit that minted fresh keys (or re-hung the tail under the
	/// old head) would put the dropped message back and read as a re-send.
	#[test]
	fn a_middle_drop_moves_the_tail_and_keeps_its_keys() {
		let dir = tmp("commit_drop_middle");
		let spine = boot_at(&dir.join("tavla.spine.redb"));
		let mut tree = ConversationTree::new("conv".into(), ClientMetrics::default());
		let u1 = tree.add_node(None, Message::user("first"));
		let a1 = tree.add_node(Some(u1), Message::assistant(Some("hi".into())));
		let u2 = tree.add_node(Some(a1), Message::user("second"));
		let a2 = tree.add_node(Some(u2), Message::assistant(Some("more".into())));
		let u3 = tree.add_node(Some(a2), Message::user("third"));
		let a3 = tree.add_node(Some(u3), Message::assistant(Some("bye".into())));
		tree.set_head(Some(a3));
		commit("anna", "box", &mut tree, &spine).unwrap();

		let dropped = tree.nodes[u2].key.clone();
		let span = [dropped.clone(), tree.nodes[a2].key.clone()];
		let tail: Vec<String> = [u3, a3]
			.iter()
			.map(|&i| tree.nodes[i].key.clone())
			.collect();
		assert!(tree.drop_message(&dropped));
		assert_eq!(
			tree.nodes[u3].key, tail[0],
			"the live tail is the same node, not a copy"
		);
		commit("anna", "box", &mut tree, &spine).unwrap();

		let folded = spine.fold();
		let conv = folded.get("conv").unwrap();
		let read: Vec<String> = tree_path(conv)
			.iter()
			.map(|&i| conv.nodes[i].message.content.clone().unwrap_or_default())
			.collect();
		assert_eq!(
			read,
			["first", "hi", "third", "bye"],
			"the dropped span is off the read, and nothing after it is re-said"
		);
		let keys: Vec<String> = tree_path(conv)
			.iter()
			.map(|&i| conv.nodes[i].key.clone())
			.collect();
		assert_eq!(
			keys[2..],
			tail,
			"the tail keeps the keys it had — no device re-mounts it"
		);
		assert!(
			span.iter().all(|key| conv.node_by_key(key).is_some()),
			"the dropped span is still in the log, as the branch it left"
		);
		assert_eq!(conv.nodes.len(), 6, "a drop mints no node at all");
		// …and the file a later door loads reads the same way.
		let md = to_markdown(conv).expect("a signed tree writes");
		let reloaded =
			crate::conversation::markdown::from_markdown(&md).expect("the drop's file parses");
		assert_eq!(
			tree_path(&reloaded)
				.iter()
				.map(|&i| reloaded.nodes[i].key.clone())
				.collect::<Vec<_>>(),
			keys,
			"the materialized file is the same read, key for key"
		);
		// …and the file reads the way the live tree wrote it: the continuation
		// is the main line, the dropped span the branch it left.
		let (main, branch) = md
			.split_once("## Branch")
			.expect("the dropped span is a branch");
		assert!(
			main.contains("third") && !main.contains("second"),
			"the read is the main line:\n{main}"
		);
		assert!(
			branch.contains("second"),
			"the dropped thread is the branch"
		);
	}

	/// Dropping the message the conversation ends on leaves the read on the
	/// node before it — and there is no tail to move, so the register and the
	/// op are the whole shape.
	#[test]
	fn a_drop_of_the_last_message_leaves_the_read_before_it() {
		let dir = tmp("commit_drop_last");
		let spine = boot_at(&dir.join("tavla.spine.redb"));
		let mut tree = ConversationTree::new("conv".into(), ClientMetrics::default());
		let u1 = tree.add_node(None, Message::user("first"));
		let a1 = tree.add_node(Some(u1), Message::assistant(Some("hi".into())));
		let u2 = tree.add_node(Some(a1), Message::user("second"));
		tree.set_head(Some(u2));
		commit("anna", "box", &mut tree, &spine).unwrap();

		let dropped = tree.nodes[u2].key.clone();
		assert!(tree.drop_message(&dropped));
		commit("anna", "box", &mut tree, &spine).unwrap();
		let folded = spine.fold();
		let conv = folded.get("conv").unwrap();
		let read: Vec<String> = tree_path(conv)
			.iter()
			.map(|&i| conv.nodes[i].message.content.clone().unwrap_or_default())
			.collect();
		assert_eq!(read, ["first", "hi"]);
		assert_eq!(conv.nodes.len(), 3, "the dropped message is still a node");
	}

	/// **A message that landed after the drop's tail is not buried.** It hangs
	/// off the tail, so the move carries it; the drop's read stands only where
	/// the log's own read was inside the span it took out. Here the drop is
	/// even applied after the newer head (a lower counter belongs to the
	/// message) — the read still ends at the newer message.
	#[test]
	fn a_message_after_the_dropped_tail_is_not_buried() {
		let u1 = Message::user("first");
		let k1 = node_key(None, "anna", 1, &u1);
		let a1 = Message::assistant(Some("hi".into()));
		let k2 = node_key(Some(&k1), "box", 1, &a1);
		let u2 = Message::user("second");
		let k3 = node_key(Some(&k2), "anna", 2, &u2);
		let a2 = Message::assistant(Some("more".into()));
		let k4 = node_key(Some(&k3), "box", 2, &a2);
		let u3 = Message::user("third");
		let k5 = node_key(Some(&k4), "anna", 3, &u3);
		let u4 = Message::user("fourth");
		let k6 = node_key(Some(&k5), "anna", 4, &u4);

		let facts = vec![
			added("anna", 1, "conv", "anna", None, u1, 100),
			added("box", 1, "conv", "anna", Some(&k1), a1, 110),
			added("anna", 2, "conv", "anna", Some(&k2), u2, 120),
			added("box", 2, "conv", "anna", Some(&k3), a2, 130),
			added("anna", 3, "conv", "anna", Some(&k4), u3, 140),
			head(1, "anna", Some(&k5)),
			// A message that landed after the tail, and the head its save moved.
			added("anna", 4, "conv", "anna", Some(&k5), u4, 150),
			head(5, "anna", Some(&k6)),
			// The drop of the second question, written after both.
			Fact::new(
				"anna",
				Stamped::new(6, Op::MessageDropped {
					conversation: "conv".into(),
					user: "anna".into(),
					node: k3.clone(),
					parent: Some(k2.clone()),
					tail: vec![k5.clone()],
					head: Some(k5.clone()),
				}),
			),
		];
		let folded = fold_conversations(&facts);
		let conv = folded.get("conv").unwrap();
		let read: Vec<(&str, String)> = tree_path(conv)
			.iter()
			.map(|&i| {
				(
					conv.nodes[i].message.content.as_deref().unwrap_or_default(),
					conv.nodes[i].key.clone(),
				)
			})
			.collect();
		assert_eq!(
			read,
			[("first", k1), ("hi", k2), ("third", k5), ("fourth", k6)],
			"the span is out, the tail and the message after it read in order"
		);
		assert!(
			conv.node_by_key(&k3).is_some() && conv.node_by_key(&k4).is_some(),
			"the dropped span is still in the log"
		);
	}

	/// **A drop's keys are remapped with the head's.** A save that rekeys the
	/// nodes a drop names must rekey the drop too (`commit`'s `remap`): the
	/// pre-rekey key then names nothing in the log, and the fold still moves
	/// the same tail the live tree moved — the continuation on the read, the
	/// span on the branch — under the keys the log actually holds.
	#[test]
	fn a_dropped_key_is_remapped_with_the_head() {
		let dir = tmp("commit_drop_remap");
		let spine = boot_at(&dir.join("tavla.spine.redb"));
		let mut tree = ConversationTree::new("conv".into(), ClientMetrics::default());
		let u1 = tree.add_node(None, Message::user("first"));
		let a1 = tree.add_node(Some(u1), Message::assistant(Some("hi".into())));
		let u2 = tree.add_node(Some(a1), Message::user("second"));
		let a2 = tree.add_node(Some(u2), Message::assistant(Some("more".into())));
		let u3 = tree.add_node(Some(a2), Message::user("third"));
		let a3 = tree.add_node(Some(u3), Message::assistant(Some("bye".into())));
		tree.set_head(Some(a3));

		let stale = tree.nodes[u2].key.clone();
		assert!(tree.drop_message(&stale));
		commit("anna", "box", &mut tree, &spine).unwrap();

		let tail: Vec<String> = [u3, a3]
			.iter()
			.map(|&i| tree.nodes[i].key.clone())
			.collect();
		assert_ne!(tree.nodes[u2].key, stale, "the span's node was rekeyed");
		let folded = spine.fold();
		let conv = folded.get("conv").unwrap();
		assert!(
			conv.node_by_key(&stale).is_none(),
			"the pre-rekey key the drop named names nothing in the log"
		);
		let read: Vec<usize> = tree_path(conv);
		assert_eq!(
			read
				.iter()
				.map(|&i| conv.nodes[i].key.clone())
				.collect::<Vec<_>>()[2..],
			tail,
			"the tail the drop moved is on the read, under the log's keys"
		);
		let md = to_markdown(conv).expect("a signed tree writes");
		let (main, branch) = md
			.split_once("## Branch")
			.expect("the dropped span is a branch");
		assert!(
			main.contains("third") && !main.contains("second"),
			"the read is the main line:\n{main}"
		);
		assert!(
			branch.contains("second"),
			"the dropped thread is the branch:\n{branch}"
		);
	}

	/// **R17's reachability: a drop written by the same save that mints the
	/// log's keys still lands.**
	///
	/// The tree carries the keys it was built with — a box that lost its spine
	/// and answers off the file alone, or any tree loaded before the log holds
	/// it — so `drop_message` records the pre-rekey spelling. The commit that
	/// first writes the conversation rekeys every node; unless the drop's keys
	/// go through the same map as the head, the fold's drop application misses
	/// and the moved tail slides back behind the span the person took out.
	#[test]
	fn a_drop_written_while_the_log_holds_no_keys_still_lands() {
		let dir = tmp("commit_drop_rekey");
		let spine = boot_at(&dir.join("tavla.spine.redb"));
		let mut tree = ConversationTree::new("conv".into(), ClientMetrics::default());
		let u1 = tree.add_node(None, Message::user("first"));
		let a1 = tree.add_node(Some(u1), Message::assistant(Some("hi".into())));
		let u2 = tree.add_node(Some(a1), Message::user("second"));
		let a2 = tree.add_node(Some(u2), Message::assistant(Some("more".into())));
		let u3 = tree.add_node(Some(a2), Message::user("third"));
		let a3 = tree.add_node(Some(u3), Message::assistant(Some("bye".into())));
		tree.set_head(Some(a3));

		// A middle span is dropped before the log has ever heard of this
		// conversation, so the drop names the tree's own (mint) keys.
		let dropped = tree.nodes[u2].key.clone();
		assert!(tree.drop_message(&dropped));
		commit("anna", "box", &mut tree, &spine).unwrap();

		let folded = spine.fold();
		let conv = folded.get("conv").unwrap();
		let read: Vec<String> = tree_path(conv)
			.iter()
			.map(|&i| conv.nodes[i].message.content.clone().unwrap_or_default())
			.collect();
		assert_eq!(
			read,
			["first", "hi", "third", "bye"],
			"the drop's span is off the read, and the tail follows it"
		);
		// The file is rendered from the fold, so the ordering matters: the
		// continuation is the main line and the dropped span is the branch.
		let md = to_markdown(conv).expect("a signed tree writes");
		let (main, branch) = md
			.split_once("## Branch")
			.expect("the dropped span is a branch");
		assert!(
			main.contains("third") && !main.contains("second"),
			"the read is the main line:\n{main}"
		);
		assert!(
			branch.contains("second"),
			"the dropped thread is the branch:\n{branch}"
		);
	}

	/// The head path's node indices.
	fn tree_path(tree: &ConversationTree) -> Vec<usize> {
		tree.head_idx().map(|h| tree.path_to(h)).unwrap_or_default()
	}
}
