//! **The name a chat gives itself** (`docs/tavla.md` §0/§3): a *direct chat
//! with the box* — one member, `Room.assistant` true, never a group and never
//! a person's channel — is asked **once**, right after her first reply, for
//! **one line**: `<emoji> <title>`.
//!
//! The answer is written into the conversation's own `title`
//! ([`ConversationTree::metrics.title`]) — the very string a person's rename
//! writes and the `Op::TitleSet` register already syncs
//! (`conversation::spine::commit`), so there is **no new field and no new op**.
//! The web splices it: the leading emoji is the chat's face, the rest is its
//! name (`web/apps/tavla/lib/face.js::split_face`).
//!
//! This module is the **rule**, and no I/O lives in it: what is asked
//! ([`ask`] — the first person line and her first reply, each one line and
//! each capped by [`QUOTE_CHARS`]) and what is accepted
//! ([`title_from_answer`] — one line, non-empty, no longer than a title may
//! be). The dial itself — the quick binding, `knobs::record`, and the save
//! that re-reads the conversation so a rename that landed meanwhile wins — is
//! the turn path's (`crate::proxy::spawn_naming`), after the turn's own save
//! and off it.
//!
//! **A name a person gave is never overwritten**: the picker's birth name
//! (`ends::born_title`) and a later rename (`ends::patch_conversation`) both
//! stand — [`first_exchange`] refuses an exchange for a chat that already
//! wears one, and the write re-reads the chat and drops the answer if a name
//! is there by the time it lands.
//!
//! **Once, and never nagged**: the question is gated on *her first reply*, not
//! on the title being empty — the answer being saved is the first assistant
//! message on the visible path, and this turn is the one that wrote it. A
//! refusal, an absent quick model, or an answer that does not parse leaves the
//! derived title ([`crate::conversation::view::title`]) and is recorded where
//! the dial happened (`knobs::record(models::QUICK, …)`, the way
//! `tools::gen_image::rewrite_prompt` records a rewrite); nothing asks twice,
//! because a second turn's answer is no longer the first.

use crate::{
	conversation::{ConversationTree, view},
	types::{Message, Role, truncate_preview},
};

/// How many characters the ask names for the title — the owner's *≲ 40*: a
/// name for a chat, not a sentence. The **parse** accepts up to
/// [`view::TITLE_MAX`], the ceiling every title obeys (`clean_title`), so a
/// model that overshoots a little has still named the chat.
pub const ASK_CHARS: usize = 40;

/// How much of each half of the first exchange the ask quotes. A first message
/// can be a pasted document and an answer can be an essay; the request is
/// bounded whatever they were — one line each, cut with `...`
/// (`types::truncate_preview`, the same one-line fit a drawer preview obeys).
pub const QUOTE_CHARS: usize = 240;

/// **The one line the box asks for**, carrying the exchange it names: the
/// first thing the person said and her first reply, each one line and each cut
/// to [`QUOTE_CHARS`] ([`quoted`]).
///
/// The instruction is English; the **title is asked in the language of the
/// exchange below it** — the model infers it from the transcript it is handed,
/// and nothing here hard-codes English, so a French chat is named in French.
pub fn ask(first: &str, reply: &str) -> String {
	format!(
		"Name the chat this exchange opens, in the language it is written in. \
		 Answer with one line and nothing else, exactly:\n\n\
		 <emoji> <title>\n\n\
		 one emoji that fits, a space, then a name of a few words — at most \
		 {ASK_CHARS} characters, no quotes, no full stop.\n\n\
		 They said: {first}\n\
		 You answered: {reply}",
		first = quoted(first),
		reply = quoted(reply),
	)
}

/// One half of the exchange as the ask carries it: **the first line only** — a
/// person's message can be a page, and what names a chat is how it opened —
/// trimmed and cut to [`QUOTE_CHARS`] characters.
fn quoted(said: &str) -> String {
	let line = said.lines().next().unwrap_or("").trim();
	truncate_preview(line, QUOTE_CHARS)
}

/// **The name an answer gives**, or `None` when what came back is not an
/// answer: nothing said, more than one line (one line was asked for), or
/// longer than a title can hold ([`view::TITLE_MAX`]) — a name that had to be
/// cut mid-sentence is worse than the derived title, which is what stands when
/// this answers `None`. What is left goes through the one fitter every name
/// obeys ([`view::clean_title`]), so a box-written title is spelled exactly
/// like a renamed one.
///
/// **The emoji is not checked here**: the web splices it off, and an answer
/// with no emoji is a title too — the drawer then draws the box's own mark and
/// the whole line as the name (`lib/face.js::split_face`).
pub fn title_from_answer(answer: &str) -> Option<String> {
	let said = answer.trim();
	if said.is_empty() {
		return None;
	}
	if said.lines().filter(|line| !line.trim().is_empty()).count() > 1 {
		return None;
	}
	if said.chars().count() > view::TITLE_MAX {
		return None;
	}
	view::clean_title(said)
}

/// **Does this turn's answer open the chat?** — the first person line and her
/// first reply, when *this* turn just wrote the first answer of a box 1:1 that
/// has no name yet. `None` in every other case, which is what keeps the ask to
/// one.
///
/// `spoke` is the turn's own word that its last save **added an answer**
/// (`proxy::TurnState::finish`): a turn that lost the pen wrote nothing, and
/// without the flag a tree still holding an earlier turn's answer would read
/// as a first reply all over again — the retry the owner ruled out. With it,
/// the answer is the head ([`ConversationTree::head_idx`], which the finishing
/// save moved) and the path to it holds **one** answer and no more, so a
/// second turn — and a second device's view of the same turn — can never ask
/// twice.
pub fn first_exchange(
	tree: &ConversationTree,
	owner: &str,
	spoke: bool,
) -> Option<(String, String)> {
	if !spoke {
		return None;
	}
	// **A name already stands**: the picker's at the birth, or a rename — never
	// overwritten, and never even asked about.
	if tree.metrics.title.as_deref().is_some_and(|t| !t.is_empty()) {
		return None;
	}
	// **A box 1:1 and nothing else** (`docs/tavla.md` §1): one member, the box
	// in it. A group is named by its people and a person's channel by the
	// person (`view::title`); neither names itself.
	let room = tree.metrics.room(owner);
	if !room.assistant || room.members.len() != 1 {
		return None;
	}
	let path = tree.path_to(tree.head_idx()?);
	let reply = answered(&tree.nodes[*path.last()?].message)?;
	if path
		.iter()
		.filter(|&&idx| answered(&tree.nodes[idx].message).is_some())
		.count()
		!= 1
	{
		return None;
	}
	let first = path
		.iter()
		.find_map(|&idx| asked(&tree.nodes[idx].message))?;
	Some((first.to_string(), reply.to_string()))
}

/// The words this node said as the box, when it said any. What names a chat is
/// what was **said**: a node with no words (a tool call, a step that only
/// thought) is not an answer, and a note the box wrote itself
/// (`proxy::NO_MODEL`) is one — it is the first thing the transcript shows.
fn answered(message: &Message) -> Option<&str> {
	if message.role != Role::Assistant {
		return None;
	}
	message
		.content
		.as_deref()
		.filter(|said| !said.trim().is_empty())
}

/// The words this node said as a person — the first of the path is the line a
/// chat is named after, exactly the one `view::title` derives from.
fn asked(message: &Message) -> Option<&str> {
	if message.role != Role::User {
		return None;
	}
	message
		.content
		.as_deref()
		.filter(|said| !said.trim().is_empty())
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::conversation::ClientMetrics;

	/// The chat as a turn leaves it: `first` said, `reply` answered, and the
	/// answer the head — what `proxy::TurnState::finish` writes.
	fn chat(first: &str, reply: &str) -> ConversationTree {
		let mut tree = ConversationTree::new("naming_test".into(), ClientMetrics::default());
		let said = tree.add_node(None, Message::user(first));
		let answered = tree.add_node(Some(said), Message::assistant(Some(reply.to_string())));
		tree.set_head(Some(answered));
		tree
	}

	#[test]
	fn the_ask_carries_the_first_exchange_one_line_each() {
		let asked = ask("hi\nare you there?", "Hello! What can I do for you?");
		// The shape, the cap, and the exchange itself — the first *line* only.
		assert!(asked.contains("<emoji> <title>"));
		assert!(asked.contains(&ASK_CHARS.to_string()));
		assert!(asked.contains("They said: hi\n"));
		assert!(asked.contains("You answered: Hello! What can I do for you?"));
		assert!(!asked.contains("are you there?"), "one line was asked for");
	}

	#[test]
	fn a_first_message_the_size_of_a_document_does_not_blow_the_ask() {
		let page = format!("{}\nthe rest of the page", "a".repeat(10_000));
		let asked = ask(&page, &"b".repeat(4_000));
		// One line each, each cut to the quote's own cap, so the request is
		// bounded whatever was pasted into it.
		assert!(asked.contains(&format!("{}...", "a".repeat(QUOTE_CHARS))));
		assert!(asked.contains(&format!("{}...", "b".repeat(QUOTE_CHARS))));
		assert!(!asked.contains("the rest of the page"));
		assert!(
			asked.chars().count() < 2 * QUOTE_CHARS + 400,
			"the ask is the instruction plus two capped quotes: {}",
			asked.chars().count()
		);
	}

	#[test]
	fn a_normal_answer_is_the_title() {
		assert_eq!(
			title_from_answer("🌊 Sea shanties\n"),
			Some("🌊 Sea shanties".to_string())
		);
		// …and it is the one fitter's spelling: runs of whitespace are one space.
		assert_eq!(
			title_from_answer("  🌊   Sea shanties "),
			Some("🌊 Sea shanties".to_string())
		);
	}

	#[test]
	fn an_answer_without_an_emoji_is_still_a_title() {
		assert_eq!(
			title_from_answer("Sea shanties"),
			Some("Sea shanties".to_string())
		);
	}

	#[test]
	fn a_multi_line_answer_is_not_a_title() {
		assert_eq!(
			title_from_answer("🌊 Sea shanties\n\nI hope that helps!"),
			None
		);
	}

	#[test]
	fn an_answer_longer_than_a_title_is_not_a_title() {
		// One line, and past what a title may hold: cutting it mid-sentence
		// would name the chat wrongly, so the derived title stands instead.
		let rambling = format!("🌊 {}", "word ".repeat(40));
		assert!(rambling.chars().count() > view::TITLE_MAX);
		assert_eq!(title_from_answer(&rambling), None);
		// …and the edge is the ceiling itself, nothing stricter.
		let at_the_cap = "🌊 ".to_string() + &"w".repeat(view::TITLE_MAX - 3);
		assert_eq!(at_the_cap.chars().count(), view::TITLE_MAX - 1);
		assert_eq!(title_from_answer(&at_the_cap), Some(at_the_cap));
	}

	#[test]
	fn an_empty_answer_is_not_a_title() {
		for nothing in ["", " ", "\n\t ", "\n"] {
			assert_eq!(title_from_answer(nothing), None, "{nothing:?}");
		}
	}

	#[test]
	fn only_her_first_reply_opens_the_chat() {
		let tree = chat("hi", "Hello! What can I do for you?");
		assert_eq!(
			first_exchange(&tree, "anna", true),
			Some((
				"hi".to_string(),
				"Hello! What can I do for you?".to_string()
			))
		);

		// A turn that added nothing (let go, or a step that only thought) asks
		// nothing — even though the head is still her first answer.
		assert_eq!(first_exchange(&tree, "anna", false), None);

		// **The second turn does not ask again**: two answers on the path.
		let mut twice = tree.clone();
		let said = twice.add_node(twice.head_idx(), Message::user("and the news?"));
		let answered = twice.add_node(
			Some(said),
			Message::assistant(Some("Nothing new.".to_string())),
		);
		twice.set_head(Some(answered));
		assert_eq!(first_exchange(&twice, "anna", true), None);

		// A name already stands — the picker's at the birth, or a rename.
		let mut named = tree.clone();
		named.metrics.title = Some("The lake".into());
		assert_eq!(first_exchange(&named, "anna", true), None);

		// A group, and a room the box is not in: named by their people, not by
		// themselves.
		let mut group = tree.clone();
		group.metrics.members = Some(vec!["anna".into(), "bob".into()]);
		assert_eq!(first_exchange(&group, "anna", true), None);
		let mut people = tree.clone();
		people.metrics.assistant = Some(false);
		assert_eq!(first_exchange(&people, "anna", true), None);
	}
}
