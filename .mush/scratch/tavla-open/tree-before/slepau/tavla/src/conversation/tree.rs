use std::{
	collections::BTreeSet,
	time::{SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};

use super::proquint::u16_to_proquint;
use crate::types::{Message, Role};

#[derive(Debug, Serialize, Deserialize, Clone, Default)]
pub struct ClientMetrics {
	pub from: Option<String>,
	pub to: Option<String>,
	pub first_seen: u64,
	pub last_seen: u64,
	pub turn_count: u32,
	pub branch_count: u32,
	/// Last injected situational context (e.g. time bucket), so we only
	/// re-inject when something changed. `None` = never injected.
	pub last_context: Option<String>,
	/// Reasoning effort this conversation runs at (`off`, `high`, `max`, or
	/// whatever the upstream accepts). It lives here, not on a device: a
	/// changed effort re-renders the prompt prefix upstream and throws the
	/// KV cache away, so two devices disagreeing about it would re-process
	/// the whole conversation on every swap. `None` = the user's default.
	pub effort: Option<String>,
	/// The effort the last turn actually ran with. Differs from `effort`
	/// between a change and the next turn — that gap is the "next reply
	/// re-reads the whole chat" warning, computed the same on every device.
	pub effort_used: Option<String>,
	/// Key of the node the conversation currently ends at: the leaf every
	/// device sees, and the one the next turn continues from. Forks and
	/// dropped messages move it; the branches they leave behind stay in the
	/// tree. `None` when nothing has recorded one — a tree nobody has saved a
	/// head for, or a head cleared by dropping the visible conversation empty
	/// — resolved to the newest leaf by [`ConversationTree::head_idx`].
	pub head: Option<String>,
	/// A name the user gave the conversation. `None` = the sidebar shows
	/// the first thing they asked ([`crate::conversation::view::title`]).
	pub title: Option<String>,
	/// **The room's people** (`docs/tavla.md` §1) — the `MembersSet` the log
	/// last holds, in the canonical order (sorted, no duplicates). `None` — a
	/// tree nobody has set, which is a one-to-one — reads as the special case:
	/// the owner alone, box in ([`ClientMetrics::room`]).
	pub members: Option<Vec<String>>,
	/// Whether the box is in the room: it answers a mention when it is
	/// (`docs/tavla.md` §0). `None` reads as the special case, `true`.
	pub assistant: Option<bool>,
	/// Version of the file: bumped by every save
	/// (`conversation::save_conversation`). Every view carries it, so a
	/// device can tell a stale view from a fresh one without comparing text.
	pub seq: u64,
}

impl ClientMetrics {
	/// **The room this file says** (`docs/tavla.md` §1), resolved: the people
	/// in the canonical order, and the box's place among them. A file that
	/// says nothing about a room — a one-to-one, and every tree nobody has set
	/// — reads as the special case: `owner` alone, with the box in it.
	pub fn room(&self, owner: &str) -> Room {
		let fallback = Room::of(owner);
		Room {
			members: self
				.members
				.as_ref()
				.map_or(fallback.members, |names| Room::canonical(names)),
			assistant: self.assistant.unwrap_or(fallback.assistant),
		}
	}
}

/// **A room** (`docs/tavla.md` §1): the people a conversation's transcript
/// lives with, and whether the box is one of them. The register's two fields,
/// resolved — names in the canonical order a `MembersSet` is written and
/// compared in, and §1's special case spelled out rather than implied.
///
/// A name that can't be a folder is refused where files are written
/// (`conversation::spine::materialize`), not here: the fold is a function of
/// the facts it is handed, whatever they say.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Room {
	/// Who is in it.
	pub members: BTreeSet<String>,
	/// Whether the box is in it.
	pub assistant: bool,
}

impl Room {
	/// §1's special case: `owner` alone, with the box in it. What a log that
	/// holds no `MembersSet` reads as — the rule, never a compat reader.
	pub fn of(owner: &str) -> Self {
		Self {
			members: BTreeSet::from([owner.to_string()]),
			assistant: true,
		}
	}

	/// The canonical order a `MembersSet` is written and compared in: sorted,
	/// no duplicates, so two replicas read one list out of two spellings.
	pub fn canonical(names: &[String]) -> BTreeSet<String> {
		names.iter().cloned().collect()
	}
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct ConversationNode {
	pub id: usize,
	/// Stable identifier, unique within the conversation and preserved across
	/// save/load. `id` is a vector index and gets reassigned when a tree is
	/// re-read from markdown, so anything outside the process (clients, links
	/// into the transcript) must refer to nodes by `key`.
	pub key: String,
	pub parent_id: Option<usize>,
	pub children: Vec<usize>,
	/// **Who said it** (`docs/tavla.md` §0): the fact's author — a person's
	/// username, or the box's own name for the assistant's words. It rides
	/// the node so a room reads who said what without the log, and the file
	/// carries it ([`super::markdown::to_markdown`]) so the file does too.
	///
	/// Empty is the honest "nobody said": a node a door has just added is
	/// filled in by the save ([`super::spine::commit`]), and a box with no log
	/// writes the box's own words unsigned. Every other line is signed — a
	/// person's by the door that took it — and a file that leaves a person's
	/// line nameless is not read at all ([`super::markdown::from_markdown`]).
	#[serde(default)]
	pub author: String,
	pub message: Message,
	pub timestamp: u64,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct ConversationTree {
	pub id: String, // Filename (proquint)
	pub metrics: ClientMetrics,
	pub nodes: Vec<ConversationNode>,
	/// **The drops this load made that the log has not heard yet**
	/// ([`Self::drop_message`]): what a save must write down for the shape to
	/// survive the fold. A file never carries one — the log is where a drop
	/// becomes durable ([`super::spine`]).
	#[serde(default, skip_serializing_if = "Vec::is_empty")]
	pub dropped: Vec<Dropped>,
}

/// **One message taken out of the read**, as [`ConversationTree::drop_message`]
/// left the tree.
///
/// The log writes it as an `Op::MessageDropped`: the nodes keep every key they
/// had (a fact is never taken back), and only where the read goes moves.
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Dropped {
	/// Key of the span's first node: the message the person dropped.
	pub node: String,
	/// Key of the node the tail hangs under — the node before the span, or
	/// `None` when the span began the conversation.
	pub parent: Option<String>,
	/// The keys that followed the span, in order: the tail as it was re-hung.
	pub tail: Vec<String>,
	/// Where the conversation reads afterwards: the tail's last node, or
	/// `parent` when the span ran to the end.
	pub head: Option<String>,
}

impl ConversationTree {
	pub fn new(id: String, metrics: ClientMetrics) -> Self {
		Self {
			id,
			metrics,
			nodes: Vec::new(),
			dropped: Vec::new(),
		}
	}

	/// Mint a node key that is free in this tree.
	///
	/// Keys are handed out sequentially from the node count, so they read in
	/// creation order; the loop only matters for trees loaded from a file whose
	/// keys were minted in a different order (or hand-edited).
	pub fn mint_key(&self) -> String {
		let mut n = self.nodes.len() as u16;
		loop {
			let key = u16_to_proquint(n);
			if !self.nodes.iter().any(|node| node.key == key) {
				return key;
			}
			n = n.wrapping_add(1);
		}
	}

	pub fn node_by_key(&self, key: &str) -> Option<usize> {
		self.nodes.iter().position(|n| n.key == key)
	}

	/// **A reply to nothing is no reference** (`Message::reply_to`): a key that
	/// names no node in this tree — a client's typo, an id from another chat — is
	/// cleared here, where the tree is in hand, rather than saved and read as a
	/// dangling pointer forever. Answers the key it dropped, so the door that
	/// asked can say so in the box's log; the turn is never refused — the words
	/// still arrive, only the pointer goes.
	///
	/// **One home, both doors**: a turn's message arrives through
	/// `proxy::chat_endpoint`, a room's non-mention message through
	/// `ends::post_message`, and a reference is a reference on either.
	///
	/// A key that starts valid and dangles *later* — its target deleted, or left
	/// behind by an edit — is not a door's business: the file keeps what it was
	/// told (a fact is not taken back), the view says `gone` about it
	/// (`view::project`), and the prompt writes no clause (`proxy::inject_params`).
	pub fn drop_a_reply_to_nothing(&self, msg: &mut Message) -> Option<String> {
		if msg.role != Role::User {
			return None;
		}
		let key = msg.reply_to.clone()?;
		if self.node_by_key(&key).is_some() {
			return None;
		}
		msg.reply_to = None;
		Some(key)
	}

	pub fn add_node(&mut self, parent_id: Option<usize>, message: Message) -> usize {
		// Check for existing identical child to prevent spurious branching
		if let Some(pid) = parent_id {
			if pid < self.nodes.len() {
				for &child_idx in &self.nodes[pid].children {
					if same_node(&self.nodes[child_idx].message, &message) {
						return child_idx;
					}
				}
			}
		} else {
			// Check roots
			for (idx, node) in self.nodes.iter().enumerate() {
				if node.parent_id.is_none() && same_node(&node.message, &message) {
					return idx;
				}
			}
		}

		let id = self.nodes.len();
		let key = self.mint_key();
		let now = SystemTime::now()
			.duration_since(UNIX_EPOCH)
			.unwrap()
			.as_secs();
		let node = ConversationNode {
			id,
			key,
			parent_id,
			children: Vec::new(),
			// A door says who spoke ([`ConversationNode::author`]); a tree
			// built by hand says nothing, which reads as §1's special case.
			author: String::new(),
			message: message.clone(),
			timestamp: now,
		};
		self.nodes.push(node);

		if let Some(pid) = parent_id
			&& pid < self.nodes.len()
		{
			// Heuristic: If we are adding a new node to a parent that ALREADY has children,
			// and we didn't return early (meaning this new node is unique),
			// then we are creating a new branch.
			if !self.nodes[pid].children.is_empty() {
				self.metrics.branch_count += 1;
			}
			self.nodes[pid].children.push(id);
		}

		// Update turn count
		if message.role == Role::User {
			self.metrics.turn_count += 1;
		}

		id
	}

	pub fn find_leaf_for_history(&self, messages: &[Message]) -> Option<usize> {
		self.match_history(messages).0
	}

	/// Match a client-supplied history against the tree, returning the deepest
	/// matching node and how many of `messages` it consumed.
	///
	/// Clients only echo back user/assistant *content*, so the tree holds nodes
	/// the client never sent back (tool calls and results), and one displayed
	/// assistant message can span several assistant nodes: the model may emit
	/// text before each tool call and the client shows the concatenation. Both
	/// cases are matched here, so a follow-up turn re-attaches to the branch
	/// that holds the tool results instead of forking off an earlier node —
	/// which would drop everything gathered and make the model redo the work.
	pub fn match_history(&self, messages: &[Message]) -> (Option<usize>, usize) {
		if messages.is_empty() || self.nodes.is_empty() {
			return (None, 0);
		}

		// Find root match
		let Some(mut current_idx) = self
			.nodes
			.iter()
			.position(|n| n.parent_id.is_none() && messages_match(&n.message, &messages[0]))
		else {
			return (None, 0);
		};

		let mut msg_cursor = 1;

		while msg_cursor < messages.len() {
			let target_msg = &messages[msg_cursor];

			// Check children of current_idx
			let found = self.nodes[current_idx]
				.children
				.iter()
				.copied()
				.find(|&child_idx| messages_match(&self.nodes[child_idx].message, target_msg));

			if let Some(child) = found {
				current_idx = child;
				msg_cursor += 1;
			} else if let Some(descendant) =
				self.find_skippable_descendant(current_idx, target_msg)
			{
				// No direct child matches. Check for "Skipped Tool Calls" scenario.
				current_idx = descendant;
				msg_cursor += 1;
			} else if let Some(chain_end) =
				self.find_assistant_chain_end(current_idx, target_msg)
			{
				// Assistant text split across a tool chain. The match may land on a
				// node that *declares* tool calls (its text was the last thing the
				// client saw); continuing there would splice the next message
				// between a call and its result, so walk past the tool traffic.
				current_idx = self.ephemeral_leaf(chain_end);
				msg_cursor += 1;
			} else {
				break;
			}
		}

		// The last matched message may be followed by tool traffic the client
		// cannot echo back: a turn that ended in a tool call, or was interrupted
		// between a call and its result, leaves nothing for the client to send.
		// Attaching here would fork above that traffic and drop everything the
		// turn gathered, so continue past it first.
		current_idx = self.ephemeral_leaf(current_idx);

		(Some(current_idx), msg_cursor)
	}

	/// Follow the newest child while it is tool traffic, i.e. skip to the end of
	/// an unfinished tool chain without ever crossing into a sibling answer.
	fn ephemeral_leaf(&self, idx: usize) -> usize {
		let mut curr = idx;
		while let Some(&next) = self.nodes[curr]
			.children
			.iter()
			.filter(|&&c| is_skippable(&self.nodes[c].message))
			.max()
		{
			curr = next;
		}
		curr
	}

	/// Resolve an anchored insertion point: the end of the newest chain below
	/// `idx`, stopping before the next user turn.
	///
	/// Clients anchor at the deepest node they know about. Anything below that is
	/// the remainder of the same turn — tool calls, results, and the partial
	/// answer of a turn the user stopped — all of which the next request should
	/// continue from, not fork above. A user message below the anchor means a
	/// *later* turn the client didn't know about; a client that wanted to
	/// continue after it would have anchored there, so stop.
	///
	/// Forking is never implicit here: clients that mean to branch (edit, retry,
	/// delete) say so with `Anchor::branch`.
	pub fn resume_leaf(&self, idx: usize) -> usize {
		let mut curr = idx;
		while let Some(&next) = self.nodes[curr]
			.children
			.iter()
			.filter(|&&c| self.nodes[c].message.role != Role::User)
			.max()
		{
			curr = next;
		}
		curr
	}

	fn find_skippable_descendant(
		&self,
		start_idx: usize,
		target: &Message,
	) -> Option<usize> {
		let mut queue = self.nodes[start_idx].children.clone();

		while !queue.is_empty() {
			let curr = queue.remove(0);
			let node = &self.nodes[curr];

			if messages_match(&node.message, target) {
				return Some(curr);
			}

			if is_skippable(&node.message) {
				// Continue searching down this branch
				queue.extend_from_slice(&node.children);
			}
		}

		None
	}

	/// One assistant message as the client shows it can span several tree nodes:
	/// the model may emit text before each tool call, and the client concatenates
	/// all of it into a single message. Walk descendants (through tool traffic,
	/// never across a user turn) accumulating assistant text, and return the node
	/// at which the accumulation equals `target`'s content.
	fn find_assistant_chain_end(
		&self,
		start_idx: usize,
		target: &Message,
	) -> Option<usize> {
		if target.role != Role::Assistant {
			return None;
		}
		let want = target.content.as_deref().filter(|c| !c.is_empty())?;

		let mut stack: Vec<(usize, String)> = self.nodes[start_idx]
			.children
			.iter()
			.rev()
			.map(|&c| (c, String::new()))
			.collect();

		while let Some((idx, mut acc)) = stack.pop() {
			let msg = &self.nodes[idx].message;
			if msg.role == Role::User {
				// A chain never spans turns.
				continue;
			}
			if msg.role == Role::Assistant
				&& let Some(content) = &msg.content
			{
				acc.push_str(content);
			}
			if !want.starts_with(&acc) {
				// This branch diverged from the text the client showed.
				continue;
			}
			if acc == want && msg.role == Role::Assistant {
				return Some(idx);
			}
			for &child in self.nodes[idx].children.iter().rev() {
				stack.push((child, acc.clone()));
			}
		}

		None
	}

	pub fn get_history(&self, leaf_idx: usize) -> Vec<Message> {
		self
			.path_to(leaf_idx)
			.into_iter()
			.map(|idx| self.nodes[idx].message.clone())
			.collect()
	}

	/// Node indices from the root down to `leaf_idx`, inclusive.
	pub fn path_to(&self, leaf_idx: usize) -> Vec<usize> {
		let mut path = Vec::new();
		let mut curr = Some(leaf_idx);
		while let Some(idx) = curr {
			path.push(idx);
			curr = self.nodes[idx].parent_id;
		}
		path.reverse();
		path
	}

	/// The newest leaf: from the newest root, the newest child all the way
	/// down. What a tree with no head recorded means by "the end".
	pub fn newest_leaf(&self) -> Option<usize> {
		let mut curr = self
			.nodes
			.iter()
			.filter(|n| n.parent_id.is_none())
			.map(|n| n.id)
			.max()?;
		while let Some(&next) = self.nodes[curr].children.iter().max() {
			curr = next;
		}
		Some(curr)
	}

	/// Where the conversation currently ends: the recorded head when it names
	/// a node that exists, else the newest leaf. `None` only for an empty tree.
	pub fn head_idx(&self) -> Option<usize> {
		self
			.metrics
			.head
			.as_deref()
			.and_then(|key| self.node_by_key(key))
			.or_else(|| self.newest_leaf())
	}

	/// Record `idx` as the head. `None` empties the visible conversation
	/// without touching the nodes.
	pub fn set_head(&mut self, idx: Option<usize>) {
		self.metrics.head = idx.map(|i| self.nodes[i].key.clone());
	}

	/// Take one displayed message out of the visible conversation.
	///
	/// `key` names any node of the message as the client shows it. An
	/// assistant turn is its whole run of nodes up to the next user turn
	/// (text, tool calls, results) and goes alone; a user turn takes the
	/// answer it got with it — an answer with no question would only fold
	/// into the previous answer's run. Nothing is deleted: the span stays in
	/// the tree where it was, and the tail that followed it is **moved** onto
	/// the branch the span left — the same nodes, under the same keys, the way
	/// an edit's old thread stays behind. The head moves to the tail's end.
	///
	/// **The span never reaches another person's line.** A user node's span
	/// ends at the next `Role::User` node, whoever wrote it, and an assistant
	/// node's span is the run of assistant nodes around it — so dropping your
	/// own line in a room takes that line and the box's answers it brought,
	/// while the tail, another member's line included, is moved rather than
	/// dropped. (Whose line it is at all is the door's to check: in a room only
	/// the author may drop one, `ends.rs::patch_conversation`.)
	///
	/// **The tail keeps its identity.** A node's key is what every device
	/// keys its log by (`App.svelte`'s `{#each}`), what the read marks name
	/// (`read.js`) and what a notification's sentence is derived from — so a
	/// drop that minted fresh keys for the messages after it would re-mount
	/// every one of them on every device, reading as a re-send. The move is
	/// recorded in [`Self::dropped`] for the save to write down
	/// ([`super::spine::commit`]); the fold rebuilds the same shape from the
	/// keys it carries.
	///
	/// Returns false when `key` is not on the path to the head.
	pub fn drop_message(&mut self, key: &str) -> bool {
		let Some(head) = self.head_idx() else {
			return false;
		};
		let path = self.path_to(head);
		let Some(pos) = path.iter().position(|&i| self.nodes[i].key == key) else {
			return false;
		};
		let is_user = |i: usize| self.nodes[i].message.role == Role::User;
		// The span on the path: a user node and its answer, or an assistant
		// run — from the node after the previous user turn to the node before
		// the next one.
		let start = if is_user(path[pos]) {
			pos
		} else {
			(0..pos)
				.rev()
				.find(|&p| is_user(path[p]))
				.map_or(0, |p| p + 1)
		};
		let end = (pos + 1..path.len())
			.find(|&p| is_user(path[p]))
			.unwrap_or(path.len());

		let parent = start.checked_sub(1).map(|p| path[p]);
		// The tail is moved, not replayed: it keeps its nodes and its keys,
		// because the messages after a drop are the same messages, not copies.
		let tail: Vec<usize> = path[end..].to_vec();
		if let Some(&first) = tail.first() {
			if let Some(old) = self.nodes[first].parent_id {
				self.nodes[old].children.retain(|&child| child != first);
			}
			self.nodes[first].parent_id = parent;
			if let Some(p) = parent {
				// The continuation stands in front of the span, so the file's
				// main thread is what the room reads and the dropped thread is
				// the branch it left.
				self.nodes[p].children.insert(0, first);
			}
		}
		// With a tail the read still ends at the same node (the path's last,
		// which the move kept); without one it stops where the span began.
		let read_to = if tail.is_empty() { parent } else { Some(head) };
		self.set_head(read_to);
		self.dropped.push(Dropped {
			node: key.to_string(),
			parent: parent.map(|p| self.nodes[p].key.clone()),
			tail: tail.iter().map(|&i| self.nodes[i].key.clone()).collect(),
			head: read_to.map(|i| self.nodes[i].key.clone()),
		});
		true
	}
}

/// Two messages are one node when they are the same *message*: the same
/// words, the same files, the same calls, the same reply target — and, when the
/// one being added brought thinking of its own, the same thinking.
///
/// Thinking is compared only on the side that has some. A client replaying
/// its history sends none (`proxy::chat_endpoint` zeroes it at the door), and
/// demanding it there would make every replay a new branch. But an answer the
/// reasoned its way to twice, from two different thoughts, is two answers: a
/// retry would otherwise fold the new one onto the old and leave every device
/// showing thinking that was thrown away.
fn same_node(existing: &Message, incoming: &Message) -> bool {
	if !messages_match(existing, incoming) {
		return false;
	}
	match incoming.reasoning_content.as_deref() {
		None | Some("") => true,
		Some(thinking) => existing.reasoning_content.as_deref() == Some(thinking),
	}
}

/// The message-shaped half of identity: what a client can echo back.
pub fn messages_match(a: &Message, b: &Message) -> bool {
	if a.role != b.role {
		return false;
	}

	// Content check
	if a.content != b.content {
		return false;
	}

	// **A reply target is part of what the message is** (`Message::reply_to`):
	// the same words answering a *different* message are a different message.
	// Folding the second onto the first would drop its key with nothing said —
	// the same silent loss files and calls are compared for, and the key is what
	// a device's tap-to-jump and the prompt's own quote both aim at.
	if a.reply_to != b.reply_to {
		return false;
	}

	// Attachments: the same words with a different file are a different
	// message. Matching on text alone would fold the second one onto the
	// first and lose what it carried.
	if a.attachments != b.attachments {
		return false;
	}

	// Tool calls: compare name *and* arguments for every call. Names alone are
	// not enough - a turn that searches twelve times calls `web_search` twelve
	// times, and treating those as the same message folds the chain back onto
	// an earlier node, silently losing the results in between. Ids are not
	// compared: they are hashes of upstream-generated ids and differ per
	// generation, so identical calls would never match.
	match (&a.tool_calls, &b.tool_calls) {
		(Some(tc_a), Some(tc_b)) => {
			if tc_a.len() != tc_b.len() {
				return false;
			}
			if tc_a.iter().zip(tc_b).any(|(x, y)| {
				x.function.name != y.function.name || x.function.arguments != y.function.arguments
			}) {
				return false;
			}
		},
		(None, None) => {},
		_ => return false,
	}

	true
}

pub fn is_skippable(m: &Message) -> bool { m.is_ephemeral() }
