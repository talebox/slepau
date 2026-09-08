use std::{
	fs::{self, File},
	path::PathBuf,
	time::{SystemTime, UNIX_EPOCH},
};

use common::init::write_atomic;
use sha2::{Digest, Sha256};

use super::{
	markdown::{from_markdown, to_markdown},
	proquint::u32_to_proquint,
	tree::{ClientMetrics, ConversationTree},
};
use crate::config::data_dir;

/// Default "to" value for conversations (configurable in future)
const DEFAULT_TO: &str = "localhost";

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
	data_dir().join("conversations").join(user)
}

/// Write the tree to its file. Every save is a new version: `seq` is
/// bumped first, so the view a device fetches after the ping carries a
/// number it can compare with the one it holds.
///
/// Whole or not at all (`write_atomic`: tmp, fsync, rename), so a crash
/// mid-write can't leave a torn transcript. And never over one: a file
/// that is there but won't parse is refused, `InvalidData` — it is
/// somebody's conversation and the only copy, whatever this tree
/// believes it is.
pub fn save_conversation(user: &str, tree: &mut ConversationTree) -> std::io::Result<()> {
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

	tree.metrics.seq += 1;
	write_atomic(&md_path, to_markdown(tree).as_bytes())?;

	// The reference registry rides the save: kurji learns what this
	// conversation now points at (crate::claims).
	crate::claims::notify_saved();
	// And so do the user's other devices: the sidebar and this transcript
	// re-request themselves (crate::socket).
	crate::socket::ping(user, "conversations");
	crate::socket::ping(user, &format!("conversations/{}", tree.id));

	Ok(())
}

/// Every conversation `user` has, newest first. Small markdown files and
/// few of them (one person's chats), so reading the lot is the honest
/// index; a file that no longer parses is skipped, not fatal.
pub fn list_conversations(user: &str) -> Vec<ConversationTree> {
	let dir = user_dir(user);
	let Ok(entries) = fs::read_dir(&dir) else {
		return Vec::new();
	};
	let mut ids: Vec<String> = entries
		.flatten()
		.filter_map(|e| {
			let path = e.path();
			let ext = path.extension().and_then(|x| x.to_str())?;
			// Legacy JSON files count too: loading one migrates it.
			if ext != "md" && ext != "json" {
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
		.filter_map(|id| load_conversation(user, id).ok())
		.collect();
	trees.sort_by(|a, b| {
		b.metrics
			.last_seen
			.cmp(&a.metrics.last_seen)
			.then_with(|| a.id.cmp(&b.id))
	});
	trees
}

/// Remove a conversation for good. Its generated images are kurji's
/// records and follow kurji's own rules (the registry is restated, so
/// their claim lapses); the transcript itself is gone.
pub fn delete_conversation(user: &str, id: &str) -> std::io::Result<()> {
	if id.is_empty() || id.contains(['/', '\\', '.']) {
		return Err(std::io::Error::new(
			std::io::ErrorKind::InvalidInput,
			"That isn't a conversation id",
		));
	}
	let dir = user_dir(user);
	let md = dir.join(format!("{id}.md"));
	let json = dir.join(format!("{id}.json"));
	let mut found = false;
	for path in [md, json] {
		match fs::remove_file(&path) {
			Ok(()) => found = true,
			Err(e) if e.kind() == std::io::ErrorKind::NotFound => {},
			Err(e) => return Err(e),
		}
	}
	if !found {
		return Err(std::io::Error::new(
			std::io::ErrorKind::NotFound,
			"Conversation not found",
		));
	}
	crate::claims::notify_saved();
	crate::socket::ping(user, "conversations");
	Ok(())
}

/// `NotFound` means exactly that — no file under `id` — so a caller may
/// start a conversation there. A file that is there but won't parse is
/// `InvalidData`: never something to write over.
pub fn load_conversation(user: &str, id: &str) -> std::io::Result<ConversationTree> {
	let conv_dir = user_dir(user);
	let md_path = conv_dir.join(format!("{}.md", id));

	// The markdown file is the conversation. One that is there but won't
	// parse is `InvalidData` outright — a legacy JSON beside it must not
	// "migrate" over the bytes somebody may still recover.
	if let Ok(md_content) = fs::read_to_string(&md_path) {
		return from_markdown(&md_content).ok_or_else(|| {
			std::io::Error::new(
				std::io::ErrorKind::InvalidData,
				"Conversation file doesn't parse",
			)
		});
	}

	// Fallback to JSON (for migration)
	let json_path = conv_dir.join(format!("{}.json", id));
	if json_path.exists() {
		let f = File::open(json_path)?;
		let mut tree: ConversationTree = serde_json::from_reader(f)?;

		// Migrate: Save as Markdown
		let _ = save_conversation(user, &mut tree);

		return Ok(tree);
	}

	Err(std::io::Error::new(
		std::io::ErrorKind::NotFound,
		"Conversation not found",
	))
}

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
