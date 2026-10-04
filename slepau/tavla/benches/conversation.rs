use std::hint::black_box;

use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use tavla::{
	conversation::{
		ClientMetrics, ConversationTree,
		markdown::{from_markdown, to_markdown},
	},
	types::{FunctionCall, Message, Role, ToolCall},
};

fn make_metrics() -> ClientMetrics {
	ClientMetrics {
		from: Some("127.0.0.1".to_string()),
		to: Some("localhost".to_string()),
		first_seen: 1705340000,
		last_seen: 1705349999,
		turn_count: 0,
		branch_count: 0,
		last_context: None,
		..Default::default()
	}
}

fn make_user_msg(content: &str) -> Message { Message::user(content) }

fn make_assistant_msg(content: &str) -> Message {
	Message::assistant(Some(content.to_string()))
}

fn make_tool_call_msg(name: &str, id: &str, args: &str) -> Message {
	Message::assistant_tool_calls(None, vec![ToolCall {
		id: id.to_string(),
		tool_type: "function".to_string(),
		function: FunctionCall {
			name: name.to_string(),
			arguments: args.to_string(),
		},
	}])
}

fn make_tool_response(id: &str, content: &str) -> Message {
	Message {
		tool_call_id: Some(id.to_string()),
		..Message::new(Role::Tool, Some(content.to_string()))
	}
}

/// Build a tree with N linear messages (no branches)
fn build_linear_tree(n: usize) -> ConversationTree {
	let mut tree = ConversationTree::new("test-linear".to_string(), make_metrics());
	let mut parent_id = None;

	for i in 0..n {
		if i % 2 == 0 {
			let id = tree.add_node(parent_id, make_user_msg(&format!("User message {}", i)));
			parent_id = Some(id);
		} else {
			let id = tree.add_node(
				parent_id,
				make_assistant_msg(&format!("Assistant response {}", i)),
			);
			parent_id = Some(id);
		}
	}

	tree
}

/// Build a tree with tool calls interleaved
fn build_tool_tree(turns: usize) -> ConversationTree {
	let mut tree = ConversationTree::new("test-tools".to_string(), make_metrics());
	let mut parent_id = None;

	for i in 0..turns {
		// User message
		let id = tree.add_node(parent_id, make_user_msg(&format!("Generate image {}", i)));
		parent_id = Some(id);

		// Tool call
		let tool_id = format!("call_{}", i);
		let id = tree.add_node(
			parent_id,
			make_tool_call_msg(
				"gen_image",
				&tool_id,
				&format!("{{\"prompt\":\"cat {}\"}}", i),
			),
		);
		parent_id = Some(id);

		// Tool response
		let id = tree.add_node(
			parent_id,
			make_tool_response(&tool_id, &format!("image_{}.png", i)),
		);
		parent_id = Some(id);

		// Assistant final response
		let id = tree.add_node(
			parent_id,
			make_assistant_msg(&format!("Here is your image {}", i)),
		);
		parent_id = Some(id);
	}

	tree
}

/// Build a tree with branches (N messages on main, M branches of K messages each)
fn build_branching_tree(
	main_len: usize,
	branch_count: usize,
	branch_len: usize,
) -> ConversationTree {
	let mut tree = ConversationTree::new("test-branching".to_string(), make_metrics());

	// Build main branch
	let mut main_ids = Vec::new();
	let mut parent_id = None;
	for i in 0..main_len {
		let msg = if i % 2 == 0 {
			make_user_msg(&format!("Main user {}", i))
		} else {
			make_assistant_msg(&format!("Main assistant {}", i))
		};
		let id = tree.add_node(parent_id, msg);
		main_ids.push(id);
		parent_id = Some(id);
	}

	// Create branches from different points on main
	let branch_points: Vec<usize> = (0..branch_count)
		.map(|i| main_ids[i % main_ids.len()])
		.collect();

	for (b, &branch_point) in branch_points.iter().enumerate() {
		let mut parent = Some(branch_point);
		for j in 0..branch_len {
			let msg = if j % 2 == 0 {
				make_user_msg(&format!("Branch {} msg {}", b, j))
			} else {
				make_assistant_msg(&format!("Branch {} resp {}", b, j))
			};
			let id = tree.add_node(parent, msg);
			parent = Some(id);
		}
	}

	tree
}

// =============================================================================
// Tree Modification Benchmarks
// =============================================================================

fn bench_tree_add_node(c: &mut Criterion) {
	let mut group = c.benchmark_group("tree_add_node");

	for size in [10, 50, 100, 500].iter() {
		group.bench_with_input(BenchmarkId::new("linear", size), size, |b, &size| {
			b.iter(|| {
				let tree = build_linear_tree(size);
				black_box(tree)
			});
		});
	}

	group.finish();
}

fn bench_tree_find_leaf(c: &mut Criterion) {
	let mut group = c.benchmark_group("tree_find_leaf");

	for size in [10, 50, 100, 500].iter() {
		let tree = build_linear_tree(*size);
		let history: Vec<Message> = tree.get_history(tree.nodes.len() - 1);

		group.bench_with_input(BenchmarkId::new("full_match", size), size, |b, _| {
			b.iter(|| {
				let result = tree.find_leaf_for_history(black_box(&history));
				black_box(result)
			});
		});

		// Partial match (first half of messages)
		let partial_history = history[..history.len() / 2].to_vec();
		group.bench_with_input(BenchmarkId::new("partial_match", size), size, |b, _| {
			b.iter(|| {
				let result = tree.find_leaf_for_history(black_box(&partial_history));
				black_box(result)
			});
		});
	}

	group.finish();
}

fn bench_tree_get_history(c: &mut Criterion) {
	let mut group = c.benchmark_group("tree_get_history");

	for size in [10, 50, 100, 500].iter() {
		let tree = build_linear_tree(*size);
		let leaf_idx = tree.nodes.len() - 1;

		group.bench_with_input(BenchmarkId::new("linear", size), size, |b, _| {
			b.iter(|| {
				let result = tree.get_history(black_box(leaf_idx));
				black_box(result)
			});
		});
	}

	// Branching tree
	let tree = build_branching_tree(20, 5, 10);
	let leaf_idx = tree.nodes.len() - 1;
	group.bench_function("branching_20_5_10", |b| {
		b.iter(|| {
			let result = tree.get_history(black_box(leaf_idx));
			black_box(result)
		});
	});

	group.finish();
}

// =============================================================================
// Markdown Conversion Benchmarks
// =============================================================================

fn bench_to_markdown(c: &mut Criterion) {
	let mut group = c.benchmark_group("to_markdown");

	// Linear trees of various sizes
	for size in [10, 50, 100, 500].iter() {
		let tree = build_linear_tree(*size);
		group.bench_with_input(BenchmarkId::new("linear", size), size, |b, _| {
			b.iter(|| {
				let result = to_markdown(black_box(&tree)).expect("a tree writes");
				black_box(result)
			});
		});
	}

	// Tool call trees
	for turns in [5, 20, 50].iter() {
		let tree = build_tool_tree(*turns);
		group.bench_with_input(BenchmarkId::new("with_tools", turns), turns, |b, _| {
			b.iter(|| {
				let result = to_markdown(black_box(&tree)).expect("a tree writes");
				black_box(result)
			});
		});
	}

	// Branching tree
	let tree = build_branching_tree(20, 5, 10);
	group.bench_function("branching_20_5_10", |b| {
		b.iter(|| {
			let result = to_markdown(black_box(&tree));
			black_box(result)
		});
	});

	group.finish();
}

fn bench_from_markdown(c: &mut Criterion) {
	let mut group = c.benchmark_group("from_markdown");

	// Linear trees
	for size in [10, 50, 100, 500].iter() {
		let tree = build_linear_tree(*size);
		let md = to_markdown(&tree).expect("a tree writes");
		group.bench_with_input(BenchmarkId::new("linear", size), size, |b, _| {
			b.iter(|| {
				let result = from_markdown(black_box(&md));
				black_box(result)
			});
		});
	}

	// Tool call trees
	for turns in [5, 20, 50].iter() {
		let tree = build_tool_tree(*turns);
		let md = to_markdown(&tree).expect("a tree writes");
		group.bench_with_input(BenchmarkId::new("with_tools", turns), turns, |b, _| {
			b.iter(|| {
				let result = from_markdown(black_box(&md));
				black_box(result)
			});
		});
	}

	// Branching tree
	let tree = build_branching_tree(20, 5, 10);
	let md = to_markdown(&tree).expect("a tree writes");
	group.bench_function("branching_20_5_10", |b| {
		b.iter(|| {
			let result = from_markdown(black_box(&md));
			black_box(result)
		});
	});

	group.finish();
}

fn bench_roundtrip(c: &mut Criterion) {
	let mut group = c.benchmark_group("roundtrip");

	for size in [10, 50, 100].iter() {
		let tree = build_linear_tree(*size);
		group.bench_with_input(BenchmarkId::new("linear", size), size, |b, _| {
			b.iter(|| {
				let md = to_markdown(black_box(&tree)).expect("a tree writes");
				let result = from_markdown(&md);
				black_box(result)
			});
		});
	}

	let tree = build_branching_tree(20, 5, 10);
	group.bench_function("branching_20_5_10", |b| {
		b.iter(|| {
			let md = to_markdown(black_box(&tree)).expect("a tree writes");
			let result = from_markdown(&md);
			black_box(result)
		});
	});

	group.finish();
}

criterion_group!(
	tree_benches,
	bench_tree_add_node,
	bench_tree_find_leaf,
	bench_tree_get_history,
);

criterion_group!(
	markdown_benches,
	bench_to_markdown,
	bench_from_markdown,
	bench_roundtrip,
);

criterion_main!(tree_benches, markdown_benches);
