use std::sync::Arc;

use common::utils::{LockRecover, MutexRecover};

use super::*;
use crate::{
	conversation::{
		ClientMetrics, ConversationTree,
		markdown::{from_markdown, to_markdown},
	},
	types::{FunctionCall, Message, Role, ToolCall},
};

fn build_sample_tree() -> ConversationTree {
	let metrics = ClientMetrics {
		from: Some("127.0.0.1 + test-agent".to_string()),
		to: Some("localhost".to_string()),
		first_seen: 1,
		last_seen: 1,
		turn_count: 0,
		branch_count: 1,
		last_context: None,
		..Default::default()
	};
	let mut tree = ConversationTree::new("sample".to_string(), metrics);
	// root user
	let user = make_msg(Role::User, Some("Hello"));
	let root = tree.add_node(None, user);
	// assistant with tool call
	let tool_call = ToolCall {
		id: "call_1".to_string(),
		tool_type: "function".to_string(),
		function: FunctionCall {
			name: "gen_image".to_string(),
			arguments: "{\"prompt\":\"cat\"}".to_string(),
		},
	};
	let asst = Message::assistant_tool_calls(None, vec![tool_call.clone()]);
	let asst_id = tree.add_node(Some(root), asst);
	// tool result
	let tool_msg = Message::tool("call_1", "cat.png".to_string());
	let _ = tree.add_node(Some(asst_id), tool_msg);
	// branch after root
	let branch_asst = Message::assistant(Some("Hi there".to_string()));
	let _ = tree.add_node(Some(root), branch_asst);
	tree
}

#[test]
fn the_same_words_with_a_different_file_are_a_different_message() {
	// Matching is how a replayed history lands on the tree; folding two
	// messages together because their *text* agrees would lose the picture.
	let mut tree = ConversationTree::new("files_test".to_string(), mock_metrics());
	let cat = make_msg(Role::User, Some("look"))
		.with_attachments(vec![file("cat.png", "hobab_dabab_kizuz_bogab")]);
	let dog = make_msg(Role::User, Some("look"))
		.with_attachments(vec![file("dog.png", "hobab_dabab_kizuz_bodab")]);

	let first = tree.add_node(None, cat);
	let second = tree.add_node(None, dog);
	assert_ne!(first, second, "two roots, two files");

	// The same words *and* the same file is the same message: a replayed
	// history folds back onto the node it came from.
	let again = make_msg(Role::User, Some("look"))
		.with_attachments(vec![file("cat.png", "hobab_dabab_kizuz_bogab")]);
	assert_eq!(tree.add_node(None, again), first);
}

fn file(name: &str, id: &str) -> crate::types::Attachment {
	crate::types::Attachment {
		id: id.to_string(),
		name: name.to_string(),
	}
}

/// An answer the model reasoned its way to twice, from two different
/// thoughts, is two answers — the second must not fold onto the first, or
/// every device keeps showing thinking that was thrown away.
#[test]
fn the_same_words_from_a_different_thought_are_a_different_answer() {
	let mut tree = ConversationTree::new("thinking_test".to_string(), mock_metrics());
	let ask = tree.add_node(None, make_msg(Role::User, Some("is it worth it?")));
	let said = Message::assistant(Some("Yes.".to_string()));

	let first = tree.add_node(
		Some(ask),
		said.clone().with_reasoning(Some("one way".into())),
	);
	let second = tree.add_node(
		Some(ask),
		said.clone().with_reasoning(Some("another".into())),
	);
	assert_ne!(first, second, "two thoughts, two branches");

	// The same answer from the same thought is the same node, as ever.
	assert_eq!(
		tree.add_node(
			Some(ask),
			said.clone().with_reasoning(Some("one way".into()))
		),
		first
	);
	// …and a client replaying its history sends no thinking at all
	// (`proxy::chat_endpoint` zeroes it at the door), which must still land on
	// the node it came from rather than branching every turn.
	assert_eq!(tree.add_node(Some(ask), said), first);
}

#[test]
fn markdown_roundtrip() {
	let mut tree = build_sample_tree();
	// The speaker rides the line and comes back with it (`docs/tavla.md` §0).
	tree.nodes[0].author = "anna".to_string();
	let md = to_markdown(&tree).expect("a signed tree writes");
	let parsed = from_markdown(&md).expect("parse markdown");
	assert_eq!(tree.id, parsed.id);
	assert_eq!(tree.metrics.from, parsed.metrics.from);
	assert_eq!(tree.metrics.to, parsed.metrics.to);
	assert_eq!(tree.nodes.len(), parsed.nodes.len());
	for (a, b) in tree.nodes.iter().zip(parsed.nodes.iter()) {
		assert_eq!(a.message.role, b.message.role);
		assert_eq!(a.message.content, b.message.content);
		assert_eq!(a.author, b.author);
	}
}

/// **A person's line carries their name** (`docs/tavla.md` §0). The doors sign
/// the asker's message and the fold puts every fact's author on its node, so a
/// user line nobody signed is not this build's shape: the writer refuses to
/// write one (`markdown::format_message`, rather than land a file this build
/// cannot read back) and the reader refuses the file, never guessing an owner
/// for somebody's words. The box's own words need no name — a box with no log
/// has none to sign them with, and the role is what reads an answer as the
/// box's.
#[test]
fn a_person_s_line_without_a_name_is_not_read() {
	common::test_env::own_home();
	let user = "pre_author_tester";
	// A dead run may have left these behind, and the save refuses a file it
	// cannot parse (`save_conversation`).
	let _ =
		std::fs::remove_dir_all(crate::config::data_dir().join("conversations").join(user));
	let id = super::u32_to_proquint(0x0A47_0001);
	let mut tree = ConversationTree::new(id.clone(), mock_metrics());
	tree.add_node(None, make_msg(Role::User, Some("hello")));
	tree.add_node(None, make_msg(Role::Assistant, Some("hi")));
	// The writer will not write the shape: a save that did would land a
	// conversation this build cannot read back — and `save_conversation` would
	// then refuse to overwrite it. The refusal names the conversation and the
	// node, and nothing lands.
	let why = super::save_conversation(None, user, &mut tree)
		.expect_err("an unsigned person's line is not written");
	let why = why.to_string();
	assert!(
		why.contains(&id) && why.contains("babab"),
		"the refusal names the conversation and the node: {why}"
	);
	assert!(
		!crate::config::data_dir()
			.join("conversations")
			.join(user)
			.join(format!("{id}.md"))
			.exists(),
		"and no file lands"
	);
	// The reader's half stands too: the shape written by hand (a file from
	// before the writer refused) is not read back — the whole file, not a line.
	std::fs::write(
		crate::config::data_dir()
			.join("conversations")
			.join(user)
			.join(format!("{id}.md")),
		"# Conversation old\n\ncreated: 1\nupdated: 1\nturns: 1\nbranches: 1\nseq: 1\n\n## Main\nuser      [1705340000 babab]: hello\nassistant [1705340005 babac]: hi\n",
	)
	.expect("the shape lands by hand");
	assert_eq!(
		super::load_conversation(user, &id).unwrap_err().kind(),
		std::io::ErrorKind::InvalidData,
		"a person's line with no name is not read"
	);

	// Signed the way a door signs it, the file reads back — the person by
	// their name, the answer by its role, and nothing else moved.
	let id = super::u32_to_proquint(0x0A47_0002);
	let mut signed = ConversationTree::new(id.clone(), mock_metrics());
	let u = said(&mut signed, None, make_msg(Role::User, Some("hello")));
	signed.add_node(Some(u), make_msg(Role::Assistant, Some("hi")));
	super::save_conversation(None, user, &mut signed).expect("the file lands");

	let loaded = super::load_conversation(user, &id).expect("the file loads");
	assert_eq!(loaded.nodes[0].author, "a_door");
	assert_eq!(
		loaded.nodes[1].author, "",
		"an answer's is nobody's to name — the role makes it the box's"
	);
	assert_eq!(
		loaded.nodes[1].message.content.as_deref(),
		Some("hi"),
		"and the reading is the file's otherwise"
	);

	// A file that says who spoke keeps saying it, member and all.
	let id = super::u32_to_proquint(0x0A47_0003);
	let mut named = ConversationTree::new(id.clone(), mock_metrics());
	let s = named.add_node(None, make_msg(Role::User, Some("hello")));
	for node in &mut named.nodes {
		node.author = if node.id == s {
			"anna".into()
		} else {
			"lyra".into()
		};
	}
	super::save_conversation(None, user, &mut named).expect("the file lands");
	let loaded = super::load_conversation(user, &id).expect("the file loads");
	assert_eq!(loaded.nodes[0].author, "anna");

	std::fs::remove_dir_all(crate::config::data_dir().join("conversations").join(user))
		.ok();
}

/// Dropping a message moves what followed it onto the branch the span left —
/// the same nodes, under the same keys — and the move says who said what:
/// a room's transcript cannot start attributing one person's words to another.
#[test]
fn a_dropped_tail_keeps_who_said_it() {
	let mut tree = ConversationTree::new("drop_author".to_string(), mock_metrics());
	let u1 = tree.add_node(None, make_msg(Role::User, Some("first")));
	let a1 = tree.add_node(Some(u1), make_msg(Role::Assistant, Some("answer")));
	let u2 = tree.add_node(Some(a1), make_msg(Role::User, Some("second")));
	let a2 = tree.add_node(Some(u2), make_msg(Role::Assistant, Some("more")));
	tree.nodes[u1].author = "anna".to_string();
	tree.nodes[a1].author = "box".to_string();
	tree.nodes[u2].author = "john".to_string();
	tree.nodes[a2].author = "box".to_string();
	tree.set_head(Some(a2));

	// Anna's first question goes; John's line and the answer below it move onto
	// the branch the question left, under nothing at all.
	let moved: Vec<String> = [u2, a2]
		.iter()
		.map(|&i| tree.nodes[i].key.clone())
		.collect();
	assert!(tree.drop_message(&tree.nodes[u1].key.clone()));
	let head = tree.head_idx().expect("a head");
	let path = tree.path_to(head);
	let texts: Vec<(&str, &str)> = path
		.iter()
		.map(|&i| {
			(
				tree.nodes[i].message.content.as_deref().unwrap_or_default(),
				tree.nodes[i].author.as_str(),
			)
		})
		.collect();
	assert_eq!(
		texts,
		[("second", "john"), ("more", "box")],
		"the tail keeps its speakers through the move"
	);
	assert_eq!(
		path
			.iter()
			.map(|&i| tree.nodes[i].key.clone())
			.collect::<Vec<_>>(),
		moved,
		"and the same two keys: the tail is moved, not replayed"
	);
}

fn make_msg(role: Role, content: Option<&str>) -> Message {
	Message::new(role, content.map(|s| s.to_string()))
}

/// A node in a tree built by hand, signed the way a door leaves one: a
/// person's line carries their name, the box's own words need none.
fn said(tree: &mut ConversationTree, parent: Option<usize>, message: Message) -> usize {
	let role = message.role;
	let idx = tree.add_node(parent, message);
	if role == Role::User {
		tree.nodes[idx].author = "a_door".to_string();
	}
	idx
}

fn make_tool_call_msg(id: &str, func_name: &str) -> Message {
	Message::assistant_tool_calls(None, vec![ToolCall {
		id: id.to_string(),
		tool_type: "function".to_string(),
		function: FunctionCall {
			name: func_name.to_string(),
			arguments: "{}".to_string(),
		},
	}])
}

fn make_tool_resp_msg(id: &str, content: &str) -> Message {
	Message {
		tool_call_id: Some(id.to_string()),
		..Message::new(Role::Tool, Some(content.to_string()))
	}
}

fn mock_metrics() -> ClientMetrics {
	ClientMetrics {
		from: None,
		to: None,
		first_seen: 0,
		last_seen: 0,
		turn_count: 0,
		branch_count: 0,
		last_context: None,
		..Default::default()
	}
}

#[test]
fn test_complex_tool_recovery() {
	// Scenario:
	// user: whats 5+7
	// assistant: tool_call
	// tool: its BLAH
	// assistant: its BLAH
	// user: ok wow            <-
	// assistant: nice right   <- Make sure that on this query previous assistant/tool call messages don't get deleted

	let mut tree = ConversationTree::new("complex_test".to_string(), mock_metrics());

	let m1 = make_msg(Role::User, Some("whats 5+7"));
	let m2 = make_tool_call_msg("call_1", "calc");
	let m3 = make_tool_resp_msg("call_1", "12");
	let m4 = make_msg(Role::Assistant, Some("its 12"));

	// 1. Initial conversation flow setup in tree
	let n1 = tree.add_node(None, m1.clone());
	let n2 = tree.add_node(Some(n1), m2.clone());
	let n3 = tree.add_node(Some(n2), m3.clone());
	let n4 = tree.add_node(Some(n3), m4.clone());

	// 2. Client sends history: [User(5+7), Asst(12), User(ok wow)]
	// Note: Client hides ToolCall and ToolResp
	let m5 = make_msg(Role::User, Some("ok wow"));
	let history = vec![m1.clone(), m4.clone(), m5.clone()];

	// Match against tree
	let leaf = tree.find_leaf_for_history(&history);

	// Should match n4 (Asst: its 12)
	assert_eq!(leaf, Some(n4));

	// If we get history from leaf, it should include tools
	let recovered_history = tree.get_history(leaf.unwrap());
	assert_eq!(recovered_history.len(), 4); // [m1, m2, m3, m4]
	assert_eq!(recovered_history[1].role, Role::Assistant); // tool call
	assert!(recovered_history[1].tool_calls.is_some());

	// 3. Add the new user message
	let n5 = tree.add_node(leaf, m5.clone());

	// Verify full chain
	let final_history = tree.get_history(n5);
	assert_eq!(final_history.len(), 5); // [m1, m2, m3, m4, m5]
}

#[test]
fn test_turn_ending_in_a_note_stays_matchable() {
	// A turn that spends its tool budget ends with a proxy-written note. As long
	// as that note is recorded in the tree, the next request re-attaches *after*
	// the tool results instead of branching off the root and losing them.
	let mut tree = ConversationTree::new("budget_test".to_string(), mock_metrics());

	let u1 = make_msg(Role::User, Some("compare X and Y"));
	let call = make_tool_call_msg("call_1", "web_search");
	let result = make_tool_resp_msg("call_1", "{\"results\":[]}");
	let note = make_msg(Role::Assistant, Some("[Tool budget reached]"));

	let n1 = tree.add_node(None, u1.clone());
	let n2 = tree.add_node(Some(n1), call);
	let n3 = tree.add_node(Some(n2), result);
	let n4 = tree.add_node(Some(n3), note.clone());

	// The client only echoes back user/assistant content.
	let history = vec![u1, note, make_msg(Role::User, Some("go ahead"))];
	let (leaf, consumed) = tree.match_history(&history);

	assert_eq!(leaf, Some(n4), "should re-attach after the tool results");
	assert_eq!(consumed, 2, "only the new user message is unmatched");
	assert_eq!(
		tree.get_history(n4).len(),
		4,
		"tool call + result stay in the model's context"
	);
}

#[test]
fn test_assistant_text_split_across_tool_calls_matches() {
	// The model wrote text before each tool call; the client displays (and sends
	// back) the concatenation of all of it as one assistant message.
	let mut tree = ConversationTree::new("chain_test".to_string(), mock_metrics());

	let u1 = make_msg(Role::User, Some("chart my data"));
	let part1 =
		Message::assistant_tool_calls(Some("Sure, one sec. ".to_string()), vec![ToolCall {
			id: "call_1".to_string(),
			tool_type: "function".to_string(),
			function: FunctionCall {
				name: "gen_chart".to_string(),
				arguments: "{}".to_string(),
			},
		}]);
	let result = make_tool_resp_msg("call_1", "/charts/lipug.svg");
	let part2 = make_msg(Role::Assistant, Some("Here it is!"));

	let n1 = tree.add_node(None, u1.clone());
	let n2 = tree.add_node(Some(n1), part1);
	let n3 = tree.add_node(Some(n2), result);
	let n4 = tree.add_node(Some(n3), part2);

	let displayed = make_msg(Role::Assistant, Some("Sure, one sec. Here it is!"));
	let history = vec![u1, displayed, make_msg(Role::User, Some("thanks"))];
	let (leaf, consumed) = tree.match_history(&history);

	assert_eq!(leaf, Some(n4));
	assert_eq!(consumed, 2);
}

#[test]
fn test_turn_ending_in_tool_traffic_continues_after_it() {
	// The model went straight to a tool call and the user interrupted before any
	// text was written. The client has nothing to echo for that turn, so its
	// history is two user messages in a row. Attaching the second one to the
	// first (rather than after the tool result) would drop the search results
	// from the model's context and make it redo the work.
	let mut tree = ConversationTree::new("tool_tail_test".to_string(), mock_metrics());

	let u1 = make_msg(Role::User, Some("is the pixel 11 worth it?"));
	let call = make_tool_call_msg("call_1", "web_search");
	let result = make_tool_resp_msg("call_1", "{\"results\":[]}");

	let n1 = tree.add_node(None, u1.clone());
	let n2 = tree.add_node(Some(n1), call);
	let n3 = tree.add_node(Some(n2), result);

	let u2 = make_msg(Role::User, Some("from the 9 pro specifically"));
	let (leaf, consumed) = tree.match_history(&[u1, u2.clone()]);

	assert_eq!(leaf, Some(n3), "should continue past the tool traffic");
	assert_eq!(consumed, 1);

	let n4 = tree.add_node(leaf, u2);
	assert_eq!(
		tree.get_history(n4).len(),
		4,
		"the search result stays in context"
	);
}

#[test]
fn test_repeated_tool_name_is_not_the_same_message() {
	// A turn that searches twelve times calls `web_search` twelve times. Treating
	// calls as identical because they share a name folds the chain back onto an
	// earlier node and loses every result gathered in between.
	let mut tree = ConversationTree::new("dedupe_test".to_string(), mock_metrics());

	let search = |query: &str| {
		Message::assistant_tool_calls(None, vec![ToolCall {
			id: "call_1".to_string(),
			tool_type: "function".to_string(),
			function: FunctionCall {
				name: "web_search".to_string(),
				arguments: format!("{{\"query\":\"{}\"}}", query),
			},
		}])
	};

	let n1 = tree.add_node(None, make_msg(Role::User, Some("compare them")));
	let a = tree.add_node(Some(n1), search("pixel 11"));
	let b = tree.add_node(Some(n1), search("pixel 9"));
	assert_ne!(a, b, "different queries are different messages");

	assert_eq!(
		tree.add_node(Some(n1), search("pixel 11")),
		a,
		"an identical call is still deduplicated"
	);
}

/// **A reply target is part of the message** (the owner's ruling of 2026-10-04:
/// a reply is a *reference* to the message it answers — `Message::reply_to`).
/// The same words answering a different message are a different message: folding
/// them onto one node loses the second key with nothing said, and that key is
/// exactly what a device's tap-to-jump and the prompt's quote aim at.
#[test]
fn test_a_reply_to_a_different_message_is_a_different_message() {
	let answering = |reply: Option<&str>| Message {
		reply_to: reply.map(str::to_string),
		..make_msg(Role::User, Some("yes, the boat one"))
	};

	assert!(
		tree::messages_match(&answering(Some("babad")), &answering(Some("babad"))),
		"the same words answering the same message are one message"
	);
	assert!(
		!tree::messages_match(&answering(Some("babad")), &answering(Some("babaf"))),
		"…and answering a different one is another message"
	);
	assert!(
		!tree::messages_match(&answering(Some("babad")), &answering(None)),
		"a reply is not the same message as the words alone"
	);
}

#[test]
fn test_anchor_resume_continues_an_interrupted_turn() {
	// The user stopped the answer mid-way. The client's deepest known node is its
	// own message, but everything below it - tool calls, results, the partial
	// answer the proxy recorded - belongs to that same turn and must stay in
	// context when the conversation continues.
	let mut tree = ConversationTree::new("resume_test".to_string(), mock_metrics());

	let n1 = tree.add_node(None, make_msg(Role::User, Some("research this")));
	let n2 = tree.add_node(Some(n1), make_tool_call_msg("call_1", "web_search"));
	let n3 = tree.add_node(Some(n2), make_tool_resp_msg("call_1", "{}"));
	let n4 = tree.add_node(Some(n3), make_msg(Role::Assistant, Some("So far I fou")));

	assert_eq!(tree.resume_leaf(n1), n4);

	// A later user turn is somebody else's continuation, not part of this one.
	tree.add_node(Some(n4), make_msg(Role::User, Some("go on")));
	assert_eq!(tree.resume_leaf(n1), n4);
}

#[test]
fn test_node_keys_and_branch_links_survive_reload() {
	// Keys are what clients anchor on and what branch headers point at, so they
	// have to mean the same thing after a save/load cycle - including for a
	// branch that is written to the file before the branch holding its parent.
	let mut tree = ConversationTree::new("reload_test".to_string(), mock_metrics());

	let n1 = said(&mut tree, None, make_msg(Role::User, Some("hello")));
	let n2 = tree.add_node(Some(n1), make_tool_call_msg("call_1", "web_search"));
	tree.add_node(Some(n2), make_tool_resp_msg("call_1", "{}"));
	let n4 = said(
		&mut tree,
		Some(n1),
		make_msg(Role::User, Some("actually, this")),
	);
	let n5 = tree.add_node(Some(n4), make_msg(Role::Assistant, Some("sure")));
	let n6 = tree.add_node(Some(n4), make_msg(Role::Assistant, Some("alternatively")));

	let keys: Vec<String> = tree.nodes.iter().map(|n| n.key.clone()).collect();
	let parsed = from_markdown(&to_markdown(&tree).expect("a signed tree writes"))
		.expect("parse markdown");

	assert_eq!(parsed.nodes.len(), tree.nodes.len());
	for key in &keys {
		let idx = parsed.node_by_key(key).expect("key survives the reload");
		let original = tree.node_by_key(key).unwrap();
		assert_eq!(
			parsed.nodes[idx].message.content,
			tree.nodes[original].message.content
		);
	}

	// Both answers still hang off the same question.
	let parent_of = |key: &str| {
		let idx = parsed.node_by_key(key).unwrap();
		parsed.nodes[idx]
			.parent_id
			.map(|p| parsed.nodes[p].key.clone())
	};
	assert_eq!(parent_of(&keys[n5]), Some(keys[n4].clone()));
	assert_eq!(parent_of(&keys[n6]), Some(keys[n4].clone()));
}

/// Load every conversation on disk and re-serialize it, checking that nothing
/// is lost or duplicated. Ignored by default: it reads the real data directory,
/// which is empty on a fresh checkout. Run it after changing the file format:
/// `cargo test corpus_round_trips -- --ignored --nocapture`
#[test]
#[ignore]
fn corpus_round_trips() {
	let dir = crate::config::data_dir().join("conversations");
	let Ok(entries) = std::fs::read_dir(&dir) else {
		return;
	};
	// One dir per user since the wire-in; pre-wire-in files sit at the top.
	let files = entries.flatten().flat_map(|entry| {
		let path = entry.path();
		if path.is_dir() {
			std::fs::read_dir(&path)
				.map(|d| d.flatten().map(|e| e.path()).collect::<Vec<_>>())
				.unwrap_or_default()
		} else {
			vec![path]
		}
	});

	let (mut checked, mut detached) = (0, 0);
	for path in files {
		if path.extension().is_none_or(|e| e != "md") {
			continue;
		}
		let raw = std::fs::read_to_string(&path).expect("read");
		let tree = from_markdown(&raw).unwrap_or_else(|| panic!("parse {}", path.display()));
		let again =
			from_markdown(&to_markdown(&tree).expect("a signed tree writes")).expect("reparse");

		assert_eq!(
			tree.nodes.len(),
			again.nodes.len(),
			"{} changed size on re-save",
			path.display()
		);
		for node in &tree.nodes {
			let idx = again
				.node_by_key(&node.key)
				.unwrap_or_else(|| panic!("{}: lost node {}", path.display(), node.key));
			assert_eq!(again.nodes[idx].message.content, node.message.content);
			assert_eq!(
				again.nodes[idx].parent_id.map(|p| &again.nodes[p].key),
				node.parent_id.map(|p| &tree.nodes[p].key),
				"{}: node {} moved",
				path.display(),
				node.key
			);
		}
		// A conversation has one root; more means a branch lost its parent.
		let roots = tree.nodes.iter().filter(|n| n.parent_id.is_none()).count();
		if roots > 1 {
			println!("{}: {} roots", path.display(), roots);
			detached += 1;
		}
		checked += 1;
	}
	println!(
		"round-tripped {} conversations ({} with detached branches)",
		checked, detached
	);
}

#[test]
fn test_extra_roots_are_not_dropped_on_save() {
	// A second root means something went wrong earlier (a client history that
	// matched nothing), but losing the messages underneath it on the next save
	// is worse than keeping a detached thread around.
	let mut tree = ConversationTree::new("roots_test".to_string(), mock_metrics());

	let a = said(&mut tree, None, make_msg(Role::User, Some("first thread")));
	tree.add_node(Some(a), make_msg(Role::Assistant, Some("hi")));
	let b = said(
		&mut tree,
		None,
		make_msg(Role::User, Some("orphaned thread")),
	);
	tree.add_node(Some(b), make_msg(Role::Assistant, Some("also hi")));

	let parsed = from_markdown(&to_markdown(&tree).expect("a signed tree writes"))
		.expect("parse markdown");
	assert_eq!(parsed.nodes.len(), 4);
	assert!(parsed.node_by_key(&tree.nodes[b].key).is_some());
}

#[test]
fn test_overwrite_prevention() {
	// Ensure that if we send the same message again, we don't create a duplicate node
	let mut tree = ConversationTree::new("overwrite_test".to_string(), mock_metrics());
	let m1 = make_msg(Role::User, Some("hi"));

	let n1 = tree.add_node(None, m1.clone());
	let n1_duplicate = tree.add_node(None, m1.clone());

	assert_eq!(n1, n1_duplicate);
	assert_eq!(tree.nodes.len(), 1);

	let m2 = make_msg(Role::Assistant, Some("hi there"));
	let n2 = tree.add_node(Some(n1), m2.clone());
	let n2_duplicate = tree.add_node(Some(n1), m2.clone());

	assert_eq!(n2, n2_duplicate);
	assert_eq!(tree.nodes.len(), 2);
}

#[test]
fn test_persistence_with_metrics() {
	// 1. Create and populate
	let _ = std::fs::remove_file(conversation_path("tester", "persist_test"));
	let mut tree = ConversationTree::new("persist_test".to_string(), ClientMetrics {
		from: Some("1.2.3.4 + TestAgent".to_string()),
		to: Some("localhost".to_string()),
		first_seen: 100,
		last_seen: 100,
		turn_count: 0,
		branch_count: 0,
		last_context: None,
		..Default::default()
	});

	let m1 = make_msg(Role::User, Some("hello"));
	said(&mut tree, None, m1.clone());

	// 2. Save: each one is a new version
	save_conversation(None, "tester", &mut tree).expect("Save failed");
	assert_eq!(tree.metrics.seq, 1);
	save_conversation(None, "tester", &mut tree).expect("Save failed");
	assert_eq!(tree.metrics.seq, 2);

	// 3. Load via manager
	let loaded = load_conversation("tester", "persist_test").expect("Load failed");

	// 4. Verify
	assert_eq!(loaded.id, "persist_test");
	assert_eq!(loaded.metrics.seq, 2);
	assert_eq!(loaded.metrics.from.as_deref(), Some("1.2.3.4 + TestAgent"));
	assert_eq!(loaded.nodes.len(), 1);
	assert_eq!(loaded.nodes[0].message.content.as_deref(), Some("hello"));

	// Cleanup
	let _ = std::fs::remove_file(
		crate::config::data_dir().join("conversations/tester/persist_test.md"),
	);
}

#[test]
fn test_get_or_create_conversation_matching() {
	// Trees should only contain user/assistant/tool messages, no system.
	// get_or_create matches based on first user message.

	let ip = "127.0.0.1";
	let init_msg = "Hi";

	let mut tree = get_or_create_conversation("tester", ip, init_msg, None);
	let id = tree.id.clone();
	// A dead run may have left this behind, and a save refuses a file it
	// cannot parse (`save_conversation`). Only this test's own file: a
	// neighbour process may be saving into the same folder.
	let _ = std::fs::remove_file(conversation_path("tester", &id));

	// Add only user message (no system - that's handled separately)
	let m_user = make_msg(Role::User, Some(init_msg));
	said(&mut tree, None, m_user);

	save_conversation(None, "tester", &mut tree).unwrap();

	// Call again - should load the same tree
	let tree2 = get_or_create_conversation("tester", ip, init_msg, None);
	assert_eq!(tree2.id, id, "Should return same ID");
	assert_eq!(tree2.nodes.len(), 1, "Should load existing node");
	assert_eq!(tree2.nodes[0].message.role, Role::User);

	// Cleanup
	let _ = std::fs::remove_file(
		crate::config::data_dir().join(format!("conversations/tester/{}.md", id)),
	);
}

#[test]
fn test_tree_no_system_messages() {
	// Trees should NOT store system messages.
	// System prompt is injected by the proxy at request time.
	//
	// Tree structure: user("hello") -> assistant("hi") -> user("bye")
	// No system messages in tree at all.

	let mut tree = ConversationTree::new("no_sys_test".to_string(), mock_metrics());

	let user1 = make_msg(Role::User, Some("hello"));
	let asst1 = make_msg(Role::Assistant, Some("hi"));
	let user2 = make_msg(Role::User, Some("bye"));

	let user1_id = tree.add_node(None, user1.clone());
	let asst1_id = tree.add_node(Some(user1_id), asst1.clone());
	let user2_id = tree.add_node(Some(asst1_id), user2.clone());

	// Verify no system messages in tree
	assert_eq!(tree.nodes.len(), 3);
	assert!(tree.nodes.iter().all(|n| n.message.role != Role::System));

	// History from tree has no system messages
	let history = tree.get_history(user2_id);
	assert_eq!(history.len(), 3);
	assert_eq!(history[0].role, Role::User);
	assert_eq!(history[1].role, Role::Assistant);
	assert_eq!(history[2].role, Role::User);

	// Matching works with messages that have no system
	let client_history = vec![user1.clone(), asst1.clone()];
	let leaf = tree.find_leaf_for_history(&client_history);
	assert_eq!(leaf, Some(asst1_id));
}

#[test]
fn test_tree_branching() {
	// Test that tree branches correctly when user sends different follow-up.
	//
	// Tree:
	//   user("hello") -> assistant("hi") -> user("bye")
	//                                   \-> user("thanks")

	let mut tree = ConversationTree::new("branch_test".to_string(), mock_metrics());

	let user1 = make_msg(Role::User, Some("hello"));
	let asst1 = make_msg(Role::Assistant, Some("hi"));
	let user2a = make_msg(Role::User, Some("bye"));
	let user2b = make_msg(Role::User, Some("thanks"));

	let user1_id = tree.add_node(None, user1.clone());
	let asst1_id = tree.add_node(Some(user1_id), asst1.clone());
	let user2a_id = tree.add_node(Some(asst1_id), user2a.clone());
	let user2b_id = tree.add_node(Some(asst1_id), user2b.clone());

	// Verify tree structure
	assert_eq!(tree.nodes.len(), 4);
	assert_eq!(tree.nodes[asst1_id].children.len(), 2);
	assert!(tree.nodes[asst1_id].children.contains(&user2a_id));
	assert!(tree.nodes[asst1_id].children.contains(&user2b_id));

	// History for each branch
	let history_a = tree.get_history(user2a_id);
	let history_b = tree.get_history(user2b_id);

	assert_eq!(history_a.len(), 3);
	assert_eq!(history_a[2].content.as_deref(), Some("bye"));

	assert_eq!(history_b.len(), 3);
	assert_eq!(history_b[2].content.as_deref(), Some("thanks"));
}

// ============================================================================
// TAVLA-4: a save lands whole, and never over a transcript it can't read
// ============================================================================

/// A fresh, empty conversations dir for `user`, and the path `id` saves to.
fn user_file(user: &str, id: &str) -> std::path::PathBuf {
	// This process's own home, emptied, before the first `data_dir` read: the
	// path below is `common::home::local("tavla")` plus a name, and one
	// process per test under nextest means a call per test is a home per test.
	common::test_env::own_home();
	let dir = crate::config::data_dir().join("conversations").join(user);
	std::fs::remove_dir_all(&dir).ok();
	std::fs::create_dir_all(&dir).unwrap();
	dir.join(format!("{id}.md"))
}

/// The path `id` saves to, touching nothing: for a test that shares the
/// folder with a neighbour's process and only wants its own file out of the
/// way ([`user_file`] clears the whole folder, which is a neighbour's file
/// too).
fn conversation_path(user: &str, id: &str) -> std::path::PathBuf {
	// The home first, as [`user_file`] does — `crate::config::data_dir` is the
	// process's home plus a name.
	common::test_env::own_home();
	crate::config::data_dir()
		.join("conversations")
		.join(user)
		.join(format!("{id}.md"))
}

#[test]
fn a_save_lands_whole_and_leaves_no_tmp() {
	let path = user_file("atomic_tester", "babab_dabab");
	let mut tree =
		ConversationTree::new("babab_dabab".to_string(), ClientMetrics::default());
	said(&mut tree, None, make_msg(Role::User, Some("hello")));
	save_conversation(None, "atomic_tester", &mut tree).unwrap();
	assert!(path.exists());
	let mut tmp = path.clone().into_os_string();
	tmp.push(".tmp");
	assert!(
		!std::path::Path::new(&tmp).exists(),
		"the save leaves nothing beside the file"
	);
	let loaded = load_conversation("atomic_tester", "babab_dabab").unwrap();
	assert_eq!(loaded.nodes[0].message.content.as_deref(), Some("hello"));
}

/// **The writer is the state's, and a test can install its own.** No
/// process-wide install: a [`spine::Writer`] over a spine of this test's own
/// is passed to the save, the user's message lands as a fact under their
/// name, and the file is still the save's own bytes. A save with `None`
/// (every other test here) is the file-only shape.
#[test]
fn a_writer_passed_to_the_save_makes_it_a_fact() {
	let (user, id) = ("writer_tester", "babab_dabab");
	let path = user_file(user, id);
	let spine_dir = path.parent().unwrap();
	let spine: common::utils::LockedAtomic<Arc<spine::Spine>> =
		Arc::new(std::sync::RwLock::new(Arc::new(spine::boot_at(
			&spine_dir.join(format!("{id}.spine.redb")),
		))));
	let writer = spine::Writer::new(spine.clone(), "box".into());

	let mut tree = ConversationTree::new(id.to_string(), ClientMetrics::default());
	let idx = tree.add_node(None, make_msg(Role::User, Some("hello")));
	tree.set_head(Some(idx));
	save_conversation(Some(&writer), user, &mut tree).unwrap();

	assert!(path.exists());
	let facts = spine.rlock().facts();
	assert_eq!(facts.len(), 2, "the message and the head it moved");
	assert_eq!(facts[0].author, user, "the person says their own words");
	assert_eq!(facts[0].op.counter, 1);
	assert!(
		matches!(facts[1].op.op, spine::Op::HeadMoved { .. }),
		"the moved head is a register"
	);
}

/// **The key `pending` carries is a placeholder, not a promise.** A turn mints
/// its pending node free in the tree (`proxy::chat_endpoint`) and devices
/// render that key while the answer streams. Through a writer the finishing
/// save rekeys every new node to its content-derived spelling
/// ([`spine::node_key`]), so the settled message's key is a *different*
/// string. Nothing depends on them matching: the ghost dies by `seq`, and the
/// view answers `pending: null` the moment the save lands
/// (`docs/tavla_sync.md`).
#[test]
fn a_writer_rekeys_the_node_a_pending_key_only_guessed() {
	let (user, id) = ("pending_drift", "babab_dabab");
	let path = user_file(user, id);
	let spine_dir = path.parent().unwrap();
	let spine: common::utils::LockedAtomic<Arc<spine::Spine>> =
		Arc::new(std::sync::RwLock::new(Arc::new(spine::boot_at(
			&spine_dir.join(format!("{id}.spine.redb")),
		))));
	let writer = spine::Writer::new(spine.clone(), "box".into());

	// The ask, saved first — the shape a turn begins from.
	let mut tree = ConversationTree::new(id.to_string(), ClientMetrics::default());
	let ask = tree.add_node(None, make_msg(Role::User, Some("hello")));
	tree.set_head(Some(ask));
	save_conversation(Some(&writer), user, &mut tree).unwrap();
	let ask_key = tree.nodes[ask].key.clone();

	// The turn starts: `pending` carries a key minted free in the tree.
	let pending = tree.mint_key();

	// The answer arrives; the turn's finish adds it and saves.
	let idx = tree.add_node(Some(ask), Message::assistant(Some("hi".to_string())));
	tree.set_head(Some(idx));
	save_conversation(Some(&writer), user, &mut tree).unwrap();

	let settled = tree.nodes[idx].key.clone();
	assert_ne!(
		settled, pending,
		"the save rekeys the answer; the pending key was a guess"
	);
	assert_eq!(
		settled,
		spine::node_key(Some(&ask_key), "box", 1, &tree.nodes[idx].message),
		"the settled key is the box's content-derived one"
	);
	assert!(
		std::fs::read_to_string(&path).unwrap().contains(&settled),
		"the fact and the file agree"
	);
}

#[test]
fn a_torn_transcript_is_never_written_over() {
	let (user, id) = ("torn_tester", "babab_dabab");
	let path = user_file(user, id);
	// What a crash mid-write leaves behind: bytes that aren't a transcript.
	let torn = "# Conversat";
	std::fs::write(&path, torn).unwrap();
	assert_eq!(
		load_conversation(user, id).unwrap_err().kind(),
		std::io::ErrorKind::InvalidData
	);

	// A tree that believes it is this conversation is refused, with a
	// sentence, and the bytes on disk are the same bytes after.
	let mut tree = ConversationTree::new(id.to_string(), ClientMetrics::default());
	tree.add_node(None, make_msg(Role::User, Some("hello")));
	let err = save_conversation(None, user, &mut tree).unwrap_err();
	assert_eq!(err.kind(), std::io::ErrorKind::InvalidData);
	assert!(err.to_string().contains("damaged"), "{err}");
	assert_eq!(std::fs::read_to_string(&path).unwrap(), torn);
	assert_eq!(tree.metrics.seq, 0, "a refused save is no version");
}

#[test]
fn a_minted_id_never_lands_on_a_torn_file() {
	let user = "torn_minter";
	let dir = user_file(user, "unused").parent().unwrap().to_path_buf();
	// The id a plain client's first message would mint…
	let first = get_or_create_conversation(user, "10.0.0.1", "first words", None);
	assert!(first.nodes.is_empty());
	// …is taken by a file that won't parse.
	let path = dir.join(format!("{}.md", first.id));
	std::fs::write(&path, "not a transcript\n").unwrap();
	let again = get_or_create_conversation(user, "10.0.0.1", "first words", None);
	assert_ne!(
		again.id, first.id,
		"an unreadable file is taken, never reused"
	);
	assert!(again.nodes.is_empty());
	assert_eq!(
		std::fs::read_to_string(&path).unwrap(),
		"not a transcript\n"
	);
}

// ============================================================================
// TAVLA-9.1: a room is its people, one file each
// ============================================================================

/// **A save lands the whole room.** Through a writer the save commits the
/// room's register and writes one file per member from the fold — the same
/// bytes, `docs/tavla.md` §1's placement — so a member's next fetch on this
/// box is the conversation the facts hold. A member the room lets go keeps no
/// copy, and a save that moved nothing adds nothing.
#[test]
fn a_saved_room_lands_one_file_per_member() {
	let (user, id) = ("room_saver", "babab_dabab");
	let path = user_file(user, id);
	let roomi = crate::config::data_dir()
		.join("conversations")
		.join("roomi");
	std::fs::remove_dir_all(&roomi).ok();
	let spine_dir = path.parent().unwrap();
	let spine: common::utils::LockedAtomic<Arc<spine::Spine>> =
		Arc::new(std::sync::RwLock::new(Arc::new(spine::boot_at(
			&spine_dir.join(format!("{id}.spine.redb")),
		))));
	let writer = spine::Writer::new(spine.clone(), "box".into());

	let mut tree = ConversationTree::new(id.to_string(), ClientMetrics::default());
	let ask = tree.add_node(None, make_msg(Role::User, Some("hello everyone")));
	tree.set_head(Some(ask));
	tree.metrics.members = Some(vec!["roomi".into(), user.into()]);
	tree.metrics.assistant = Some(true);
	save_conversation(Some(&writer), user, &mut tree).unwrap();

	let mine = std::fs::read_to_string(&path).unwrap();
	let theirs = std::fs::read_to_string(roomi.join(format!("{id}.md"))).unwrap();
	assert_eq!(mine, theirs, "one room, one view, one file per member");
	assert!(mine.contains("members: room_saver, roomi\n"), "{mine}");
	assert!(mine.contains("assistant: yes\n"), "{mine}");
	assert!(
		spine
			.rlock()
			.facts()
			.iter()
			.any(|fact| matches!(fact.op.op, spine::Op::MembersSet { .. })),
		"the room is a fact, like every other register"
	);

	// A save that moved nothing writes no register and no file.
	let landed = spine.rlock().facts().len();
	save_conversation(Some(&writer), user, &mut tree).unwrap();
	assert_eq!(
		spine.rlock().facts().len(),
		landed,
		"a save that moved nothing adds nothing"
	);
	let moved = std::fs::metadata(&path).unwrap().modified().unwrap();
	std::thread::sleep(std::time::Duration::from_millis(10));
	save_conversation(Some(&writer), "roomi", &mut tree).unwrap();
	assert_eq!(
		std::fs::metadata(&path).unwrap().modified().unwrap(),
		moved,
		"and rewrites no member's file with the same bytes"
	);

	// The room lets roomi go: their file goes with them.
	tree.metrics.members = Some(vec![user.to_string()]);
	save_conversation(Some(&writer), user, &mut tree).unwrap();
	assert!(
		!roomi.join(format!("{id}.md")).exists(),
		"a room you left leaves nothing readable behind"
	);
	assert!(path.exists(), "and the room keeps its own file");
	assert!(
		std::fs::read_to_string(&path)
			.unwrap()
			.contains("members: room_saver\n"),
		"which now says who is in it"
	);
	assert_eq!(
		load_conversation(user, id).unwrap().metrics.members,
		Some(vec![user.to_string()]),
		"and it reads back as the room it is"
	);
	assert_eq!(
		load_conversation("roomi", id).unwrap_err().kind(),
		std::io::ErrorKind::NotFound,
		"a member the room let go has no transcript to load — the doors' 404, at the file"
	);
}

/// **A conversation that will not parse is said, not silently gone**
/// (`docs/tavla.md` §1): the drawer and search read [`list_conversations`],
/// which skips a file it cannot load — and `save_conversation` refuses to
/// overwrite that same file, so a skip in silence is a conversation that
/// exists and is nowhere. The line names it and says why
/// (`conversation <id>: <why>`); `cargo test` installs no logger, so the cell
/// installs one and reads it.
#[test]
fn an_unreadable_conversation_is_said_before_it_is_skipped() {
	common::test_env::own_home();
	static SAID: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
	struct Said;
	impl log::Log for Said {
		fn enabled(&self, metadata: &log::Metadata) -> bool {
			metadata.level() <= log::Level::Warn
		}
		fn log(&self, record: &log::Record) { SAID.mlock().push(record.args().to_string()); }
		fn flush(&self) {}
	}
	let _ = log::set_boxed_logger(Box::new(Said));
	log::set_max_level(log::LevelFilter::Warn);

	let user = "unreadable_tester";
	let dir = crate::config::data_dir().join("conversations").join(user);
	let _ = std::fs::remove_dir_all(&dir);
	std::fs::create_dir_all(&dir).expect("a folder for the damaged file");
	let id = u32_to_proquint(0x0A47_0020);
	// A line with no node key: the reader refuses the file whole.
	let damaged = "# Conversation x\n\ncreated: 1\nupdated: 1\nturns: 1\nbranches: 1\nseq: 1\n\n## Main\nuser      [1705340000]: Hello world\n";
	std::fs::write(dir.join(format!("{id}.md")), damaged).expect("the damaged file lands");

	assert!(
		list_conversations(user).is_empty(),
		"a file that will not parse is not a row"
	);
	let said = SAID.mlock().clone();
	let named: Vec<&String> = said
		.iter()
		.filter(|line| line.starts_with(&format!("conversation {id}: ")))
		.collect();
	assert_eq!(named.len(), 1, "once, by name, with a reason: {said:?}");
	assert!(
		named[0].len() > format!("conversation {id}: ").len(),
		"and the reason is there: {}",
		named[0]
	);
}

/// **The one walk that names a file nothing can read** (`manager::survey`).
/// The drawer skips a file it cannot parse with a `warn!` — and only when
/// somebody opens it; this is the inventory an operator asks instead, and it
/// gives each refusal the reader's own reason.
#[test]
fn the_survey_names_every_file_the_reader_refuses() {
	let dir = common::test_env::TmpDir::new("tavla", "survey");
	let root = dir.join("conversations");
	std::fs::create_dir_all(root.join("anna")).expect("a folder");
	// The reader's verdict is the box's own: a signed line reads, a person's
	// line with no name does not
	// (`a_person_s_line_without_a_name_is_not_read`).
	std::fs::write(
		root.join("anna").join("babab_babab.md"),
		"# Conversation babab_babab\n\ncreated: 1\nupdated: 2\nturns: 1\nbranches: 1\nseq: 2\n\n\
		 ## Main\nuser      [1 babab anna]: hello\nassistant [2 babac]: hi\n",
	)
	.expect("a readable transcript");
	std::fs::write(
		root.join("anna").join("babab_babad.md"),
		"# Conversation babab_babad\n\ncreated: 1\nupdated: 2\nturns: 1\nbranches: 1\nseq: 2\n\n\
		 ## Main\nuser      [3 babaf]: hello\nassistant [4 babag]: hi\n",
	)
	.expect("the shape a pre-speaker build wrote");
	// A pre-`family.md` `.json` is deleted, not read — and never counted.
	std::fs::write(root.join("anna").join("old.json"), "{}").expect("a savefile");
	// A folder the doors' path guard would refuse is walked anyway: the walk
	// must not panic on what is on disk.
	std::fs::create_dir_all(root.join(".hidden")).expect("a dot folder");

	let files = survey(&root);
	assert_eq!(
		files.len(),
		2,
		"the .json and the dot folder are not transcripts"
	);
	let sound = files
		.iter()
		.find(|file| file.id == "babab_babab")
		.expect("the readable one");
	assert!(sound.readable.is_ok(), "{:?}", sound.readable);
	assert!(sound.bytes > 0, "and its size is read");
	assert_eq!(sound.user, "anna");
	let broken = files
		.iter()
		.find(|file| file.id == "babab_babad")
		.expect("the refused one");
	let why = broken
		.readable
		.as_ref()
		.expect_err("numbered here, shown there");
	assert!(why.contains("line 10") && why.contains("babaf"), "{why}");
}
