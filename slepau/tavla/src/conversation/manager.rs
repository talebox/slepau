use std::{
	fs::{self, File},
	path::PathBuf,
	time::{SystemTime, UNIX_EPOCH},
};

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

pub fn save_conversation(user: &str, tree: &ConversationTree) -> std::io::Result<()> {
	let dir = user_dir(user);
	if !dir.exists() {
		fs::create_dir_all(&dir)?;
	}

	// Save as Markdown
	let md_content = to_markdown(tree);
	let md_path = dir.join(format!("{}.md", tree.id));
	fs::write(md_path, md_content)?;

	// The reference registry rides the save: media learns what this
	// conversation now points at (crate::claims).
	crate::claims::notify_saved();

	Ok(())
}

pub fn load_conversation(user: &str, id: &str) -> std::io::Result<ConversationTree> {
	let conv_dir = user_dir(user);
	let md_path = conv_dir.join(format!("{}.md", id));

	// Try to load from Markdown first
	if let Ok(md_content) = fs::read_to_string(&md_path)
		&& let Some(tree) = from_markdown(&md_content)
	{
		return Ok(tree);
	}

	// Fallback to JSON (for migration)
	let json_path = conv_dir.join(format!("{}.json", id));
	if json_path.exists() {
		let f = File::open(json_path)?;
		let tree: ConversationTree = serde_json::from_reader(f)?;

		// Migrate: Save as Markdown
		let _ = save_conversation(user, &tree);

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

		if let Ok(mut tree) = load_conversation(user, &id) {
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
			// New conversation
			let now = SystemTime::now()
				.duration_since(UNIX_EPOCH)
				.unwrap()
				.as_secs();

			let metrics = ClientMetrics {
				from: Some(from_str),
				to: Some(to_str),
				first_seen: now,
				last_seen: now,
				turn_count: 0,
				branch_count: 1,
				last_context: None,
			};
			return ConversationTree::new(id, metrics);
		}
	}
}
