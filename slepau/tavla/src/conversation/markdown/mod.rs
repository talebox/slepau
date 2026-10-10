use std::collections::HashMap;

use super::tree::{ClientMetrics, ConversationNode, ConversationTree, Room};
use crate::types::{Attachment, FunctionCall, Message, Role, ToolCall, media_id};

#[cfg(test)]
mod tests;

/// Convert a ConversationTree to markdown format.
///
/// Format:
/// ```text
/// # Conversation <proquint-id>
///
/// from: 127.0.0.1 + curl/7.81.0
/// to: localhost
/// created: 1705340000
/// updated: 1705349999
/// turns: 5
/// branches: 1
/// effort: high
/// effort_used: high
/// head: babaj
/// title: The lake photo
/// members: anna, bob
/// assistant: yes
/// seq: 12
///
/// ## Main
/// user      [1705340000 babab anna]: Hello world\nThis is a multiline message escaped to one line.
/// assistant [1705340005 babad lyra]: Hi there.
/// |-> Branch 1
/// user      [1705340010 babaf anna]: Generate a cat.
/// assistant [1705340015 babag lyra]: [Thinking: a cat, then another] [Tool Call: gen_image (id:bafoj) params:{"prompt":"cat"}]
/// tool      [1705340020 babah lyra bafoj]: cat.png
/// assistant [1705340025 babaj lyra]: Here is your cat.
/// user      [1705340030 babak anna]: what is this? [File: cat.png /kurji/hobab_dabab_kizuz_bogab]
/// user      [1705340035 babam anna]: [Reply: babad] yes, the boat one.
///
/// ## Branch 1 (after babad `assistant: Hi there.`)
/// user      [1705340030 babak anna]: Actually, a dog.
/// assistant [1705340032 babal lyra]: Sure, here is a dog.
/// ```
///
/// The token after the timestamp is the node key: a stable id branches link to
/// and clients anchor on. Tool results carry the key *and* the id of the call
/// they answer. Every line this build writes carries its key; a file spelled
/// without one is a pre-`family.md` file and is not read at all.
///
/// **The token after the key is the speaker** (`docs/tavla.md` §0): the fact's
/// author — a person's username, or the box's own name for the assistant's
/// words. A person's line always carries one (the doors and the fold are what
/// name them); the box's own words are unsigned on a box with no log, which
/// has no name to sign them with, and the role is what reads them as the box's
/// ([`super::view::speaker_name`]). Not escaped: a username is `[a-z0-9_]`
/// and a box name is a proquint.
///
///
/// `members` and `assistant` are the room (`docs/tavla.md` §1): the people the
/// transcript lives with, in the canonical order, and whether the box is one
/// of them. A file that says neither reads as §1's special case — the owner
/// alone, box in — so they are additive.
///
/// An assistant message that thought first leads with a `[Thinking: …]`
/// clause — part of the transcript, kept here and on every device, and never
/// sent upstream for history (`proxy::inject_params`). A message that carries
/// files trails `[File: name /kurji/<id>]` clauses — the same footprint
/// `claims.rs` reads to keep the bytes in kurji from being collected. A user
/// message that answers another leads with a `[Reply: <key>]` clause — the
/// node key it answers, a *reference* the drawing resolves and the prompt
/// quotes from the tree (`reply_clause`), never the answered words.
///
/// **The file it writes is a file it reads** ([`from_markdown`]): a node whose
/// line would be refused or read back as something else is an `Err` naming this
/// conversation and that node ([`format_message`]), never bytes the reader
/// would take differently — a file this build cannot read is a conversation it
/// can neither show nor write over (`manager::load_conversation`).
pub fn to_markdown(tree: &ConversationTree) -> Result<String, String> {
	let mut out = String::new();

	// Header
	out.push_str(&format!("# Conversation {}\n\n", tree.id));

	// Metadata
	if let Some(from) = &tree.metrics.from {
		out.push_str(&format!("from: {}\n", from));
	}
	if let Some(to) = &tree.metrics.to {
		out.push_str(&format!("to: {}\n", to));
	}
	out.push_str(&format!("created: {}\n", tree.metrics.first_seen));
	out.push_str(&format!("updated: {}\n", tree.metrics.last_seen));
	out.push_str(&format!("turns: {}\n", tree.metrics.turn_count));
	out.push_str(&format!("branches: {}\n", tree.metrics.branch_count));
	if let Some(ctx) = &tree.metrics.last_context {
		out.push_str(&format!("context: {}\n", ctx));
	}
	if let Some(effort) = &tree.metrics.effort {
		out.push_str(&format!("effort: {}\n", effort));
	}
	if let Some(effort) = &tree.metrics.effort_used {
		out.push_str(&format!("effort_used: {}\n", effort));
	}
	if let Some(head) = &tree.metrics.head {
		out.push_str(&format!("head: {}\n", head));
	}
	if let Some(title) = &tree.metrics.title {
		out.push_str(&format!("title: {}\n", title));
	}
	if let Some(members) = &tree.metrics.members {
		// The canonical order, whatever order a door spelled the list in, so
		// every replica renders the same bytes.
		let names: Vec<String> = Room::canonical(members).into_iter().collect();
		out.push_str(&format!("members: {}\n", names.join(", ")));
	}
	if let Some(assistant) = &tree.metrics.assistant {
		out.push_str(&format!(
			"assistant: {}\n",
			if *assistant { "yes" } else { "no" }
		));
	}
	out.push_str(&format!("seq: {}\n", tree.metrics.seq));
	out.push('\n');

	if tree.nodes.is_empty() {
		out.push_str("## Main\n");
		return Ok(out);
	}

	// Find roots (nodes with no parent)
	let roots: Vec<usize> = tree
		.nodes
		.iter()
		.filter(|n| n.parent_id.is_none())
		.map(|n| n.id)
		.collect();

	// Build branches: each branch is a path from a branching point
	// Main branch follows first children
	// Other branches start when a node has multiple children

	let mut branches: Vec<Branch> = Vec::new();
	let mut branch_counter = 0;

	// Traverse main branch (always follow first child)
	if !roots.is_empty() {
		let main_branch = collect_main_branch(tree, roots[0]);
		branches.push(Branch {
			name: "Main".to_string(),
			parent_key: None,
			parent_context: None,
			nodes: main_branch.clone(),
		});

		// Now find branch points in main branch and collect side branches
		collect_side_branches(tree, &main_branch, &mut branches, &mut branch_counter);
	}

	// A well-formed conversation has one root, but a client history that matched
	// nothing used to start a second one. Write those out too (as parentless
	// sections, which load back as roots) rather than silently dropping
	// everything hanging off them.
	for (n, &root) in roots.iter().enumerate().skip(1) {
		let thread = collect_main_branch(tree, root);
		branches.push(Branch {
			name: format!("Thread {}", n + 1),
			parent_key: None,
			parent_context: None,
			nodes: thread.clone(),
		});
		collect_side_branches(tree, &thread, &mut branches, &mut branch_counter);
	}

	// Write branches
	for branch in &branches {
		match (&branch.parent_key, &branch.parent_context) {
			(Some(key), Some(ctx)) => {
				out.push_str(&format!("## {} (after {} `{}`)\n", branch.name, key, ctx))
			},
			_ => out.push_str(&format!("## {}\n", branch.name)),
		}

		for &node_id in branch.nodes.iter() {
			let node = &tree.nodes[node_id];

			// Check if this node is a branch point (has multiple children)
			// If so, find all branches that start from this node
			let mut branch_markers = Vec::new();
			if node.children.len() > 1 {
				for other_branch in &branches {
					if other_branch.name != branch.name
						&& let Some(&first_node) = other_branch.nodes.first()
					{
						let first = &tree.nodes[first_node];
						if first.parent_id == Some(node_id) {
							branch_markers.push(other_branch.name.clone());
						}
					}
				}
			}

			let markers = if branch_markers.is_empty() {
				None
			} else {
				Some(branch_markers)
			};

			out.push_str(
				&format_message(node, markers.as_ref())
					.map_err(|why| format!("conversation {}: {why}", tree.id))?,
			);
		}
		out.push('\n');
	}

	// The file ends with one newline: the blank line between sections is
	// dropped, and only newlines are — `trim_end` would also eat the writer's
	// own trailing space when the last line's body is empty (`…]: `), a byte
	// [`format_message`] wrote and [`from_markdown`] reads back, and the pair
	// no longer round-trips byte for byte without it
	// (`tests::an_empty_body_round_trips_byte_for_byte`).
	Ok(out.trim_end_matches('\n').to_string() + "\n")
}

struct Branch {
	name: String,
	/// Key of the node this branch hangs off (`None` for Main).
	parent_key: Option<String>,
	/// Human-readable preview of that node, for reading the file by eye.
	parent_context: Option<String>,
	nodes: Vec<usize>,
}

fn collect_main_branch(tree: &ConversationTree, root: usize) -> Vec<usize> {
	let mut path = vec![root];
	let mut current = root;

	loop {
		let node = &tree.nodes[current];
		if node.children.is_empty() {
			break;
		}
		// Follow first child (main path)
		current = node.children[0];
		path.push(current);
	}

	path
}

fn collect_side_branches(
	tree: &ConversationTree,
	main_path: &[usize],
	branches: &mut Vec<Branch>,
	counter: &mut usize,
) {
	for &node_id in main_path {
		let node = &tree.nodes[node_id];
		// Skip first child (that's the main path), collect others as branches
		for &child_id in node.children.iter().skip(1) {
			*counter += 1;
			let branch_name = format!("Branch {}", counter);
			let parent_key = node.key.clone();
			let parent_ctx = format_message_brief(&node.message);

			let mut branch_nodes = vec![child_id];
			let mut current = child_id;

			loop {
				let child_node = &tree.nodes[current];
				if child_node.children.is_empty() {
					break;
				}
				current = child_node.children[0];
				branch_nodes.push(current);
			}

			// Recursively collect sub-branches from this branch
			collect_side_branches(tree, &branch_nodes, branches, counter);

			branches.push(Branch {
				name: branch_name,
				parent_key: Some(parent_key),
				parent_context: Some(parent_ctx),
				nodes: branch_nodes,
			});
		}
	}
}

fn format_message_brief(msg: &Message) -> String {
	if let Some(content) = &msg.content {
		let escaped = escape_newlines(content);
		let truncated = match escaped.char_indices().nth(30) {
			Some((idx, _)) => format!("{}...", &escaped[..idx]),
			None => escaped,
		};
		format!("{}: {}", msg.role, truncated)
	} else if let Some(tool_calls) = &msg.tool_calls {
		if let Some(tc) = tool_calls.first() {
			format!("{}: [Tool Call: {}]", msg.role, tc.function.name)
		} else {
			format!("{}: [Tool Call]", msg.role)
		}
	} else {
		format!("{}: <empty>", msg.role)
	}
}

/// One node's line, or the reason this build has no line for it.
///
/// **Every line it writes is a line the reader reads back**
/// ([`parse_message_line`]): the pair is the file's own round trip, so a node
/// whose line would come back as something else — or refuse the whole file — is
/// refused here, by the node's key, rather than written. [`to_markdown`] is the
/// door that names the conversation around this reason.
fn format_message(
	node: &ConversationNode,
	branch_markers: Option<&Vec<String>>,
) -> Result<String, String> {
	let msg = &node.message;
	let role = &msg.role;
	// A person's line is signed (`parse_message_line`): the doors put the
	// asker's name on the node, and a file that leaves a person's line nameless
	// is refused whole. Writing that shape would brick the conversation — the
	// file could never be read back, and `save_conversation` would not overwrite
	// it either.
	if *role == Role::User && node.author.is_empty() {
		return Err(format!(
			"node {}: a person's line with no speaker is not a line this file can hold",
			node.key
		));
	}
	// A tool call is the box's own step: only an assistant line carries one
	// (`parse_message_line` reads the shape from an assistant line alone), so a
	// message of any other role that carries calls has no line here rather than
	// one that would read back as words.
	if msg.tool_calls.is_some() && *role != Role::Assistant {
		return Err(format!(
			"node {}: a {role} line carries tool calls; only an assistant line does",
			node.key
		));
	}
	// A reply clause names a node key ([`is_node_key`]); anything else is words
	// the reader would keep whole and read as no reply at all.
	if *role == Role::User
		&& let Some(key) = msg.reply_to.as_deref().filter(|key| !key.is_empty())
		&& !is_node_key(key)
	{
		return Err(format!(
			"node {}: `{key}` is not a node key this box mints, so `[Reply: …]` cannot carry it",
			node.key
		));
	}
	// Timestamp + stable node key, then the speaker; tool results append the
	// call id they answer before it.
	let ts = match node.author.is_empty() {
		true => format!("{} {}", node.timestamp, node.key),
		false => format!("{} {} {}", node.timestamp, node.key, node.author),
	};
	// Thinking leads the payload: the model thought, then said or called.
	let thinking = thinking_clause(msg.reasoning_content.as_deref());
	// A person's reply leads it too (`[Reply: <key>]`), ahead of the words and
	// of the trailing file clauses — a reference, never the answered words.
	// **A person's line is the only line that has one**: the reader takes the
	// clause from a `user` line and from no other (`parse_message_line`), so
	// writing it anywhere else would put a clause in the file this build cannot
	// read back — a silent loss on the way out of the bytes.
	let reply = if msg.role == Role::User {
		reply_clause(msg.reply_to.as_deref())
	} else {
		String::new()
	};
	// Files trail it: what the message carried, named for the record it
	// points at (`/kurji/<id>`), which is also what the registry claims.
	let files = file_clauses(&msg.attachments);

	let line = if let Some(tool_calls) = &msg.tool_calls {
		// Assistant with tool calls - format all on same line
		// Escape newlines in JSON arguments too
		let tc_strs: Vec<String> = tool_calls
			.iter()
			.map(|tc| {
				format!(
					"[Tool Call: {} (id:{}) params:{}]",
					tc.function.name,
					tc.id,
					escape_newlines(&tc.function.arguments)
				)
			})
			.collect();
		// Content the model produced before the calls goes first on the line
		let prefix = msg
			.content
			.as_ref()
			.filter(|c| !c.is_empty())
			.map(|c| format!("{} ", escape_newlines(c)))
			.unwrap_or_default();
		format!(
			"{:<9} [{}]: {}{}{}{}{}\n",
			role,
			ts,
			reply,
			thinking,
			prefix,
			tc_strs.join(" "),
			files
		)
	} else if msg.role == Role::Tool {
		// Tool response - ID in bracket, content directly after colon
		let tool_id = msg.tool_call_id.as_deref().unwrap_or("?????");
		let content = msg.content.as_deref().unwrap_or("");
		format!(
			"{:<9} [{} {}]: {}\n",
			role,
			ts,
			tool_id,
			escape_newlines(content)
		)
	} else {
		// Regular message
		let content = msg
			.content
			.as_ref()
			.map(|c| escape_newlines(c))
			.unwrap_or_default();
		format!(
			"{:<9} [{}]: {}{}{}{}\n",
			role, ts, reply, thinking, content, files
		)
	};

	let mut result = line;
	if let Some(markers) = branch_markers {
		for m in markers {
			result.push_str(&format!("|-> {}\n", m));
		}
	}

	Ok(result)
}

/// Escape newlines and backslashes for single-line storage.
/// - `\` becomes `\\`
/// - `\n` (newline char) becomes `\n` (two chars: backslash + n)
fn escape_newlines(s: &str) -> String { s.replace('\\', "\\\\").replace('\n', "\\n") }

/// `[Thinking: …] `, or nothing when there is none.
///
/// Brackets inside the thinking are escaped too, because the clause ends at
/// its own `]` — an unescaped one would end it early and leave the rest of
/// the thought looking like content (or, worse, like a tool call).
fn thinking_clause(reasoning: Option<&str>) -> String {
	match reasoning.filter(|r| !r.is_empty()) {
		Some(r) => format!("[Thinking: {}] ", escape_clause(r)),
		None => String::new(),
	}
}

/// `[Reply: <key>] `, or nothing when there is none.
///
/// A reply is a *reference*: the clause carries the node key the message
/// answers and never its words — the drawing resolves the key
/// ([`super::view::project`]) and the prompt derives the quote from the tree
/// every turn (`proxy::inject_params`), so there is no copy anywhere to go
/// stale. It leads the line, before any content and before the trailing
/// `[File: …]` clauses ([`split_reply_clause`] reads it back off the front),
/// and only a person's line carries one (`crate::types::Message::reply_to`).
fn reply_clause(reply_to: Option<&str>) -> String {
	match reply_to.filter(|key| !key.is_empty()) {
		Some(key) => format!("[Reply: {}] ", escape_clause(key)),
		None => String::new(),
	}
}

/// One attachment's clause: `[File: name /kurji/<id>]`.
///
/// The name is escaped like the thinking's (a `]` in a filename must not end
/// the clause), and the route is spelled out in full because it is what
/// `claims.rs` finds when it re-derives a conversation's media references.
fn file_clause(file: &Attachment) -> String {
	format!("[File: {} {}]", escape_name(&file.name), file.url())
}

/// A file's name in a clause: [`escape_clause`], plus the space that ends it
/// — `odd ] name.txt` is one name, not two words and a route.
fn escape_name(s: &str) -> String {
	let mut out = String::with_capacity(s.len());
	for c in s.chars() {
		match c {
			' ' => out.push_str("\\ "),
			_ => out.push_str(&escape_clause(&c.to_string())),
		}
	}
	out
}

/// A message's clauses, each with the space that separates it from what came
/// before (content, or the previous clause) — or nothing when it carried no
/// files.
fn file_clauses(files: &[Attachment]) -> String {
	files
		.iter()
		.map(|f| format!(" {}", file_clause(f)))
		.collect()
}

/// Split the trailing `[File: …]` clauses off a payload.
///
/// Clauses are a *suffix*, and each one has to end what is left of the
/// payload: a `[File: …]` somebody typed in the middle of a message is
/// content, exactly as it was before there was a clause at all.
fn split_file_clauses(content: &str) -> (String, Vec<Attachment>) {
	let mut files = Vec::new();
	let mut rest = content;
	while let Some((head, file)) = one_file_clause(rest) {
		files.push(file);
		rest = head.trim_end();
	}
	files.reverse();
	(rest.to_string(), files)
}

/// `s` ending in one well-formed clause → what precedes it and the file it
/// names. `None` when the tail isn't one (and then `s` is content).
fn one_file_clause(s: &str) -> Option<(&str, Attachment)> {
	// The last opener *is* the clause's: inside one, every `[` is escaped.
	let start = s.rfind("[File: ")?;
	let body = &s[start + "[File: ".len()..];

	// The name runs to the first unescaped space, then the route, then the
	// clause's own bracket.
	let (name, used) = scan_clause(body, ' ')?;
	let url = body[used..].strip_suffix(']')?;
	// Only a record we could have: a media id, spelled the way the registry
	// and the claims reconciler spell it (`types::media_id`, the one
	// spelling this box writes, fetches and claims).
	let id = url.strip_prefix("/kurji/")?;
	if !media_id(id) {
		return None;
	}
	Some((&s[..start], Attachment {
		id: id.to_string(),
		name,
	}))
}

/// The clause's own escaping — [`escape_newlines`] plus the brackets that
/// delimit the clause.
fn escape_clause(s: &str) -> String {
	let mut out = String::with_capacity(s.len());
	for c in s.chars() {
		match c {
			'\\' => out.push_str("\\\\"),
			'\n' => out.push_str("\\n"),
			'[' => out.push_str("\\["),
			']' => out.push_str("\\]"),
			_ => out.push(c),
		}
	}
	out
}

/// Whether `raw` is the shape of a node key this crate mints — the only keys a
/// file's `[Reply: <key>]` clause may name ([`split_reply_clause`]).
///
/// Two spellings, both proquints this box itself writes: the single
/// five-character group [`ConversationTree::mint_key`] hands out (a 16-bit
/// proquint, `conversation::proquint::u16_to_proquint`; `add_keyed_node`'s
/// minted fallback is the same call), and the four such groups joined by `_`
/// that [`super::spine::node_key`] derives a saved node's key from. The groups
/// are checked by the crate's own reader ([`super::proquint::proquint_to_u16`]),
/// so a key minted here passes by construction
/// (`tests::every_key_the_crate_mints_is_a_node_key`) while a word a person
/// typed inside brackets, a `-`-spelled id, and the `pending_` placeholder a
/// not-yet-saved answer carries (`proxy::pending_node`) do not.
pub fn is_node_key(raw: &str) -> bool {
	let groups: Vec<&str> = raw.split('_').collect();
	matches!(groups.len(), 1 | 4)
		&& groups
			.iter()
			.all(|group| super::proquint::proquint_to_u16(group).is_some())
}

/// Split a leading `[Reply: <key>]` clause off a user message's payload.
///
/// Returns the key and the rest of the line (one separating space eaten), or
/// `(None, content)` when there is no well-formed clause — a line with no
/// `[Reply: ` at its head, a bracket that never closes, or a key that is not a
/// node key this crate mints ([`is_node_key`]) is content taken as written. A
/// clause **leads**: that is what makes it a clause and not a sentence that
/// happens to mention one.
fn split_reply_clause(content: &str) -> (Option<String>, &str) {
	let Some(rest) = content.strip_prefix("[Reply: ") else {
		return (None, content);
	};
	match scan_clause(rest, ']') {
		Some((key, used)) if is_node_key(&key) => {
			let rest = &rest[used..];
			(Some(key), rest.strip_prefix(' ').unwrap_or(rest))
		},
		_ => (None, content),
	}
}

/// Split a leading `[Thinking: …]` clause off an assistant message's payload.
///
/// Returns what was thought and the rest of the line (one separating space
/// eaten), or `(None, content)` when there is no well-formed clause — a line
/// that only opens one is content, taken as written.
fn split_thinking_clause(content: &str) -> (Option<String>, &str) {
	let Some(rest) = content.strip_prefix("[Thinking: ") else {
		return (None, content);
	};
	match scan_clause(rest, ']') {
		Some((thinking, used)) => {
			let rest = &rest[used..];
			(Some(thinking), rest.strip_prefix(' ').unwrap_or(rest))
		},
		None => (None, content),
	}
}

/// Read an escaped run up to the first unescaped `stop`, and say how many
/// bytes that took, the stop itself included. `None` when it never comes:
/// an unclosed clause is content, not a clause.
fn scan_clause(s: &str, stop: char) -> Option<(String, usize)> {
	let mut out = String::new();
	let mut chars = s.char_indices();
	while let Some((i, c)) = chars.next() {
		match c {
			'\\' => match chars.next() {
				Some((_, 'n')) => out.push('\n'),
				Some((_, '\\')) => out.push('\\'),
				Some((_, '[')) => out.push('['),
				Some((_, ']')) => out.push(']'),
				Some((_, ' ')) => out.push(' '),
				Some((_, other)) => {
					out.push('\\');
					out.push(other);
				},
				None => out.push('\\'),
			},
			_ if c == stop => return Some((out, i + c.len_utf8())),
			_ => out.push(c),
		}
	}
	None
}

/// Unescape newlines and backslashes when parsing.
/// - `\\` becomes `\`
/// - `\n` (two chars) becomes newline char
fn unescape_newlines(s: &str) -> String {
	let mut result = String::new();
	let mut chars = s.chars().peekable();

	while let Some(c) = chars.next() {
		if c == '\\' {
			match chars.peek() {
				Some('n') => {
					result.push('\n');
					chars.next();
				},
				Some('\\') => {
					result.push('\\');
					chars.next();
				},
				_ => result.push(c),
			}
		} else {
			result.push(c);
		}
	}

	result
}

/// Parse markdown back to ConversationTree
pub fn from_markdown(md: &str) -> Option<ConversationTree> {
	let mut lines = md.lines().peekable();

	// Parse header: # Conversation <id>
	let header_line = lines.next()?;
	let id = header_line
		.strip_prefix("# Conversation ")?
		.trim()
		.to_string();

	// Parse metadata
	let mut from: Option<String> = None;
	let mut to: Option<String> = None;
	let mut created: u64 = 0;
	let mut updated: u64 = 0;
	let mut turns: u32 = 0;
	let mut branch_count: u32 = 0;
	let mut last_context: Option<String> = None;
	let mut effort: Option<String> = None;
	let mut effort_used: Option<String> = None;
	let mut head: Option<String> = None;
	let mut title: Option<String> = None;
	let mut members: Option<Vec<String>> = None;
	let mut assistant: Option<bool> = None;
	let mut seq: u64 = 0;

	for line in lines.by_ref() {
		if line.starts_with("## ") {
			break;
		}
		if line.is_empty() {
			continue;
		}

		if let Some(val) = line.strip_prefix("from: ") {
			from = Some(val.to_string());
		} else if let Some(val) = line.strip_prefix("to: ") {
			to = Some(val.to_string());
		} else if let Some(val) = line.strip_prefix("created: ") {
			created = val.parse().unwrap_or(0);
		} else if let Some(val) = line.strip_prefix("updated: ") {
			updated = val.parse().unwrap_or(0);
		} else if let Some(val) = line.strip_prefix("turns: ") {
			turns = val.parse().unwrap_or(0);
		} else if let Some(val) = line.strip_prefix("branches: ") {
			branch_count = val.parse().unwrap_or(0);
		} else if let Some(val) = line.strip_prefix("context: ") {
			last_context = Some(val.to_string());
		} else if let Some(val) = line.strip_prefix("effort: ") {
			effort = Some(val.trim().to_string());
		} else if let Some(val) = line.strip_prefix("effort_used: ") {
			effort_used = Some(val.trim().to_string());
		} else if let Some(val) = line.strip_prefix("head: ") {
			head = Some(val.trim().to_string());
		} else if let Some(val) = line.strip_prefix("title: ") {
			title = Some(val.trim().to_string()).filter(|t| !t.is_empty());
		} else if let Some(val) = line.strip_prefix("members: ") {
			members = Some(
				val
					.split(',')
					.map(str::trim)
					.filter(|name| !name.is_empty())
					.map(str::to_string)
					.collect(),
			);
		} else if let Some(val) = line.strip_prefix("assistant: ") {
			assistant = Some(!matches!(val.trim(), "no" | "false" | "0"));
		} else if let Some(val) = line.strip_prefix("seq: ") {
			seq = val.trim().parse().unwrap_or(0);
		}
	}

	let metrics = ClientMetrics {
		from,
		to,
		first_seen: created,
		last_seen: updated,
		turn_count: turns,
		branch_count,
		last_context,
		effort,
		effort_used,
		head,
		title,
		members,
		assistant,
		seq,
	};

	let mut tree = ConversationTree::new(id, metrics);

	// Rebuild the lines iterator to re-parse from branches
	let lines_vec: Vec<&str> = md.lines().collect();

	// Find all branch sections
	let mut branch_sections: Vec<(&str, Vec<&str>)> = Vec::new();
	let mut current_branch: Option<(&str, Vec<&str>)> = None;

	for line in &lines_vec {
		if line.starts_with("## ") {
			if let Some(branch) = current_branch.take() {
				branch_sections.push(branch);
			}
			current_branch = Some((line, Vec::new()));
		} else if let Some((_, ref mut msgs)) = current_branch {
			msgs.push(line);
		}
	}
	if let Some(branch) = current_branch {
		branch_sections.push(branch);
	}

	if branch_sections.is_empty() {
		return Some(tree);
	}

	// Parse branch headers: "## Branch 1 (after <key> `<preview>`)"
	let mut branch_link_points: HashMap<String, BranchLink> = HashMap::new();
	for (header, _) in &branch_sections {
		let header = header.strip_prefix("## ").unwrap_or(header);
		if let Some((name, link)) = parse_branch_header(header) {
			branch_link_points.insert(name, link);
		}
	}

	// Every section is parsed before anything is placed: a body line this
	// build didn't write refuses the whole file, so a pre-key conversation is
	// neither half-read nor written over (`manager::load_conversation`).
	let mut sections: Vec<(String, Vec<ParsedNode>)> = Vec::new();
	for (header, msg_lines) in &branch_sections {
		let branch_name = header
			.strip_prefix("## ")
			.unwrap_or(header)
			.split(" (")
			.next()
			.unwrap_or("Main")
			.to_string();

		// A `Branch N` header names the node it forks from; that key is part
		// of the line this build writes and a header without one refuses the
		// file.
		if branch_name.starts_with("Branch ")
			&& !branch_link_points.contains_key(&branch_name)
		{
			return None;
		}
		sections.push((branch_name, parse_branch_messages(msg_lines)?));
	}

	// First pass: Main branch, which establishes the root chain.
	let mut pending: Vec<(String, Vec<ParsedNode>)> = Vec::new();
	for (branch_name, nodes) in sections {
		if branch_name != "Main" {
			pending.push((branch_name, nodes));
			continue;
		}

		let mut parent_id: Option<usize> = None;
		for node in nodes {
			parent_id = Some(add_parsed_node(&mut tree, parent_id, node));
		}
	}

	// Remaining branches, linked to the node they forked from. A branch can hang
	// off a node that lives in another branch further down the file (sub-branches
	// are written before their parent), so keep sweeping until nothing more can
	// be placed instead of assuming file order.
	while !pending.is_empty() {
		let mut progressed = false;
		let mut deferred = Vec::new();

		for (branch_name, nodes) in pending {
			let Some(mut current_parent) = branch_link_points
				.get(&branch_name)
				.and_then(|link| resolve_branch_parent(&tree, link))
			else {
				deferred.push((branch_name, nodes));
				continue;
			};

			for node in nodes {
				current_parent = add_parsed_node(&mut tree, Some(current_parent), node);
			}
			progressed = true;
		}

		pending = deferred;
		if !progressed {
			// Unresolvable parents (hand-edited or truncated file): keep the
			// messages rather than dropping them, as a detached root.
			for (branch_name, nodes) in pending {
				log::warn!(
					"conversation {}: could not place {}, keeping it as a root",
					tree.id,
					branch_name
				);
				let mut current_parent = None;
				for node in nodes {
					current_parent = Some(add_parsed_node(&mut tree, current_parent, node));
				}
			}
			break;
		}
	}

	Some(tree)
}

/// **Why this file will not read**, in one sentence — the reason
/// [`from_markdown`] refuses it, said to an operator who has no drawer to
/// open (`manager::survey`, `talebox spine tavla ls`).
///
/// It asks the reader's own line parser ([`parse_message_line`]) rather than
/// deriving a second notion of what a message line is, so the sentence and
/// the refusal cannot disagree about one: the first body line the reader
/// itself would refuse is named by number and by its own text. A refusal
/// that is not a line — a first line that is not `# Conversation <id>`, a
/// `Branch N` section whose header names no node to fork from — is named by
/// shape. Anything else falls back to the shape's name: this is a witness,
/// never a second reader, and a file it says nothing specific about is still
/// refused by [`from_markdown`].
pub fn unreadable_reason(md: &str) -> String {
	let mut lines = md.lines().enumerate();
	// The header is the first line and `from_markdown` reads it alone.
	match lines.next() {
		Some((_, head)) if head.strip_prefix("# Conversation ").is_some() => {},
		_ => return "its first line is not `# Conversation <id>`".to_string(),
	}

	// The body, line by line and section by section, the way the reader walks
	// it: everything after the first `## ` is a message line or a branch
	// marker, and every section header this build writes carries its fork.
	let clip = |line: &str| -> String {
		let mut kept: String = line.chars().take(72).collect();
		if line.chars().nth(72).is_some() {
			kept.push('…');
		}
		kept
	};
	let mut linked: Vec<String> = Vec::new();
	let mut unlinked: Vec<(usize, String)> = Vec::new();
	let mut body = false;
	for (n, line) in lines {
		if let Some(header) = line.strip_prefix("## ") {
			body = true;
			let name = header.split(" (").next().unwrap_or("Main").to_string();
			match parse_branch_header(header) {
				Some((name, _)) => linked.push(name),
				None => unlinked.push((n + 1, name)),
			}
			continue;
		}
		if !body {
			continue;
		}
		let line = line.trim();
		if line.is_empty() || line.starts_with("|-> ") {
			continue;
		}
		if parse_message_line(line).is_none() {
			return format!(
				"line {} is not a line this build reads: `{}`",
				n + 1,
				clip(line)
			);
		}
	}
	for (n, name) in unlinked {
		// `Main` and `Thread N` carry no fork and are the shape; only a
		// branch that names none refuses the file (`parse_branch_header`).
		if name.starts_with("Branch ") && !linked.contains(&name) {
			return format!("line {n}: `{name}` names no node to fork from");
		}
	}
	"not the shape of a markdown conversation this build writes".to_string()
}

/// How a branch section says where it forked from: the parent's node key, and
/// the same node previewed by eye.
struct BranchLink {
	/// [`ConversationNode::key`] of the parent node. Every branch header this
	/// build writes carries one.
	key: String,
	/// `role: preview...` of the parent node, for reading the file by eye —
	/// and the fallback for a key that names no node (a hand-edited or
	/// truncated file).
	context: String,
}

/// Parse `Branch 1 (after babad `assistant: Hi there.`)` into name + link.
/// A header with no key was written before there were keys, and refuses the
/// file with the rest of that shape.
fn parse_branch_header(header: &str) -> Option<(String, BranchLink)> {
	let paren_start = header.find(" (after ")?;
	let name = header[..paren_start].to_string();
	let rest = &header[paren_start + " (after ".len()..];

	let (key, rest) = rest.split_once(" `")?;
	let key = key.trim();
	if key.is_empty() {
		return None;
	}
	let context = rest[..rest.find("`)")?].to_string();

	Some((name, BranchLink {
		key: key.to_string(),
		context,
	}))
}

fn resolve_branch_parent(tree: &ConversationTree, link: &BranchLink) -> Option<usize> {
	tree
		.node_by_key(&link.key)
		.or_else(|| find_node_by_context(tree, &link.context))
}

/// Add a node read from the file, keeping its key so anchors held by clients
/// (and the branch links in this very file) survive the round trip.
fn add_parsed_node(
	tree: &mut ConversationTree,
	parent_id: Option<usize>,
	node: ParsedNode,
) -> usize {
	add_keyed_node(
		tree,
		parent_id,
		node.message,
		node.timestamp,
		node.key,
		node.author,
	)
}

/// Timestamped insert without a key of its own (one is minted) and without a
/// speaker — the tests' shape, and the shape a box with no log writes for the
/// box's own words.
/// Timestamped insert without a key of its own (one is minted) — the tests'
/// shape, a tree no save has landed. A person's line is signed the way a door
/// signs it; the box's own words stay unsigned, the way a box with no log
/// writes them.
#[cfg(test)]
fn add_node_with_timestamp(
	tree: &mut ConversationTree,
	parent_id: Option<usize>,
	message: Message,
	timestamp: u64,
) -> usize {
	let author = match message.role {
		Role::User => "a_door".to_string(),
		_ => String::new(),
	};
	add_keyed_node(tree, parent_id, message, timestamp, String::new(), author)
}

fn add_keyed_node(
	tree: &mut ConversationTree,
	parent_id: Option<usize>,
	message: Message,
	timestamp: u64,
	key: String,
	author: String,
) -> usize {
	// Check for existing identical child to prevent spurious branching
	if let Some(pid) = parent_id {
		if pid < tree.nodes.len() {
			for &child_idx in &tree.nodes[pid].children.clone() {
				if super::tree::messages_match(&tree.nodes[child_idx].message, &message) {
					return child_idx;
				}
			}
		}
	} else {
		// Check roots
		for (idx, node) in tree.nodes.iter().enumerate() {
			if node.parent_id.is_none() && super::tree::messages_match(&node.message, &message)
			{
				return idx;
			}
		}
	}

	let id = tree.nodes.len();
	// A duplicate key would make anchors ambiguous; mint a fresh one instead.
	let key = if key.is_empty() || tree.node_by_key(&key).is_some() {
		tree.mint_key()
	} else {
		key
	};
	let node = ConversationNode {
		id,
		key,
		parent_id,
		children: Vec::new(),
		author,
		message,
		timestamp,
	};
	tree.nodes.push(node);

	if let Some(pid) = parent_id
		&& pid < tree.nodes.len()
	{
		tree.nodes[pid].children.push(id);
	}

	id
}

fn find_node_by_context(tree: &ConversationTree, context: &str) -> Option<usize> {
	// Context format: "role: content..." or "role: [Tool Call: name]"
	let parts: Vec<&str> = context.splitn(2, ": ").collect();
	if parts.len() != 2 {
		return None;
	}

	let role = parts[0];
	let content_preview = parts[1].trim_end_matches("...");

	for node in &tree.nodes {
		if node.message.role.as_str() != role {
			continue;
		}

		if let Some(content) = &node.message.content {
			let escaped = escape_newlines(content);
			if escaped.starts_with(content_preview) {
				return Some(node.id);
			}
		} else if let Some(tool_calls) = &node.message.tool_calls
			&& content_preview.starts_with("[Tool Call:")
			&& let Some(tc) = tool_calls.first()
		{
			let expected = format!("[Tool Call: {}]", tc.function.name);
			if content_preview == expected
				|| content_preview.starts_with(&expected[..expected.len().saturating_sub(1)])
			{
				return Some(node.id);
			}
		}
	}

	None
}

struct ParsedNode {
	message: Message,
	timestamp: u64,
	/// The node's stable key, read from the line — every line this build
	/// writes carries one ([`ConversationNode::key`]).
	key: String,
	/// The speaker read from the file; empty for a line nobody signed (the
	/// box's own words from a box with no log, [`ConversationNode::author`]).
	author: String,
}

/// One section's nodes, or `None` when a line is not a message line this
/// build writes: a body line is a message or a branch marker, and anything
/// else means the file isn't ours — `from_markdown` refuses it whole rather
/// than reading half of it or writing over it.
fn parse_branch_messages(lines: &[&str]) -> Option<Vec<ParsedNode>> {
	let mut results = Vec::new();

	for line in lines {
		let line = line.trim();

		// Skip empty lines and branch markers
		if line.is_empty() {
			continue;
		}
		if line.starts_with("|-> ") {
			// Branch marker - handled separately via headers
			continue;
		}

		results.push(parse_message_line(line)?);
	}

	Some(results)
}

fn parse_message_line(line: &str) -> Option<ParsedNode> {
	// Format:      "role      [timestamp key author]: content"
	// Tool:        "role      [timestamp key author tool_id]: content"
	// No speaker:  "role      [timestamp key]: content"
	//              "role      [timestamp key tool_id]: content"

	let bracket_start = line.find('[')?;
	let role: Role = line[..bracket_start].trim().parse().ok()?;

	// Where the header ends and the body begins. `format_message` writes the
	// separator as `]: ` and the body right after it, so an empty body leaves
	// the separator's own space as the line's last byte — and a caller that
	// trims the line first (`parse_branch_messages`, `unreadable_reason`) hands
	// over a line ending at the `]:` itself. Both are the writer's line with
	// nothing after the header, and both read here as the empty body.
	// **The rule is the line's shape, not the role** (`tests::
	// an_empty_body_reads_on_any_role_s_line`): the writer spells every role's
	// line `role      [timestamp key …]: <body>` alike, so an empty body is
	// that one shape on all of them — a tool's answer that said nothing, a step
	// the box took without words, a person's ask with nothing in it. Reading it
	// by role would be a rule per role for bytes the writer emits once.
	let (bracket_end, content_start) = match line.find("]: ") {
		Some(at) => (at, at + 3),
		// No separator with its space: the line is the writer's only when the
		// header ends it, with no body after the `]:`.
		None => (line.strip_suffix("]:").map(str::len)?, line.len()),
	};
	let bracket_content = &line[bracket_start + 1..bracket_end];

	let content = &line[content_start..];

	let fields: Vec<&str> = bracket_content.split_whitespace().collect();
	let timestamp: u64 = fields.first()?.parse().ok()?;
	// **The key is the field after the timestamp, and it is never absent.** A
	// tool result follows it with the id of the call it answers; a speaker
	// sits between the two when the line has one. A line with no key was
	// written before there were keys, and is not a line of this file's shape.
	let key = match (role, fields.len()) {
		(Role::Tool, n) if n >= 3 => fields[1].to_string(),
		(Role::Tool, _) => return None,
		(_, n) if n >= 2 => fields[1].to_string(),
		(_, _) => return None,
	};
	let (author, tool_call_id) = match (role, fields.len()) {
		(Role::Tool, 4) => (Some(fields[2].to_string()), Some(fields[3].to_string())),
		(Role::Tool, _) => (None, Some(fields[2].to_string())),
		(_, 3..) => (Some(fields[2].to_string()), None),
		(_, _) => (None, None),
	};
	// **A person's line is signed** (`docs/tavla.md` §0): the doors put the
	// asker's name on their message and the fold carries every fact's author,
	// so nothing this build writes leaves a person's line nameless. A file
	// that does was written before there were speakers, and is refused with
	// the rest of that shape. The box's own words may stay unsigned: a box
	// with no log has no name to sign them with ([`super::tree`]).
	if role == Role::User && author.is_none() {
		return None;
	}

	let (reasoning, content) = if role == Role::Assistant {
		split_thinking_clause(content)
	} else {
		(None, content)
	};
	// A reply leads a person's line (`[Reply: <key>]`), before the words and
	// before any trailing file clauses — whose clause it is the role's to say,
	// the way thinking belongs to the box's lines.
	let (reply_to, content) = if role == Role::User {
		split_reply_clause(content)
	} else {
		(None, content)
	};
	let (content, files) = split_file_clauses(content);
	let content = content.as_str();

	// A tool call is the box's own step, and the writer spells one on an
	// assistant line alone (`format_message`): the shape is read from an
	// assistant line, and a person's line that begins `[Tool Call: …]` is their
	// words, kept whole (`tests::a_person_s_line_that_begins_with_a_tool_call_is_words`).
	let mut message = if role == Role::Assistant
		&& (content.starts_with("[Tool Call:") || content.contains("[Tool Call: "))
	{
		// Parse tool call(s), with any leading pre-call content
		parse_tool_call_content(role, content)
	} else if role == Role::Tool {
		// Tool response - content is directly the response (already unescaped below)
		Message {
			tool_call_id,
			..Message::new(
				role,
				if content.is_empty() {
					None
				} else {
					Some(unescape_newlines(content))
				},
			)
		}
	} else {
		// Regular message
		Message::new(
			role,
			if content.is_empty() {
				None
			} else {
				Some(unescape_newlines(content))
			},
		)
	};
	message.reasoning_content = reasoning.filter(|r| !r.is_empty());
	message.reply_to = reply_to;
	message.attachments = files;

	Some(ParsedNode {
		message,
		timestamp,
		key,
		author: author.unwrap_or_default(),
	})
}

fn parse_tool_call_content(role: Role, content: &str) -> Message {
	// Format: <optional content> [Tool Call: name (id:proquint) params:{...}]
	// Could have multiple tool calls separated by space

	// Text before the first marker is the assistant's pre-call content
	let (leading, mut remaining) = match content.find("[Tool Call: ") {
		Some(idx) => (content[..idx].trim_end(), &content[idx..]),
		None => ("", content),
	};

	let mut tool_calls = Vec::new();

	while let Some(start) = remaining.find("[Tool Call: ") {
		let after_prefix = &remaining[start + 12..];

		// Find the name (ends at space before "(id:")
		let Some(name_end) = after_prefix.find(" (id:") else {
			break;
		};
		let name = after_prefix[..name_end].to_string();

		// Find the id
		let id_start = name_end + 5;
		let Some(id_end) = after_prefix[id_start..].find(')') else {
			break;
		};
		let id = after_prefix[id_start..id_start + id_end].to_string();

		// Find params
		let Some(params_start) = after_prefix.find(" params:") else {
			break;
		};
		let params_content = &after_prefix[params_start + 8..];

		// Find matching bracket for the JSON
		let args = if params_content.starts_with('{') {
			let json_str = extract_json_object(params_content).unwrap_or_default();
			// Unescape newlines in JSON arguments
			unescape_newlines(&json_str)
		} else {
			String::new()
		};

		tool_calls.push(ToolCall {
			id,
			tool_type: "function".to_string(),
			function: FunctionCall {
				name,
				arguments: args,
			},
		});

		// Move past this tool call
		if let Some(end) = after_prefix.find(']') {
			remaining = &after_prefix[end + 1..];
		} else {
			break;
		}
	}

	Message {
		tool_calls: if tool_calls.is_empty() {
			None
		} else {
			Some(tool_calls)
		},
		..Message::new(
			role,
			if leading.is_empty() {
				None
			} else {
				Some(unescape_newlines(leading))
			},
		)
	}
}

fn extract_json_object(s: &str) -> Option<String> {
	if !s.starts_with('{') {
		return None;
	}

	let mut depth = 0;
	let mut in_string = false;
	let mut escape = false;

	for (i, c) in s.char_indices() {
		if escape {
			escape = false;
			continue;
		}

		match c {
			'\\' if in_string => escape = true,
			'"' => in_string = !in_string,
			'{' if !in_string => depth += 1,
			'}' if !in_string => {
				depth -= 1;
				if depth == 0 {
					return Some(s[..=i].to_string());
				}
			},
			_ => {},
		}
	}

	None
}
