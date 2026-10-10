use super::*;

fn make_msg(role: Role, content: Option<&str>) -> Message {
	Message::new(role, content.map(|s| s.to_string()))
}

fn make_tool_call(id: &str, name: &str, args: &str) -> ToolCall {
	ToolCall {
		id: id.to_string(),
		tool_type: "function".to_string(),
		function: FunctionCall {
			name: name.to_string(),
			arguments: args.to_string(),
		},
	}
}

fn make_metrics() -> ClientMetrics {
	ClientMetrics {
		from: Some("127.0.0.1 + test-agent/1.0".to_string()),
		to: Some("localhost".to_string()),
		first_seen: 1705340000,
		last_seen: 1705349999,
		turn_count: 3,
		branch_count: 1,
		last_context: None,
		..Default::default()
	}
}

// ==========================================================================
// Newline Escaping Tests (Thorough)
// ==========================================================================

#[test]
fn test_escape_unescape_basic() {
	let original = "Hello\nWorld";
	let escaped = escape_newlines(original);
	assert_eq!(escaped, "Hello\\nWorld");
	assert_eq!(unescape_newlines(&escaped), original);
}

#[test]
fn test_escape_unescape_backslash() {
	let original = "path\\to\\file";
	let escaped = escape_newlines(original);
	assert_eq!(escaped, "path\\\\to\\\\file");
	assert_eq!(unescape_newlines(&escaped), original);
}

#[test]
fn test_escape_unescape_mixed() {
	let original = "line1\npath\\to\\file\nline3";
	let escaped = escape_newlines(original);
	assert_eq!(escaped, "line1\\npath\\\\to\\\\file\\nline3");
	assert_eq!(unescape_newlines(&escaped), original);
}

#[test]
fn test_escape_unescape_literal_backslash_n() {
	// Input contains literal \n (two chars: backslash + n), not a newline
	let original = "literal \\n in text";
	let escaped = escape_newlines(original);
	// The backslash gets escaped to \\, so we get \\n
	assert_eq!(escaped, "literal \\\\n in text");
	assert_eq!(unescape_newlines(&escaped), original);
}

#[test]
fn test_escape_unescape_multiple_newlines() {
	let original = "\n\n\n";
	let escaped = escape_newlines(original);
	assert_eq!(escaped, "\\n\\n\\n");
	assert_eq!(unescape_newlines(&escaped), original);
}

#[test]
fn test_escape_unescape_leading_trailing_newlines() {
	let original = "\nstart and end\n";
	let escaped = escape_newlines(original);
	assert_eq!(escaped, "\\nstart and end\\n");
	assert_eq!(unescape_newlines(&escaped), original);
}

#[test]
fn test_escape_unescape_empty() {
	assert_eq!(escape_newlines(""), "");
	assert_eq!(unescape_newlines(""), "");
}

#[test]
fn test_escape_unescape_no_special_chars() {
	let original = "plain text without special chars";
	let escaped = escape_newlines(original);
	assert_eq!(escaped, original);
	assert_eq!(unescape_newlines(&escaped), original);
}

#[test]
fn test_escape_unescape_consecutive_backslashes() {
	let original = "double \\\\ backslash";
	let escaped = escape_newlines(original);
	assert_eq!(escaped, "double \\\\\\\\ backslash");
	assert_eq!(unescape_newlines(&escaped), original);
}

#[test]
fn test_escape_unescape_backslash_before_newline() {
	let original = "before\\\nafter";
	let escaped = escape_newlines(original);
	assert_eq!(escaped, "before\\\\\\nafter");
	assert_eq!(unescape_newlines(&escaped), original);
}

#[test]
fn test_escape_windows_path_with_newline() {
	let original = "C:\\Users\\test\nNew line";
	let escaped = escape_newlines(original);
	assert_eq!(escaped, "C:\\\\Users\\\\test\\nNew line");
	assert_eq!(unescape_newlines(&escaped), original);
}

// ==========================================================================
// Strict One Line Per Message Tests
// ==========================================================================

#[test]
fn test_strict_one_line_per_message() {
	let metrics = make_metrics();
	let mut tree = ConversationTree::new("test-oneline".to_string(), metrics);

	// Add messages with various content that could break line boundaries
	let multiline = "Line 1\nLine 2\nLine 3\nLine 4 with \\backslash";
	let n1 = add_node_with_timestamp(
		&mut tree,
		None,
		make_msg(Role::User, Some(multiline)),
		1705340000,
	);
	add_node_with_timestamp(
		&mut tree,
		Some(n1),
		make_msg(Role::Assistant, Some("Response\nwith\nnewlines")),
		1705340005,
	);

	let md = to_markdown(&tree).expect("a signed tree writes");

	// Verify: each non-empty, non-header line should be a complete message or branch marker
	for line in md.lines() {
		let line = line.trim();
		if line.is_empty() {
			continue;
		}
		if line.starts_with('#') {
			continue; // Header
		}
		if line.starts_with("from:")
			|| line.starts_with("to:")
			|| line.starts_with("created:")
			|| line.starts_with("updated:")
			|| line.starts_with("turns:")
			|| line.starts_with("branches:")
			|| line.starts_with("seq:")
		{
			continue; // Metadata
		}
		if line.starts_with("|-> ") {
			continue; // Branch marker
		}

		// Must be a message line - verify it has proper format
		assert!(
			line.contains('[') && line.contains("]: "),
			"Line should be a complete message: {}",
			line
		);
		// Verify no raw newlines in the middle (would have split into multiple lines)
		assert!(
			!line.contains('\n'),
			"Message should not contain raw newlines: {}",
			line
		);
	}

	// Verify roundtrip preserves content
	let parsed = from_markdown(&md).expect("should parse");
	assert_eq!(parsed.nodes[0].message.content.as_deref(), Some(multiline));
}

#[test]
fn test_tool_response_multiline_strict() {
	let metrics = make_metrics();
	let mut tree = ConversationTree::new("test-tool-strict".to_string(), metrics);

	let n1 = add_node_with_timestamp(
		&mut tree,
		None,
		make_msg(Role::User, Some("Search")),
		1705340000,
	);

	let tool_call_msg = Message::assistant_tool_calls(None, vec![make_tool_call(
		"bafoj",
		"search",
		r#"{"q":"test"}"#,
	)]);
	let n2 = add_node_with_timestamp(&mut tree, Some(n1), tool_call_msg, 1705340005);

	// Tool response with complex multiline content
	let multiline_response =
		"Result 1: Found\nResult 2: Also found\nPath: C:\\Users\\test\\file.txt";
	let tool_resp_msg = Message::tool("bafoj", multiline_response.to_string());
	add_node_with_timestamp(&mut tree, Some(n2), tool_resp_msg, 1705340010);

	let md = to_markdown(&tree).expect("a signed tree writes");

	// Count actual lines for tool response
	let tool_lines: Vec<&str> = md
		.lines()
		.filter(|l| l.trim().starts_with("tool"))
		.collect();
	assert_eq!(
		tool_lines.len(),
		1,
		"Tool response should be exactly one line"
	);

	// Verify the line format
	let tool_line = tool_lines[0];
	assert!(
		tool_line.contains("[1705340010 ") && tool_line.contains(" bafoj]:"),
		"Should have timestamp, node key and call ID in bracket"
	);

	// Verify roundtrip
	let parsed = from_markdown(&md).expect("should parse");
	assert_eq!(
		parsed.nodes[2].message.content.as_deref(),
		Some(multiline_response)
	);
	assert_eq!(
		parsed.nodes[2].message.tool_call_id.as_deref(),
		Some("bafoj")
	);
}

// ==========================================================================
// Tool Call Format Tests
// ==========================================================================

#[test]
fn test_tool_call_new_format() {
	let metrics = make_metrics();
	let mut tree = ConversationTree::new("test-tool-format".to_string(), metrics);

	let n1 = add_node_with_timestamp(
		&mut tree,
		None,
		make_msg(Role::User, Some("Generate an image")),
		1705340000,
	);

	let tool_call_msg = Message::assistant_tool_calls(None, vec![make_tool_call(
		"bafoj",
		"gen_image",
		r#"{"prompt":"cat"}"#,
	)]);
	let n2 = add_node_with_timestamp(&mut tree, Some(n1), tool_call_msg, 1705340005);

	let tool_resp_msg = Message::tool("bafoj", "cat.png".to_string());
	add_node_with_timestamp(&mut tree, Some(n2), tool_resp_msg, 1705340010);

	let md = to_markdown(&tree).expect("a signed tree writes");

	// Verify the format: no "t=" prefix, node key after the timestamp, and
	// the speaker the door put on the person's line.
	let keys: Vec<&str> = tree.nodes.iter().map(|n| n.key.as_str()).collect();
	assert!(
		md.contains(&format!("[1705340000 {} a_door]:", keys[0])),
		"Should have timestamp, node key and speaker without t= prefix"
	);
	assert!(
		md.contains(&format!("[1705340005 {}]:", keys[1])),
		"the box's own words carry no speaker"
	);

	// Verify tool response format (no wrapper)
	assert!(
		md.contains(&format!("[1705340010 {} bafoj]: cat.png", keys[2])),
		"Tool response should be [timestamp key call_id] with direct content"
	);
	assert!(
		!md.contains("[Tool Response"),
		"Should NOT have old Tool Response wrapper"
	);
}

#[test]
fn test_multiple_tool_calls_same_line() {
	let metrics = make_metrics();
	let mut tree = ConversationTree::new("test-multi-tool".to_string(), metrics);

	let n1 = add_node_with_timestamp(
		&mut tree,
		None,
		make_msg(Role::User, Some("Generate two images")),
		1705340000,
	);

	// Assistant makes multiple tool calls
	let tool_call_msg = Message::assistant_tool_calls(None, vec![
		make_tool_call("bafoj", "gen_image", r#"{"prompt":"cat"}"#),
		make_tool_call("bufog", "gen_image", r#"{"prompt":"dog"}"#),
	]);
	let n2 = add_node_with_timestamp(&mut tree, Some(n1), tool_call_msg, 1705340005);

	// Tool responses come separately (different timestamps)
	let tool_resp1 = Message::tool("bafoj", "cat.png".to_string());
	let n3 = add_node_with_timestamp(&mut tree, Some(n2), tool_resp1, 1705340010);

	let tool_resp2 = Message::tool("bufog", "dog.png".to_string());
	add_node_with_timestamp(&mut tree, Some(n3), tool_resp2, 1705340012);

	let md = to_markdown(&tree).expect("a signed tree writes");

	// Verify multiple tool calls on same line
	let assistant_lines: Vec<&str> = md
		.lines()
		.filter(|l| l.trim().starts_with("assistant"))
		.collect();

	// Should have exactly one assistant line with tool calls
	let tool_call_line = assistant_lines
		.iter()
		.find(|l| l.contains("[Tool Call:"))
		.expect("Should have assistant line with tool calls");

	// Both tool calls should be on the same line
	assert!(
		tool_call_line.contains("(id:bafoj)"),
		"Should have first tool call"
	);
	assert!(
		tool_call_line.contains("(id:bufog)"),
		"Should have second tool call"
	);

	// Tool responses should be on separate lines
	let tool_lines: Vec<&str> = md
		.lines()
		.filter(|l| l.trim().starts_with("tool"))
		.collect();
	assert_eq!(
		tool_lines.len(),
		2,
		"Should have 2 separate tool response lines"
	);

	// Verify roundtrip
	let parsed = from_markdown(&md).expect("should parse");
	// 4 nodes: user, assistant (with 2 tool calls), tool resp 1, tool resp 2
	assert_eq!(parsed.nodes.len(), 4);

	let tc = &parsed.nodes[1].message.tool_calls.as_ref().unwrap();
	assert_eq!(tc.len(), 2);
	assert_eq!(tc[0].id, "bafoj");
	assert_eq!(tc[1].id, "bufog");
}

#[test]
fn test_tool_call_with_leading_content_roundtrip() {
	let metrics = make_metrics();
	let mut tree = ConversationTree::new("test-tool-content".to_string(), metrics);

	let n1 = add_node_with_timestamp(
		&mut tree,
		None,
		make_msg(Role::User, Some("Chart my data")),
		1705340000,
	);

	// Assistant streams content before the tool call
	let tool_call_msg = Message::assistant_tool_calls(
		Some("Here's your chart!\nOne moment…".to_string()),
		vec![make_tool_call(
			"bafoj",
			"gen_chart",
			r#"{"data":{"Day 1":4}}"#,
		)],
	);
	let n2 = add_node_with_timestamp(&mut tree, Some(n1), tool_call_msg, 1705340005);

	let tool_resp = Message::tool("bafoj", r#"{"url":"/charts/x.svg"}"#.to_string());
	add_node_with_timestamp(&mut tree, Some(n2), tool_resp, 1705340010);

	let md = to_markdown(&tree).expect("a signed tree writes");

	// Content precedes the tool call marker on the same line, newline-escaped
	assert!(
		md.contains("Here's your chart!\\nOne moment… [Tool Call: gen_chart (id:bafoj)"),
		"content should precede tool call marker: {md}"
	);

	let parsed = from_markdown(&md).expect("should parse");
	let msg = &parsed.nodes[1].message;
	assert_eq!(
		msg.content.as_deref(),
		Some("Here's your chart!\nOne moment…")
	);
	let tc = msg.tool_calls.as_ref().unwrap();
	assert_eq!(tc[0].id, "bafoj");
	assert_eq!(tc[0].function.name, "gen_chart");
	assert_eq!(tc[0].function.arguments, r#"{"data":{"Day 1":4}}"#);
}

#[test]
fn test_json_with_newlines_in_tool_args() {
	let metrics = make_metrics();
	let mut tree = ConversationTree::new("test-json-newlines".to_string(), metrics);

	let n1 = add_node_with_timestamp(
		&mut tree,
		None,
		make_msg(Role::User, Some("Execute code")),
		1705340000,
	);

	// Tool call with JSON containing escaped newlines
	let json_with_newlines =
		r#"{"code":"print('hello')\nprint('world')","path":"C:\\test"}"#;
	let tool_call_msg = Message::assistant_tool_calls(None, vec![make_tool_call(
		"bafoj",
		"execute",
		json_with_newlines,
	)]);
	add_node_with_timestamp(&mut tree, Some(n1), tool_call_msg, 1705340005);

	let md = to_markdown(&tree).expect("a signed tree writes");

	// Verify the JSON newlines are properly escaped in markdown
	// The \n inside the JSON string should become \\n in markdown
	assert!(
		!md.lines().any(|l| l.contains("print('hello')\nprint")),
		"Should not have raw newline in output"
	);

	// Verify roundtrip preserves the JSON
	let parsed = from_markdown(&md).expect("should parse");
	let tc = &parsed.nodes[1].message.tool_calls.as_ref().unwrap()[0];
	assert_eq!(tc.function.arguments, json_with_newlines);
}

// ==========================================================================
// Basic Roundtrip Tests (Updated for new format)
// ==========================================================================

#[test]
fn test_simple_conversation_roundtrip() {
	let metrics = make_metrics();
	let mut tree = ConversationTree::new("test-simple".to_string(), metrics);

	let n1 = add_node_with_timestamp(
		&mut tree,
		None,
		make_msg(Role::User, Some("Hello")),
		1705340000,
	);
	add_node_with_timestamp(
		&mut tree,
		Some(n1),
		make_msg(Role::Assistant, Some("Hi there!")),
		1705340005,
	);

	let md = to_markdown(&tree).expect("a signed tree writes");

	// Verify the line shape: the person's line is signed, the answer's isn't.
	assert!(md.contains(&format!("[1705340000 {} a_door]:", tree.nodes[0].key)));
	assert!(!md.contains("[t="));

	let parsed = from_markdown(&md).expect("should parse");
	assert_eq!(parsed.id, tree.id);
	// Keys survive the round trip: clients anchor on them.
	assert_eq!(parsed.nodes[0].key, tree.nodes[0].key);
	assert_eq!(parsed.nodes[1].key, tree.nodes[1].key);
	assert_eq!(parsed.nodes.len(), tree.nodes.len());
	assert_eq!(
		parsed.nodes[0].message.content,
		tree.nodes[0].message.content
	);
	assert_eq!(
		parsed.nodes[1].message.content,
		tree.nodes[1].message.content
	);
}

#[test]
fn test_multiline_content_roundtrip() {
	let metrics = make_metrics();
	let mut tree = ConversationTree::new("test-multiline".to_string(), metrics);

	let multiline = "First line\nSecond line\nThird line";
	let n1 = add_node_with_timestamp(
		&mut tree,
		None,
		make_msg(Role::User, Some(multiline)),
		1705340000,
	);
	add_node_with_timestamp(
		&mut tree,
		Some(n1),
		make_msg(Role::Assistant, Some("Got it!")),
		1705340005,
	);

	let md = to_markdown(&tree).expect("a signed tree writes");
	assert!(md.contains("First line\\nSecond line\\nThird line"));

	let parsed = from_markdown(&md).expect("should parse");
	assert_eq!(parsed.nodes[0].message.content.as_deref(), Some(multiline));
}

#[test]
fn test_branching_conversation_roundtrip() {
	let metrics = make_metrics();
	let mut tree = ConversationTree::new("test-branch".to_string(), metrics);

	let n1 = add_node_with_timestamp(
		&mut tree,
		None,
		make_msg(Role::User, Some("Hello")),
		1705340000,
	);
	let n2 = add_node_with_timestamp(
		&mut tree,
		Some(n1),
		make_msg(Role::Assistant, Some("Hi there!")),
		1705340005,
	);

	let n3 = add_node_with_timestamp(
		&mut tree,
		Some(n2),
		make_msg(Role::User, Some("Tell me a joke")),
		1705340010,
	);
	add_node_with_timestamp(
		&mut tree,
		Some(n3),
		make_msg(Role::Assistant, Some("Why did the chicken cross the road?")),
		1705340015,
	);

	let b1 = add_node_with_timestamp(
		&mut tree,
		Some(n2),
		make_msg(Role::User, Some("What's the weather?")),
		1705340012,
	);
	add_node_with_timestamp(
		&mut tree,
		Some(b1),
		make_msg(Role::Assistant, Some("It's sunny!")),
		1705340018,
	);

	let md = to_markdown(&tree).expect("a signed tree writes");
	assert!(md.contains("## Main"));
	assert!(md.contains("## Branch 1"));
	assert!(md.contains("|-> Branch 1"));

	let parsed = from_markdown(&md).expect("should parse");
	assert_eq!(parsed.nodes.len(), 6);

	let hi_there_node = parsed
		.nodes
		.iter()
		.find(|n| n.message.content.as_deref() == Some("Hi there!"))
		.expect("should find 'Hi there!' node");
	assert_eq!(hi_there_node.children.len(), 2);
}

#[test]
fn test_metadata_roundtrip() {
	let metrics = ClientMetrics {
		from: Some("192.168.1.100 + Mozilla/5.0".to_string()),
		to: Some("localhost".to_string()),
		first_seen: 1705340000,
		last_seen: 1705349999,
		turn_count: 5,
		branch_count: 2,
		last_context: None,
		seq: 7,
		..Default::default()
	};
	let mut tree = ConversationTree::new("test-meta".to_string(), metrics);
	add_node_with_timestamp(
		&mut tree,
		None,
		make_msg(Role::User, Some("Test")),
		1705340000,
	);

	let md = to_markdown(&tree).expect("a signed tree writes");
	assert!(md.contains("from: 192.168.1.100 + Mozilla/5.0"));
	assert!(md.contains("to: localhost"));
	assert!(md.contains("created: 1705340000"));
	assert!(md.contains("updated: 1705349999"));
	assert!(md.contains("turns: 5"));
	assert!(md.contains("branches: 2"));
	assert!(md.contains("seq: 7"));

	let parsed = from_markdown(&md).expect("should parse");
	assert_eq!(
		parsed.metrics.from,
		Some("192.168.1.100 + Mozilla/5.0".to_string())
	);
	assert_eq!(parsed.metrics.to, Some("localhost".to_string()));
	assert_eq!(parsed.metrics.first_seen, 1705340000);
	assert_eq!(parsed.metrics.last_seen, 1705349999);
	assert_eq!(parsed.metrics.turn_count, 5);
	assert_eq!(parsed.metrics.branch_count, 2);
	assert_eq!(parsed.metrics.seq, 7);

	// A file that omits `seq` (a hand-edit, or a truncation) reads as
	// version 0 — the same default every absent metadata line takes.
	let without = md
		.lines()
		.filter(|l| !l.starts_with("seq: "))
		.collect::<Vec<_>>()
		.join("\n");
	assert_eq!(from_markdown(&without).unwrap().metrics.seq, 0);
}

#[test]
fn test_empty_tree() {
	let metrics = make_metrics();
	let tree = ConversationTree::new("test-empty".to_string(), metrics);

	let md = to_markdown(&tree).expect("a signed tree writes");
	assert!(md.contains("# Conversation test-empty"));
	assert!(md.contains("## Main"));

	let parsed = from_markdown(&md).expect("should parse");
	assert_eq!(parsed.id, "test-empty");
	assert!(parsed.nodes.is_empty());
}

#[test]
fn test_complex_json_in_tool_args() {
	let metrics = make_metrics();
	let mut tree = ConversationTree::new("test-json".to_string(), metrics);

	let n1 = add_node_with_timestamp(
		&mut tree,
		None,
		make_msg(Role::User, Some("Complex request")),
		1705340000,
	);

	let complex_args = r#"{"nested":{"key":"value"},"array":[1,2,3]}"#;
	let tool_call_msg = Message::assistant_tool_calls(None, vec![make_tool_call(
		"bafoj",
		"complex_tool",
		complex_args,
	)]);
	add_node_with_timestamp(&mut tree, Some(n1), tool_call_msg, 1705340005);

	let md = to_markdown(&tree).expect("a signed tree writes");
	let parsed = from_markdown(&md).expect("should parse");

	let tc = &parsed.nodes[1].message.tool_calls.as_ref().unwrap()[0];
	assert_eq!(tc.function.arguments, complex_args);
}

#[test]
fn test_extract_json_object() {
	assert_eq!(
		extract_json_object(r#"{"key":"value"}"#),
		Some(r#"{"key":"value"}"#.to_string())
	);
	assert_eq!(
		extract_json_object(r#"{"nested":{"inner":"val"}}"#),
		Some(r#"{"nested":{"inner":"val"}}"#.to_string())
	);
	assert_eq!(
		extract_json_object(r#"{"with":"string}notend"}"#),
		Some(r#"{"with":"string}notend"}"#.to_string())
	);
	assert_eq!(extract_json_object("not json"), None);
}

/// **A line without a key is not this build's line.** Every line the writer
/// mints carries the node key; a line spelled without one was written by a
/// build that had no keys, and such a file is not read at all — not the
/// messages, and not half of them: a conversation nobody can read is neither
/// shown nor written over (`manager::load_conversation`).
#[test]
fn a_file_from_before_keys_is_not_read() {
	let metrics = "created: 1\nupdated: 1\nturns: 1\nbranches: 1\nseq: 1\n";
	let wordless = format!(
		"# Conversation old\n\n{metrics}\n## Main\nuser      [1705340000]: Hello world\nassistant [1705340005]: Hi there.\n"
	);
	assert!(
		from_markdown(&wordless).is_none(),
		"a line without a key refuses the file"
	);

	// The tool result's pre-key spelling: the call id where the key goes.
	let tool = format!(
		"# Conversation old\n\n{metrics}\n## Main\nuser      [1705340000 babab]: Search\ntool      [1705340010 bafoj]: cat.png\n"
	);
	assert!(
		from_markdown(&tool).is_none(),
		"a tool result with no key refuses the file"
	);

	// A branch header is a key too.
	let branch = format!(
		"# Conversation old\n\n{metrics}\n## Main\nuser      [1705340000 babab anna]: hi\n## Branch 1 (after `assistant: hi`)\nuser      [1705340001 babac anna]: again\n"
	);
	assert!(
		from_markdown(&branch).is_none(),
		"a branch header without a key refuses the file"
	);
}

/// **A person's line carries their name.** The doors sign the asker's message
/// and the fold puts every fact's author on its node; a line with a key but no
/// speaker was written before there were speakers, and is refused rather than
/// read as the conversation's owner. The box's own words need no name — a box
/// with no log has none to sign them with.
#[test]
fn a_person_s_line_without_a_name_is_not_read() {
	let metrics = "created: 1\nupdated: 1\nturns: 1\nbranches: 1\nseq: 1\n";
	let unsigned = format!(
		"# Conversation old\n\n{metrics}\n## Main\nuser      [1705340000 babab]: Hello world\nassistant [1705340005 babac]: Hi there.\n"
	);
	assert!(
		from_markdown(&unsigned).is_none(),
		"a person's line nobody signed refuses the file"
	);
	assert!(
		parse_message_line("user      [1705340000 babab]: hi").is_none(),
		"and the line is not a line"
	);

	// The box's own words are the ones that may stay unsigned: the role is
	// what reads them, on a box with no log as in a view.
	let answer = format!(
		"# Conversation solo\n\n{metrics}\n## Main\nuser      [1705340000 babab anna]: Hello world\nassistant [1705340005 babac]: Hi there.\n"
	);
	let parsed = from_markdown(&answer).expect("a box's unsigned words are a line");
	assert_eq!(parsed.nodes[0].author, "anna");
	assert_eq!(parsed.nodes[1].author, "");
}

#[test]
fn test_parse_message_line_new_format() {
	// Regular message (the format without t=)
	let line = "user      [1705340000 babab a_door]: Hello world";
	let parsed = parse_message_line(line).expect("should parse");
	assert_eq!(parsed.message.role, Role::User);
	assert_eq!(parsed.message.content, Some("Hello world".to_string()));
	assert_eq!(parsed.timestamp, 1705340000);
	assert_eq!(parsed.key, "babab");
	assert_eq!(parsed.author, "a_door");

	// Tool call (the format without t=)
	let line2 = "assistant [1705340005 babad]: [Tool Call: gen_image (id:bafoj) params:{\"prompt\":\"cat\"}]";
	let parsed2 = parse_message_line(line2).expect("should parse");
	assert_eq!(parsed2.message.role, Role::Assistant);
	assert!(parsed2.message.tool_calls.is_some());
	assert_eq!(parsed2.message.tool_calls.as_ref().unwrap()[0].id, "bafoj");

	// Tool response (call id in bracket, after the key)
	let line3 = "tool      [1705340010 babah bafoj]: cat.png";
	let parsed3 = parse_message_line(line3).expect("should parse");
	assert_eq!(parsed3.message.role, Role::Tool);
	assert_eq!(parsed3.message.content, Some("cat.png".to_string()));
	assert_eq!(parsed3.message.tool_call_id, Some("bafoj".to_string()));
	assert_eq!(parsed3.timestamp, 1705340010);
}

#[test]
fn test_full_tool_roundtrip_new_format() {
	let metrics = make_metrics();
	let mut tree = ConversationTree::new("test-full-tool".to_string(), metrics);

	let n1 = add_node_with_timestamp(
		&mut tree,
		None,
		make_msg(Role::User, Some("Generate a cat")),
		1705340000,
	);

	let tool_call_msg = Message::assistant_tool_calls(None, vec![make_tool_call(
		"bafoj",
		"gen_image",
		r#"{"prompt":"cat"}"#,
	)]);
	let n2 = add_node_with_timestamp(&mut tree, Some(n1), tool_call_msg, 1705340005);

	let tool_resp_msg = Message::tool("bafoj", "cat.png".to_string());
	let n3 = add_node_with_timestamp(&mut tree, Some(n2), tool_resp_msg, 1705340010);

	add_node_with_timestamp(
		&mut tree,
		Some(n3),
		make_msg(Role::Assistant, Some("Here is your cat!")),
		1705340015,
	);

	let md = to_markdown(&tree).expect("a signed tree writes");

	// Verify new format
	assert!(md.contains("[Tool Call: gen_image (id:bafoj)"));
	assert!(md.contains(&format!(
		"[1705340010 {} bafoj]: cat.png",
		tree.nodes[2].key
	)));
	assert!(!md.contains("[Tool Response"));
	assert!(!md.contains("[t="));

	let parsed = from_markdown(&md).expect("should parse");
	assert_eq!(parsed.nodes.len(), 4);

	// Check tool call
	let tc = &parsed.nodes[1].message.tool_calls.as_ref().unwrap()[0];
	assert_eq!(tc.function.name, "gen_image");
	assert_eq!(tc.id, "bafoj");

	// Check tool response
	assert_eq!(parsed.nodes[2].message.role, Role::Tool);
	assert_eq!(
		parsed.nodes[2].message.tool_call_id,
		Some("bafoj".to_string())
	);
	assert_eq!(parsed.nodes[2].message.content, Some("cat.png".to_string()));
}

// ==========================================================================
// The file clauses
// ==========================================================================

fn attached(name: &str, id: &str) -> Attachment {
	Attachment {
		id: id.to_string(),
		name: name.to_string(),
	}
}

#[test]
fn test_file_clauses_roundtrip() {
	let mut tree = ConversationTree::new("files".to_string(), make_metrics());
	let message = make_msg(Role::User, Some("what is this?"))
		.with_attachments(vec![attached("cat.png", "hobab_dabab_kizuz_bogab")]);
	add_node_with_timestamp(&mut tree, None, message, 1705340000);

	let md = to_markdown(&tree).expect("a signed tree writes");
	assert!(
		md.contains("what is this? [File: cat.png /kurji/hobab_dabab_kizuz_bogab]"),
		"the clause trails the words, with the route the registry reads:\n{md}"
	);

	let parsed = from_markdown(&md).expect("should parse");
	assert_eq!(
		parsed.nodes[0].message.content.as_deref(),
		Some("what is this?")
	);
	assert_eq!(parsed.nodes[0].message.attachments, vec![attached(
		"cat.png",
		"hobab_dabab_kizuz_bogab"
	)]);
}

#[test]
fn test_several_files_stay_in_order_and_a_bracket_in_a_name_survives() {
	let mut tree = ConversationTree::new("files_many".to_string(), make_metrics());
	let message = make_msg(Role::User, Some("two things")).with_attachments(vec![
		attached("odd ] name.txt", "hobab_dabab_kizuz_bogab"),
		attached("cat.png", "hobab_dabab_kizuz_bodab"),
	]);
	add_node_with_timestamp(&mut tree, None, message, 1705340000);

	let parsed = from_markdown(&to_markdown(&tree).expect("a signed tree writes"))
		.expect("should parse");
	assert_eq!(
		parsed.nodes[0].message.content.as_deref(),
		Some("two things")
	);
	assert_eq!(parsed.nodes[0].message.attachments, vec![
		attached("odd ] name.txt", "hobab_dabab_kizuz_bogab"),
		attached("cat.png", "hobab_dabab_kizuz_bodab"),
	]);
}

#[test]
fn a_message_with_only_a_file_roundtrips() {
	let mut tree = ConversationTree::new("file_only".to_string(), make_metrics());
	let message = Message::user("")
		.with_attachments(vec![attached("cat.png", "hobab_dabab_kizuz_bogab")]);
	add_node_with_timestamp(&mut tree, None, message, 1705340000);

	let md = to_markdown(&tree).expect("a signed tree writes");
	let parsed = from_markdown(&md).expect("should parse");
	assert_eq!(parsed.nodes[0].message.content, None, "nothing was said");
	assert_eq!(parsed.nodes[0].message.attachments.len(), 1);
}

#[test]
fn text_that_merely_mentions_a_file_clause_is_still_text() {
	// Clauses are a suffix: a sentence that talks about one, or a name that
	// isn't a record we could hold, stays content.
	for line in [
		"user      [1705340000 babab a_door]: see [File: cat.png /kurji/hobab_dabab_kizuz_bogab] here",
		"user      [1705340000 babab a_door]: I typed [File: not a record]",
		"user      [1705340000 babab a_door]: weird [File: cat.png /kurji/babab]",
	] {
		let parsed = parse_message_line(line).expect("should parse");
		assert!(
			parsed.message.attachments.is_empty(),
			"{line:?} kept its words"
		);
		assert!(
			parsed.message.content.as_deref().unwrap().contains('['),
			"and kept them whole: {:?}",
			parsed.message.content
		);
	}
}

// ==========================================================================
// The reply clause
// ==========================================================================

/// **A reply leads the line** (`types::Message::reply_to`): the clause carries
/// the node key the message answers — a *reference*, so the file keeps the key
/// and never the answered words — ahead of the content and of any trailing
/// file clause.
#[test]
fn a_reply_leads_the_line_and_roundtrips() {
	let mut tree = ConversationTree::new("replies".to_string(), make_metrics());
	let u1 = add_node_with_timestamp(
		&mut tree,
		None,
		make_msg(Role::User, Some("which lake photo?")),
		1705340000,
	);
	let a1 = add_node_with_timestamp(
		&mut tree,
		Some(u1),
		make_msg(Role::Assistant, Some("the lake one is from 2019")),
		1705340005,
	);
	let answered = tree.nodes[a1].key.clone();
	let replied = Message {
		reply_to: Some(answered.clone()),
		..make_msg(Role::User, Some("yes, the boat one"))
	};
	add_node_with_timestamp(&mut tree, Some(a1), replied, 1705340010);

	let md = to_markdown(&tree).expect("a signed tree writes");
	assert!(
		md.contains(&format!(
			"[1705340010 {} a_door]: [Reply: {}] yes, the boat one",
			tree.nodes[2].key, answered
		)),
		"the reply leads the words, keyed and not quoted:\n{md}"
	);

	let parsed = from_markdown(&md).expect("should parse");
	assert_eq!(
		parsed.nodes[2].message.reply_to.as_deref(),
		Some(answered.as_str())
	);
	assert_eq!(
		parsed.nodes[2].message.content.as_deref(),
		Some("yes, the boat one")
	);
}

/// A reply with words *and* a file: the two clauses are one line's two ends —
/// the reply leads, the file trails — and both survive the round trip
/// unchanged.
#[test]
fn a_reply_with_words_and_a_file_keeps_both_clauses() {
	let mut tree = ConversationTree::new("reply_file".to_string(), make_metrics());
	let u1 = add_node_with_timestamp(
		&mut tree,
		None,
		make_msg(Role::User, Some("which lake photo?")),
		1705340000,
	);
	let answered = tree.nodes[u1].key.clone();
	let replied = Message {
		reply_to: Some(answered.clone()),
		..make_msg(Role::User, Some("this one"))
			.with_attachments(vec![attached("boat.png", "hobab_dabab_kizuz_bogab")])
	};
	add_node_with_timestamp(&mut tree, Some(u1), replied, 1705340010);

	let md = to_markdown(&tree).expect("a signed tree writes");
	assert!(
		md.contains(&format!(
			"[Reply: {}] this one [File: boat.png /kurji/hobab_dabab_kizuz_bogab]",
			answered
		)),
		"the reply leads, the file trails:\n{md}"
	);

	let parsed = from_markdown(&md).expect("should parse");
	assert_eq!(
		parsed.nodes[1].message.reply_to.as_deref(),
		Some(answered.as_str())
	);
	assert_eq!(parsed.nodes[1].message.content.as_deref(), Some("this one"));
	assert_eq!(parsed.nodes[1].message.attachments, vec![attached(
		"boat.png",
		"hobab_dabab_kizuz_bogab"
	)]);
}

/// **A reply clause stands on a person's line and nowhere else** — the writer
/// draws exactly what the reader takes (`parse_message_line` reads the clause
/// from a `user` line alone). A box line carrying a stray `reply_to` (nothing
/// the wire can send: `Message`'s deserializer keeps the field on a person's
/// message) must leave no clause behind, or the file would hold a fact this
/// build refuses to read back — a silent loss on the way out of the bytes.
#[test]
fn a_reply_clause_stands_on_a_person_s_line_only() {
	let mut tree = ConversationTree::new("reply_role".to_string(), make_metrics());
	let u1 = add_node_with_timestamp(
		&mut tree,
		None,
		make_msg(Role::User, Some("which lake photo?")),
		1705340000,
	);
	let answered = tree.nodes[u1].key.clone();
	add_node_with_timestamp(
		&mut tree,
		Some(u1),
		Message {
			reply_to: Some(answered),
			..make_msg(Role::Assistant, Some("the lake one is from 2019"))
		},
		1705340005,
	);

	let md = to_markdown(&tree).expect("a signed tree writes");
	assert!(
		!md.contains("[Reply:"),
		"the box's own line carries no reply clause:\n{md}"
	);
	let parsed = from_markdown(&md).expect("should parse");
	assert_eq!(parsed.nodes[1].message.reply_to, None);
}

/// A line with no clause is what it was: words that merely mention a
/// `[Reply: …]` in the middle, or open one that names nothing, are content
/// taken as written, and read back with no reply at all.
#[test]
fn a_line_with_no_reply_clause_is_read_as_it_was_written() {
	let parsed = parse_message_line(
		"user      [1705340000 babab a_door]: I typed [Reply: babad] here",
	)
	.expect("should parse");
	assert_eq!(parsed.message.reply_to, None);
	assert_eq!(
		parsed.message.content.as_deref(),
		Some("I typed [Reply: babad] here")
	);

	for line in [
		"user      [1705340000 babab a_door]: [Reply: ] hi",
		"user      [1705340000 babab a_door]: [Reply: babad hi",
	] {
		let parsed = parse_message_line(line).expect("should parse");
		assert_eq!(parsed.message.reply_to, None, "no key, no clause: {line:?}");
		assert!(
			parsed
				.message
				.content
				.as_deref()
				.unwrap()
				.contains("[Reply:"),
			"and the words are kept whole: {:?}",
			parsed.message.content
		);
	}

	// A plain line round-trips with no reply, the way it always did.
	let mut tree = ConversationTree::new("no_reply".to_string(), make_metrics());
	add_node_with_timestamp(
		&mut tree,
		None,
		make_msg(Role::User, Some("hello")),
		1705340000,
	);
	let parsed = from_markdown(&to_markdown(&tree).expect("a signed tree writes"))
		.expect("should parse");
	assert_eq!(parsed.nodes[0].message.reply_to, None);
	assert_eq!(parsed.nodes[0].message.content.as_deref(), Some("hello"));
}

/// **A reply clause names a node key, nothing else** (`is_node_key`): a
/// person's line that opens with `[Reply: hello]` is words taken as written —
/// the reader will not eat a sentence because it starts with the clause's
/// spelling — while a key this crate mints still leads a real clause.
#[test]
fn a_reply_clause_needs_a_node_key() {
	let line = "user      [1705340000 babab a_door]: [Reply: hello] yes";
	let parsed = parse_message_line(line).expect("should parse");
	assert_eq!(parsed.message.reply_to, None, "no node key, no clause");
	assert_eq!(
		parsed.message.content.as_deref(),
		Some("[Reply: hello] yes"),
		"the words are the person's, whole"
	);

	// A key this crate mints still reads, in both its spellings — the existing
	// reply cells pin the clause itself.
	let minted = ConversationTree::new("keys".to_string(), make_metrics()).mint_key();
	assert_eq!(
		split_reply_clause(&format!("[Reply: {minted}] yes")),
		(Some(minted.clone()), "yes")
	);
	let derived =
		crate::conversation::spine::node_key(None, "anna", 1, &Message::user("hi"));
	assert_eq!(
		split_reply_clause(&format!("[Reply: {derived}] yes")),
		(Some(derived.clone()), "yes")
	);
}

/// **Every key the crate mints is a node key** (`is_node_key`): the predicate
/// is not a guess about keys in the abstract — it is the two spellings this box
/// itself writes, checked against the crate that spells them
/// (`ConversationTree::mint_key`, `spine::node_key`), so a key that reaches a
/// file always passes and the reader always takes the clause it leads.
#[test]
fn every_key_the_crate_mints_is_a_node_key() {
	let mut tree = ConversationTree::new("keys".to_string(), make_metrics());
	let u = add_node_with_timestamp(&mut tree, None, make_msg(Role::User, Some("one")), 1);
	let a = add_node_with_timestamp(
		&mut tree,
		Some(u),
		make_msg(Role::Assistant, Some("two")),
		2,
	);
	for i in [u, a] {
		let key = &tree.nodes[i].key;
		assert!(is_node_key(key), "minted key {key:?} is a node key");
	}
	// The short fallback `add_keyed_node` mints when a file's key is absent or
	// already taken is the same call.
	assert!(is_node_key(&tree.mint_key()));

	// The content-derived spelling a save writes.
	let derived =
		crate::conversation::spine::node_key(None, "anna", 1, &Message::user("hi"));
	assert_eq!(derived.len(), 23, "four groups: {derived}");
	assert!(is_node_key(&derived));

	// And what is not: a word, a spelling the proquint crate would take but
	// `u16_to_proquint` never writes, the empty string, a `-`-spelled id (one
	// spelling is written, `_` between the groups), a lone pair of groups, and
	// the placeholder a pending answer carries (`proxy::pending_node`).
	assert!(!is_node_key("hello"));
	assert!(!is_node_key("bbbaa"));
	assert!(!is_node_key(""));
	assert!(!is_node_key("babab-babab-babab-babab"));
	assert!(!is_node_key("babab_babab"));
	assert!(!is_node_key("pending_babab"));
}

/// **A tool call is the box's own step** (`format_message` writes one on an
/// assistant line alone): the reader takes the shape from an assistant line, so
/// a person's line that begins `[Tool Call: …]` is their words — kept whole,
/// and no call at all.
#[test]
fn a_person_s_line_that_begins_with_a_tool_call_is_words() {
	let words = "[Tool Call: gen_image (id:bafoj) params:{}]";
	let line = format!("user      [1705340000 babab a_door]: {words}");
	let parsed = parse_message_line(&line).expect("should parse");
	assert_eq!(parsed.message.role, Role::User);
	assert!(
		parsed.message.tool_calls.is_none(),
		"a person does not call tools"
	);
	assert_eq!(parsed.message.content.as_deref(), Some(words));

	// And the pair agrees: the words a person said go out and come back.
	let node = test_node("nisiz_garaf_subat_mitug", parsed.message, "a_door");
	let written = format_message(&node, None).expect("a person's words write");
	let read = parse_message_line(written.trim_end()).expect("and read back");
	assert!(
		read.message.tool_calls.is_none(),
		"still words: {written:?}"
	);
	assert_eq!(read.message.content.as_deref(), Some(words));
}

/// One node, for the writer/reader cells below.
fn test_node(key: &str, message: Message, author: &str) -> ConversationNode {
	ConversationNode {
		id: 0,
		key: key.to_string(),
		parent_id: None,
		children: Vec::new(),
		author: author.to_string(),
		message,
		timestamp: 1705340000,
	}
}

/// **Every line the writer emits, the reader reads back** — the pair's own
/// round trip (`format_message` → `parse_message_line`), and the shapes it
/// refuses rather than write: a person's line nobody signed, a tool call on a
/// line that is not the box's, and a reply clause whose key is not a node key.
/// A shape the writer took as writable and the reader refused would be a
/// conversation the box can neither show nor write over.
#[test]
fn every_line_the_writer_emits_the_reader_reads_back() {
	let key = "nisiz_garaf_subat_mitug";
	let answered = "nisiz_garaf_subat_mitug";
	let shapes: Vec<(&str, Message, &str)> = vec![
		("plain", Message::user("hello"), "anna"),
		(
			"reply",
			Message {
				reply_to: Some(answered.to_string()),
				..Message::user("yes")
			},
			"anna",
		),
		(
			"thinking",
			Message::assistant(Some("sure".into())).with_reasoning(Some("hmm".into())),
			"",
		),
		(
			"call",
			Message::assistant_tool_calls(None, vec![make_tool_call(
				"bafoj",
				"gen_image",
				r#"{"prompt":"cat"}"#,
			)]),
			"",
		),
		(
			"result",
			Message::tool("bafoj", "cat.png".to_string()),
			"lyra",
		),
		// The body is empty: the line is the header and the separator's own
		// space, and the reader reads that emptiness back as no body.
		("empty_step", Message::assistant(None), ""),
	];
	for (name, message, author) in shapes {
		let node = test_node(key, message.clone(), author);
		let line = format_message(&node, None)
			.unwrap_or_else(|why| panic!("{name}: the writer emits a line: {why}"));
		let read = parse_message_line(line.trim_end())
			.unwrap_or_else(|| panic!("{name}: the reader reads it back: {line:?}"));
		assert_eq!(
			serde_json::to_value(&read.message).unwrap(),
			serde_json::to_value(&message).unwrap(),
			"{name}: writer ⊆ reader"
		);
	}

	for (name, message, author) in [
		("unsigned", Message::user("hello"), ""),
		(
			"call_on_a_person",
			Message {
				tool_calls: Some(vec![make_tool_call("bafoj", "x", "{}")]),
				..Message::user("hello")
			},
			"anna",
		),
		(
			"junk_reply",
			Message {
				reply_to: Some("hello".to_string()),
				..Message::user("yes")
			},
			"anna",
		),
	] {
		let node = test_node(key, message, author);
		assert!(
			format_message(&node, None).is_err(),
			"{name}: no line this build reads back, so no line is written"
		);
	}
}

/// The field's shape, small enough to read: line 34 of the audit's
/// `dilap_dokin` is a tool result whose call answered with nothing — the
/// writer wrote the header, `]: `, and no body, so the single space at the end
/// of that line *is* the body. Three cells below read this same text: the
/// reader takes it, writer and reader round-trip it, and [`unreadable_reason`]
/// — which asks the same [`parse_message_line`] — names no line in it.
const EMPTY_RESULT_TRANSCRIPT: &str = concat!(
	"# Conversation dilap_dokin\n",
	"\n",
	"created: 1791610000\n",
	"updated: 1791610090\n",
	"turns: 1\n",
	"branches: 1\n",
	"seq: 1\n",
	"\n",
	"## Main\n",
	"tool      [1791610086 tarad_takom_rabaj_narun rokol sagog]: \n",
);

/// **A line whose body is empty is a line the writer wrote.** `format_message`
/// spells a tool result `<header]: <result>`, so a call that answered with
/// nothing leaves the separator's own space as the line's last byte — and the
/// reader trimmed that space away before [`parse_message_line`] looked for the
/// `]: ` boundary, found none, and refused the whole conversation (the field's
/// `dilap_dokin`, line 34). The empty body reads as *no* body: `None`, the way
/// the writer holds a result that answered with nothing — not `Some("")`,
/// which leaves the file as the same bytes.
#[test]
fn a_tool_result_that_answered_with_nothing_reads_as_no_body() {
	let tree = from_markdown(EMPTY_RESULT_TRANSCRIPT)
		.expect("the reader takes the line the writer writes");
	assert_eq!(tree.nodes.len(), 1);
	let node = &tree.nodes[0];
	assert_eq!(node.message.role, Role::Tool);
	assert_eq!(node.message.tool_call_id.as_deref(), Some("sagog"));
	assert_eq!(node.key, "tarad_takom_rabaj_narun");
	assert_eq!(node.author, "rokol");
	assert_eq!(node.timestamp, 1791610086);
	assert_eq!(
		node.message.content, None,
		"an empty body is no body, not `Some(\"\")`"
	);
}

/// **The bytes the writer wrote survive the round trip.** The pair is one
/// shape seen twice: parse the field's file and write it back, and every byte
/// of the empty result's line — the separator's space included — is the byte
/// it was read from.
#[test]
fn an_empty_body_round_trips_byte_for_byte() {
	let tree =
		from_markdown(EMPTY_RESULT_TRANSCRIPT).expect("the reader takes the writer's line");
	assert_eq!(
		to_markdown(&tree).expect("the writer writes it back"),
		EMPTY_RESULT_TRANSCRIPT
	);
}

/// **The same text names no line as unreadable.** [`unreadable_reason`] walks
/// the body with the reader's own [`parse_message_line`], so the sentence and
/// the refusal cannot disagree: a file the reader now takes is a file the
/// operator's door has no line to name.
#[test]
fn an_empty_body_is_not_what_names_a_file_unreadable() {
	let why = unreadable_reason(EMPTY_RESULT_TRANSCRIPT);
	assert!(
		!why.contains("is not a line this build reads"),
		"no line refuses this file: {why}"
	);
}

/// **The empty body is the line's shape, not the role.** The writer spells
/// every role's line `role      [header]: <body>` alike, so an empty body is
/// that one shape on all of them — a tool's answer that said nothing, a step
/// the box took without words, a person's ask with nothing in it. Reading it
/// by role would be a rule per role for bytes the writer emits once.
#[test]
fn an_empty_body_reads_on_any_role_s_line() {
	for (role, line) in [
		(
			Role::Tool,
			"tool      [1 tarad_takom_rabaj_narun rokol sagog]:",
		),
		(Role::Assistant, "assistant [2 babac]:"),
		(Role::User, "user      [3 babab anna]:"),
		(Role::System, "system    [4 babad]:"),
	] {
		let parsed = parse_message_line(line)
			.unwrap_or_else(|| panic!("{role}: an empty body is the writer's line"));
		assert_eq!(parsed.message.role, role);
		assert_eq!(parsed.message.content, None, "{role}: no body, no content");
	}
}

#[test]
fn test_thinking_clause_roundtrip() {
	let mut tree = ConversationTree::new("thinking".to_string(), make_metrics());
	add_node_with_timestamp(
		&mut tree,
		None,
		make_msg(Role::User, Some("how tall is it?")),
		1705340000,
	);
	// Brackets, backslashes and newlines in the thinking: the clause ends at
	// its own bracket, so everything inside has to survive the escaping.
	add_node_with_timestamp(
		&mut tree,
		Some(0),
		make_msg(Role::Assistant, Some("About 3 m."))
			.with_reasoning(Some("hmm [sic] — path\\to\\it\nsecond line".to_string())),
		1705340005,
	);

	let md = to_markdown(&tree).expect("a signed tree writes");
	let expected = format!(
		"assistant [1705340005 {}]: [Thinking: hmm \\[sic\\] — path\\\\to\\\\it\\nsecond line] About 3 m.",
		tree.nodes[1].key
	);
	assert!(
		md.contains(&expected),
		"one clause, escaped, ahead of the content:\n{md}"
	);
	assert_eq!(md.lines().filter(|l| l.contains("[Thinking:")).count(), 1);

	let parsed = from_markdown(&md).expect("should parse");
	assert_eq!(
		parsed.nodes[1].message.reasoning_content.as_deref(),
		Some("hmm [sic] — path\\to\\it\nsecond line")
	);
	assert_eq!(
		parsed.nodes[1].message.content.as_deref(),
		Some("About 3 m.")
	);
}

#[test]
fn test_thinking_clause_with_tool_calls_roundtrips() {
	let mut tree = ConversationTree::new("thinking_tools".to_string(), make_metrics());
	add_node_with_timestamp(
		&mut tree,
		None,
		make_msg(Role::User, Some("draw a cat")),
		1705340000,
	);
	let call = Message::assistant_tool_calls(None, vec![make_tool_call(
		"bafoj",
		"gen_image",
		r#"{"prompt":"a [cat]"}"#,
	)])
	.with_reasoning(Some("a cat, then another".to_string()));
	add_node_with_timestamp(&mut tree, Some(0), call, 1705340005);

	let md = to_markdown(&tree).expect("a signed tree writes");
	assert!(
		md.contains("[Thinking: a cat, then another] [Tool Call: gen_image (id:bafoj)"),
		"thinking leads, the call follows:\n{md}"
	);

	let parsed = from_markdown(&md).expect("should parse");
	let msg = &parsed.nodes[1].message;
	assert_eq!(
		msg.reasoning_content.as_deref(),
		Some("a cat, then another")
	);
	assert_eq!(msg.content, None, "thinking is not content");
	let calls = msg
		.tool_calls
		.as_ref()
		.expect("the call survives the clause");
	assert_eq!(calls[0].id, "bafoj");
	assert_eq!(calls[0].function.arguments, r#"{"prompt":"a [cat]"}"#);
}

#[test]
fn test_a_step_that_only_thought_roundtrips() {
	let mut tree = ConversationTree::new("thinking_only".to_string(), make_metrics());
	add_node_with_timestamp(
		&mut tree,
		None,
		make_msg(Role::User, Some("well?")),
		1705340000,
	);
	add_node_with_timestamp(
		&mut tree,
		Some(0),
		Message::assistant(None).with_reasoning(Some("hmm".to_string())),
		1705340005,
	);

	let parsed = from_markdown(&to_markdown(&tree).expect("a signed tree writes"))
		.expect("a thought with nothing said still parses");
	assert_eq!(
		parsed.nodes[1].message.reasoning_content.as_deref(),
		Some("hmm")
	);
	assert_eq!(parsed.nodes[1].message.content, None);
}

#[test]
fn test_files_from_before_the_clause_still_load() {
	// No clause anywhere: content is content, and nothing reads as thinking.
	let line = "assistant [1705340005 babad]: I [wonder] what that was";
	let parsed = parse_message_line(line).expect("should parse");
	assert!(parsed.message.reasoning_content.is_none());
	assert_eq!(
		parsed.message.content.as_deref(),
		Some("I [wonder] what that was")
	);

	// An opening with no closing bracket is content as written, not a clause:
	// a hand-edited file loses nothing.
	let line = "assistant [1705340005 babad]: [Thinking: no closing bracket";
	let parsed = parse_message_line(line).expect("should parse");
	assert!(parsed.message.reasoning_content.is_none());
	assert_eq!(
		parsed.message.content.as_deref(),
		Some("[Thinking: no closing bracket")
	);

	// And a user who types one is simply a user who typed it.
	let line = "user      [1705340005 babad a_door]: [Thinking: out loud] what?";
	let parsed = parse_message_line(line).expect("should parse");
	assert!(parsed.message.reasoning_content.is_none());
	assert_eq!(
		parsed.message.content.as_deref(),
		Some("[Thinking: out loud] what?")
	);
}

// ==========================================================================
// The room's lines (docs/tavla.md §1)
// ==========================================================================

#[test]
fn the_rooms_lines_round_trip_and_absence_reads_as_the_special_case() {
	// The room is written in the canonical order whatever order it was set
	// in, so two replicas render the same bytes.
	let metrics = ClientMetrics {
		members: Some(vec!["bob".to_string(), "anna".to_string()]),
		assistant: Some(false),
		..make_metrics()
	};
	let mut tree = ConversationTree::new("room".to_string(), metrics);
	add_node_with_timestamp(
		&mut tree,
		None,
		make_msg(Role::User, Some("hi all")),
		1705340000,
	);

	let md = to_markdown(&tree).expect("a signed tree writes");
	assert!(md.contains("members: anna, bob\n"), "{md}");
	assert!(md.contains("assistant: no\n"), "{md}");

	let parsed = from_markdown(&md).expect("should parse");
	assert_eq!(
		parsed.metrics.members,
		Some(vec!["anna".to_string(), "bob".to_string()])
	);
	assert_eq!(parsed.metrics.assistant, Some(false));
	let room = parsed.metrics.room("carol");
	assert!(!room.assistant);
	assert_eq!(
		room.members.iter().map(String::as_str).collect::<Vec<_>>(),
		["anna", "bob"],
		"the file's room is exactly who it names"
	);

	// A file that says nothing about a room — a one-to-one, and every tree
	// nobody has set — reads as §1's special case: the owner alone, box in.
	// Additive, no compat reader.
	let mut solo = ConversationTree::new("solo".to_string(), make_metrics());
	add_node_with_timestamp(
		&mut solo,
		None,
		make_msg(Role::User, Some("hello")),
		1705340000,
	);
	let md = to_markdown(&solo).expect("a signed tree writes");
	assert!(!md.contains("members:"), "{md}");
	assert!(!md.contains("assistant:"), "{md}");
	let parsed = from_markdown(&md).expect("should parse");
	assert_eq!(parsed.metrics.members, None);
	assert_eq!(parsed.metrics.assistant, None);
	let room = parsed.metrics.room("anna");
	assert_eq!(
		room.members.iter().map(String::as_str).collect::<Vec<_>>(),
		["anna"]
	);
	assert!(room.assistant);
}

// ==========================================================================
// The speaker on the line (docs/tavla.md §0)
// ==========================================================================

/// **A line says who said it** — the token after the node key, before a tool
/// result's call id — so a room's file reads who spoke without the log. A
/// line a box with no log writes carries no speaker, and still parses: the
/// key is what makes it a line.
#[test]
fn a_line_carries_the_speaker() {
	let mut tree = ConversationTree::new("said".to_string(), make_metrics());
	let u = add_node_with_timestamp(
		&mut tree,
		None,
		make_msg(Role::User, Some("who is there?")),
		1705340000,
	);
	let call =
		Message::assistant_tool_calls(None, vec![make_tool_call("bafoj", "search", "{}")]);
	let a = add_node_with_timestamp(&mut tree, Some(u), call, 1705340005);
	let t = add_node_with_timestamp(
		&mut tree,
		Some(a),
		Message::tool("bafoj", "nothing".to_string()),
		1705340010,
	);
	tree.nodes[u].author = "anna".to_string();
	tree.nodes[a].author = "lyra".to_string();
	tree.nodes[t].author = "lyra".to_string();

	let md = to_markdown(&tree).expect("a signed tree writes");
	let key = |i: usize| tree.nodes[i].key.as_str();
	assert!(
		md.contains(&format!("[1705340000 {} anna]: who is there?", key(u))),
		"{md}"
	);
	assert!(
		md.contains(&format!("[1705340005 {} lyra]: [Tool Call:", key(a))),
		"{md}"
	);
	assert!(
		md.contains(&format!("[1705340010 {} lyra bafoj]: nothing", key(t))),
		"a tool result keeps its call id, after the speaker: {md}"
	);

	// And back: the speakers are the file's, the call id is still the call's.
	let parsed = from_markdown(&md).expect("should parse");
	assert_eq!(parsed.nodes[0].author, "anna");
	assert_eq!(parsed.nodes[1].author, "lyra");
	assert_eq!(parsed.nodes[2].author, "lyra");
	assert_eq!(
		parsed.nodes[2].message.tool_call_id.as_deref(),
		Some("bafoj")
	);

	// A person's signed line and the box's unsigned one are the two halves of
	// the shape; a tool result keeps its call id after the key it carries.
	let mut solo = ConversationTree::new("unsaid".to_string(), make_metrics());
	let u = add_node_with_timestamp(
		&mut solo,
		None,
		make_msg(Role::User, Some("hello")),
		1705340000,
	);
	let call =
		Message::assistant_tool_calls(None, vec![make_tool_call("bafoj", "search", "{}")]);
	let a = add_node_with_timestamp(&mut solo, Some(u), call, 1705340005);
	let t = add_node_with_timestamp(
		&mut solo,
		Some(a),
		Message::tool("bafoj", "nothing".to_string()),
		1705340010,
	);
	let md = to_markdown(&solo).expect("a signed tree writes");
	let key = |i: usize| solo.nodes[i].key.as_str();
	assert!(
		md.contains(&format!("[1705340000 {} a_door]: hello", key(u))),
		"a person's line carries its speaker: {md}"
	);
	assert!(
		md.contains(&format!("[1705340010 {} bafoj]: nothing", key(t))),
		"a tool result keeps its key *and* its call id: {md}"
	);
	let parsed = from_markdown(&md).expect("should parse");
	assert_eq!(parsed.nodes[0].author, "a_door");
	assert_eq!(
		parsed.nodes[1].author, "",
		"the box's own words need no name"
	);
	assert_eq!(
		parsed.nodes[2].message.tool_call_id.as_deref(),
		Some("bafoj")
	);

	// A line with no key at all is not this shape, tool or not.
	let parsed = parse_message_line("user      [1705340000]: hi");
	assert!(parsed.is_none(), "no key, no line");
	let parsed = parse_message_line("tool      [1705340000 bafoj]: [1]");
	assert!(parsed.is_none(), "a call id is not a node key");
}

/// **The reason a file refuses to read, in one sentence** — the witness an
/// operator gets when the file is one the drawer skips
/// ([`unreadable_reason`], `talebox spine tavla ls`). The reader's own line
/// parser names the line, so the sentence and the refusal cannot disagree
/// about what a message line is.
#[test]
fn a_refusal_names_the_line_that_refuses_it() {
	// The shape an audit found in the field: a person's line with a key and no
	// speaker — refused whole, and the sentence says which line and what it
	// holds.
	let file = "# Conversation ginad_mijij\n\ncreated: 1\nupdated: 2\nturns: 1\nbranches: 1\n\
	            seq: 2\n\n## Main\nuser      [1788876787 babab]: Hi\n\
	            assistant [1788876788 babac]: Hello.\n";
	assert!(from_markdown(file).is_none(), "the reader refuses it");
	let why = unreadable_reason(file);
	assert!(why.contains("line 10"), "{why}");
	assert!(
		why.contains("babab"),
		"and quotes the line's own text: {why}"
	);
	assert!(why.contains("is not a line this build reads"), "{why}");

	// A first line that is not the header is named as the shape, not as a line.
	let why = unreadable_reason("not a conversation at all\n");
	assert!(why.contains("# Conversation"), "{why}");

	// A branch whose header names no node to fork from (a truncated file) is
	// named by its header.
	let file = "# Conversation x\n\ncreated: 1\nupdated: 1\nturns: 1\nbranches: 1\nseq: 1\n\n\
	            ## Main\nuser      [1 babab anna]: hi\n\n## Branch 1 (after )\n\
	            assistant [2 babac]: hi\n";
	assert!(from_markdown(file).is_none(), "the reader refuses it");
	let why = unreadable_reason(file);
	assert!(
		why.contains("Branch 1") && why.contains("no node to fork from"),
		"{why}"
	);
}
