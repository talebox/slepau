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
//! **Nothing here trims.** The log's front stays until cutover gates
//! `oplog_trim` (`docs/family_services.md`, checklist 7); a dataset's whole
//! history is what a late joiner's first union is built from.

use std::{
	collections::{BTreeMap, BTreeSet},
	fs,
	path::{Path, PathBuf},
	sync::{Arc, OnceLock, RwLock},
};

use common::{
	federation::Doc,
	init::write_atomic,
	proquint::Proquint,
	spine::{Fact, FactKey, Fold, Schema},
	utils::{LockRecover, LockedAtomic},
};
use log::info;
use redb::{ReadTransaction, WriteTransaction};
use serde::{Deserialize, Serialize};

use super::{
	markdown::to_markdown,
	tree::{ClientMetrics, ConversationNode, ConversationTree},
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
/// messages, the three registers, and the tombstone.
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
}

impl Op {
	/// The conversation this op is about.
	pub fn conversation(&self) -> &str {
		match self {
			Op::MessageAdded { conversation, .. }
			| Op::HeadMoved { conversation, .. }
			| Op::TitleSet { conversation, .. }
			| Op::EffortSet { conversation, .. }
			| Op::ConversationDeleted { conversation, .. } => conversation,
		}
	}

	/// The person whose transcript this op is about.
	pub fn user(&self) -> &str {
		match self {
			Op::MessageAdded { user, .. }
			| Op::HeadMoved { user, .. }
			| Op::TitleSet { user, .. }
			| Op::EffortSet { user, .. }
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

/// One conversation as the fold holds it: whose it is, and the tree.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Owned {
	/// The person whose transcript this is — the first word's `user`, so
	/// every replica places the file in the same folder.
	pub user: String,
	pub tree: ConversationTree,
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
/// order, so the last word wins. `seq` — the view counter a device compares
/// — is the number of facts the conversation holds, recomputed here and
/// never a fact; `first_seen`/`last_seen`/`turn_count` derive from the
/// message payload times.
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

		let user = group[0].op.op.user().to_string();
		let tree = tree_from(&group);
		folded
			.conversations
			.insert(id.to_string(), Owned { user, tree });
	}
	folded
}

/// One conversation's ordered facts to its tree: nodes attached by parent
/// key, metrics derived from the same set.
fn tree_from(group: &[&Fact<Stamped>]) -> ConversationTree {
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
			message: message.clone(),
			timestamp: *at,
		});
	}
	for (idx, parent) in links.iter().enumerate() {
		if let Some(parent) = parent
			&& let Some(&pid) = index_by_key.get(parent)
		{
			nodes[idx].parent_id = Some(pid);
			nodes[pid].children.push(idx);
		}
	}

	// The registers, in the same order, so the last word is the one held.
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
			Op::HeadMoved { head, .. } => metrics.head = head.clone(),
			Op::TitleSet { title, .. } => metrics.title = title.clone(),
			Op::EffortSet { effort, used, .. } => {
				metrics.effort = effort.clone();
				metrics.effort_used = used.clone();
			},
			Op::ConversationDeleted { .. } => {},
		}
	}

	ConversationTree {
		id: group[0].op.op.conversation().to_string(),
		metrics,
		nodes,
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
/// `fresh` is the batch an adoption just landed; its `(user, conversation)`
/// pairs are what changed. A conversation the fold holds is rendered whole
/// and written only when the bytes differ from the file's, so a re-delivery
/// (which lands nothing, and therefore never reaches here) and a repair pass
/// are both no-ops. A conversation the fold no longer holds is deleted: the
/// tombstone became this file's absence. Answers how many files changed.
///
/// The log is the truth and the file is its view: a failure here is an
/// error the caller may log, not a reason to unland the facts — a re-fold
/// re-materializes.
pub fn materialize(
	fresh: &[Fact<Stamped>],
	folded: &Folded,
	dir: &Path,
) -> Result<usize, String> {
	let mut affected: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
	for fact in fresh {
		affected
			.entry(fact.op.op.user())
			.or_default()
			.insert(fact.op.op.conversation());
	}

	let mut changed = 0;
	for (user, ids) in affected {
		if !path_component(user) {
			return Err(format!(
				"'{user}' isn't a username a transcript can live under."
			));
		}
		for id in ids {
			if !path_component(id) {
				return Err(format!(
					"'{id}' isn't a conversation id a file can be named."
				));
			}
			let owner = folded
				.conversations
				.get(id)
				.map_or(user, |owned| owned.user.as_str());
			let path = conversation_path(dir, owner, id);
			match folded.conversations.get(id) {
				Some(owned) => {
					let markdown = to_markdown(&owned.tree);
					if fs::read_to_string(&path).ok().as_deref() == Some(markdown.as_str()) {
						continue;
					}
					if let Some(parent) = path.parent() {
						fs::create_dir_all(parent)
							.map_err(|e| format!("Couldn't make {parent:?}: {e}"))?;
					}
					write_atomic(&path, markdown.as_bytes())
						.map_err(|e| format!("Couldn't write {path:?}: {e}"))?;
					changed += 1;
				},
				None => match fs::remove_file(&path) {
					Ok(()) => changed += 1,
					Err(e) if e.kind() == std::io::ErrorKind::NotFound => {},
					Err(e) => return Err(format!("Couldn't remove {path:?}: {e}")),
				},
			}
		}
	}
	Ok(changed)
}

/// **The repair entry point**: every conversation the fold holds, written
/// only where the file differs. What a boot runs to heal a crash between an
/// adoption's log commit and its file writes. It never deletes — a file no
/// fact speaks for (a pre-spine conversation) survives exactly as it
/// stands, which is also what first boot empty means.
pub fn materialize_all(folded: &Folded, dir: &Path) -> Result<usize, String> {
	let mut changed = 0;
	for (id, owned) in &folded.conversations {
		if !path_component(&owned.user) || !path_component(id) {
			return Err(format!("'{id}' can't be a transcript file's name."));
		}
		let path = conversation_path(dir, &owned.user, id);
		let markdown = to_markdown(&owned.tree);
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
	Ok(changed)
}

/// Where tavla's spine lives: in the service's data folder, beside the
/// `conversations/` and `users/` trees it materializes.
pub fn path() -> PathBuf { crate::config::data_dir().join("tavla.spine.redb") }

/// **The box's local writer**: the spine every save commits through, and
/// the name its answers are authored under. Installed once at boot, and only
/// when the box has a node key — a keyless spine is the tests' shape, and a
/// box with no identity cannot author the assistant's half of a transcript.
/// The handle is the *same* one the union relay holds, so a save and an
/// adoption can never interleave their fold-and-write.
static LOCAL: OnceLock<(LockedAtomic<Arc<Spine>>, String)> = OnceLock::new();

/// Makes `spine` the log local writes commit through, and names the box
/// [`commit`] authors its answers under ([`Doc::node_name`] of the key that
/// signs its facts). A no-op when a writer is already installed.
pub fn install(spine: LockedAtomic<Arc<Spine>>, box_name: String) {
	LOCAL.set((spine, box_name)).ok();
}

/// The local writer, when this box has one — what `save_conversation` and
/// `delete_conversation` take the write lock through before they write.
pub(crate) fn local() -> Option<(LockedAtomic<Arc<Spine>>, String)> {
	LOCAL
		.get()
		.map(|(spine, name)| (spine.clone(), name.clone()))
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
pub fn commit(
	user: &str,
	box_name: &str,
	tree: &mut ConversationTree,
	spine: &Spine,
) -> Result<(usize, Folded), String> {
	let folded = spine.fold();
	let known: BTreeSet<String> = folded
		.conversations
		.get(&tree.id)
		.map(|owned| {
			owned
				.tree
				.nodes
				.iter()
				.map(|node| node.key.clone())
				.collect()
		})
		.unwrap_or_default();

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
				user: user.to_string(),
				node: key.clone(),
				parent,
				message: tree.nodes[idx].message.clone(),
				at: tree.nodes[idx].timestamp,
			}));
		tree.nodes[idx].key = key.clone();
		remap.insert(old_key, key);
		landed += 1;
	}

	// The head may name the very node this commit rekeyed.
	if let Some(old) = tree.metrics.head.clone()
		&& let Some(new) = remap.get(&old)
	{
		tree.metrics.head = Some(new.clone());
	}

	// The registers, as the person's words: emitted only where the live tree
	// and the log disagree, so a save that moved nothing adds nothing.
	let held = folded.conversations.get(&tree.id);
	let held_head = held.and_then(|owned| owned.tree.metrics.head.clone());
	let held_title = held.and_then(|owned| owned.tree.metrics.title.clone());
	let (held_effort, held_used) = held.map_or((None, None), |owned| {
		(
			owned.tree.metrics.effort.clone(),
			owned.tree.metrics.effort_used.clone(),
		)
	});
	let mut registers: Vec<Op> = Vec::new();
	if tree.metrics.head != held_head {
		registers.push(Op::HeadMoved {
			conversation: tree.id.clone(),
			user: user.to_string(),
			head: tree.metrics.head.clone(),
		});
	}
	if tree.metrics.title != held_title {
		registers.push(Op::TitleSet {
			conversation: tree.id.clone(),
			user: user.to_string(),
			title: tree.metrics.title.clone(),
		});
	}
	if tree.metrics.effort != held_effort || tree.metrics.effort_used != held_used {
		registers.push(Op::EffortSet {
			conversation: tree.id.clone(),
			user: user.to_string(),
			effort: tree.metrics.effort.clone(),
			used: tree.metrics.effort_used.clone(),
		});
	}
	for op in registers {
		let counter = next_counter(spine, &mut counters, user);
		by_author
			.entry(user.to_string())
			.or_default()
			.push(Stamped::new(counter, op));
		landed += 1;
	}

	for (author, ops) in by_author {
		spine.try_commit((), ops, &author, true)?;
	}
	// A landed batch moved the log, so the fold has to be taken again; a
	// no-op save's first fold is still the current state.
	if landed == 0 {
		return Ok((0, folded));
	}
	Ok((landed, spine.fold()))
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
/// from here on carries a proof (`docs/family_cutover.md` §2). A `K_NODE`
/// in reach that is unreadable is neither shape — a keyless test spine or a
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

/// Opens tavla's spine at `path`, signs it with `K_NODE` when the box has
/// one, and writes the initialized marker on a fresh file. No recovery
/// ladder — there is no savefile to import, because the plan's first boot is
/// empty and the markdown files are this fold's view, not its input. Answers
/// the box's name when a key was installed.
fn open_signed(path: &Path) -> (Spine, Option<String>) {
	let spine = Spine::open(path)
		.unwrap_or_else(|e| panic!("Couldn't open tavla's spine at {path:?}: {e}"));
	let name = sign_facts_at(&spine, Path::new(pool::K_NODE.as_str()));
	if !spine.initialized() {
		spine
			.import(&Folded::default())
			.unwrap_or_else(|e| panic!("Couldn't initialize tavla's spine at {path:?}: {e}"));
	}
	(spine, name)
}

/// [`open_signed`] at a caller's path — the tests' shape.
pub fn boot_at(path: &Path) -> Spine { open_signed(path).0 }

/// [`open_signed`] at the box's own path: installs the local writer when the
/// box has a key, then runs the repair pass — every conversation the log
/// holds is materialized where it is missing or stale. Answers the one lock
/// handle both the local writer and the union relay hold.
pub fn boot() -> LockedAtomic<Arc<Spine>> {
	let (spine, name) = open_signed(&path());
	let spine: LockedAtomic<Arc<Spine>> = Arc::new(RwLock::new(Arc::new(spine)));
	if let Some(name) = name {
		install(spine.clone(), name);
	}
	match materialize_all(&spine.rlock().fold(), &crate::config::data_dir()) {
		Ok(0) => {},
		Ok(n) => info!("Materialized {n} transcript file(s) from the spine."),
		Err(why) => log::warn!("Couldn't repair the transcript files from the spine: {why}"),
	}
	spine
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

	/// Boot opens, initializes and (where the test process has no `K_NODE`)
	/// stays keyless; the fresh spine folds to nothing.
	#[test]
	fn boot_opens_and_initializes_a_spine() {
		let dir = tmp("boot");
		let spine = boot_at(&dir.join("tavla.spine.redb"));
		assert!(spine.initialized());
		assert!(spine.fold().conversations.is_empty());
	}

	/// **The box key rides boot** (`docs/family_cutover.md` §2): with a
	/// `K_NODE` in reach the spine signs what it commits and refuses an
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

	/// A drop replays the tail onto fresh nodes; the replays are new facts,
	/// and the old thread stays exactly where it was.
	#[test]
	fn a_dropped_message_replays_onto_new_facts() {
		let dir = tmp("commit_drop");
		let spine = boot_at(&dir.join("tavla.spine.redb"));
		let mut tree = ConversationTree::new("conv".into(), ClientMetrics::default());
		let first = tree.add_node(None, Message::user("first"));
		let answer = tree.add_node(Some(first), Message::assistant(Some("hi".into())));
		let second = tree.add_node(Some(answer), Message::user("second"));
		tree.set_head(Some(second));
		commit("anna", "box", &mut tree, &spine).unwrap();

		let dropped = tree.nodes[first].key.clone();
		assert!(tree.drop_message(&dropped));
		assert_eq!(
			commit("anna", "box", &mut tree, &spine).unwrap().0,
			2,
			"the replay and the head it moved"
		);
		let folded = spine.fold();
		let conv = folded.get("conv").unwrap();
		assert_eq!(conv.nodes.len(), 4, "three facts and the replay");
		assert!(
			conv.nodes.iter().any(|node| node.key == dropped),
			"the old thread is still in the log"
		);
	}
}
