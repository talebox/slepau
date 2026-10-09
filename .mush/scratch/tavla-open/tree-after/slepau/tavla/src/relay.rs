//! **tavla's end of the fold lane** — where another box's transcripts become
//! this box's log (`docs/replication.md`, "Facts and union", the facts face).
//!
//! This is [`common::node::Intake`] for tavla: the node's door offers this
//! box's log ([`Relay::facts_held`]), hands each wanted fact on as JSON
//! ([`Relay::facts_cargo`]), and lands a cargo through [`Relay::absorb_facts`]
//! — parse, verify the proving box, adopt and fold in one redb transaction
//! ([`Spine::union_facts_with`]), then materialize the changed conversations
//! to their markdown files. A malformed or forged fact refuses the whole
//! cargo; the carrier keeps every one of them, the loud direction promise 2
//! wants.
//!
//! There is no entry-shaped door here. A carried [`Entry`] is a client
//! journal's write, and tavla's writes come through its OpenAI-shaped HTTP
//! door and its sockets — not a journal — so [`Relay::take`] refuses out
//! loud rather than pretending a shape this service has never had.
//!
//! **A file failure is not a refusal.** The log landed, and it is the truth;
//! the markdown is its view, and [`spine::materialize_all`] is the repair
//! entry point a boot runs. The adoption answers what actually landed.

use std::{
	collections::{BTreeMap, BTreeSet, HashSet},
	path::PathBuf,
	sync::Arc,
};

use client::{
	journal::Entry,
	union::{Held, Took},
};
use common::{
	error::Error,
	node::{Intake, Plane},
	socket::{ResourceMessage, ResourceSender},
	spine::{Fact, admit_fact, cargo_json},
	utils::{LockRecover, LockedAtomic},
};
use log::error;

use crate::conversation::spine::{self, Op, Spine, Stamped};

/// The fold lane's end of the union verb, holding exactly what an adoption
/// needs: the spine the facts land in, the data folder their files
/// materialize into, and the fanout the rest of the box reads results off.
///
/// The spine sits behind one write lock held across adopt-and-materialize,
/// for the reason chunk's relay holds its DB across its transaction: two
/// concurrent cargoes must not interleave their file writes. Reads
/// (`facts_held`, `facts_cargo`) take the read lock and see whole commits.
pub struct Relay {
	spine: LockedAtomic<Arc<Spine>>,
	dir: PathBuf,
	tx: ResourceSender,
}

impl Relay {
	/// The spine handle is the *same* one the local writer holds
	/// (`conversation::spine::boot`), so a save and an adoption serialize
	/// their fold-and-materialize through one lock.
	pub fn new(spine: LockedAtomic<Arc<Spine>>, dir: PathBuf, tx: ResourceSender) -> Self {
		Self { spine, dir, tx }
	}

	/// **Adopts foreign facts, folds, and materializes — one cargo.** The
	/// facts land in one redb transaction together with the fold
	/// ([`Spine::union_facts_with`]); the fresh set is read out of that same
	/// transaction, so nothing an earlier cargo landed is materialized
	/// twice. Answers how many facts were new; a replay is `Ok(0)`, writes
	/// no file and pings nobody.
	pub fn absorb_facts(&self, facts: &[Fact<Stamped>]) -> Result<usize, String> {
		let guard = self.spine.wlock();
		let mut fresh: Vec<Fact<Stamped>> = Vec::new();
		let (landed, folded) = guard.union_facts_with(facts, |_txn, new, _data| {
			fresh = new.to_vec();
			Ok(())
		})?;
		if landed == 0 {
			return Ok(0);
		}
		if let Err(why) = spine::materialize(&fresh, &folded, &self.dir) {
			error!(
				"Couldn't materialize the {} conversation fact(s) that landed: {why}",
				fresh.len()
			);
		}
		drop(guard);
		self.ping(&fresh, &folded);
		Ok(landed)
	}

	/// One ping per affected user for the sidebar, and one per changed
	/// transcript — the same "refetch" vocabulary every local save speaks,
	/// nobody else's sockets included. A room's change reaches **every member**
	/// (`docs/tavla.md` §2/§6): the fact's `user` is the conversation's owner,
	/// which for a room is one person of several.
	fn ping(&self, fresh: &[Fact<Stamped>], folded: &spine::Folded) {
		let mut touched: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
		for fact in fresh {
			touched
				.entry(fact.op.op.user().to_string())
				.or_default()
				.insert(fact.op.op.conversation().to_string());
		}
		for (user, conversations) in touched {
			for id in conversations {
				let members = folded.members_of(&id, &user);
				let users = HashSet::from_iter(members);
				let _ = self
					.tx
					.send(ResourceMessage::from(("conversations", users.clone())));
				let resource = format!("conversations/{id}");
				let _ = self
					.tx
					.send(ResourceMessage::from((resource.as_str(), users)));
			}
		}
	}
}

/// **May this fact enter tavla's log?** The two checks that need the record,
/// plus the schema's own shape: the ids must be path components (they name
/// files), and a message's key must be the one its fact derives — the
/// content-derived spelling every honest writer shares. The proof and
/// enrollment checks are [`common::spine::admit_fact`], the one home for
/// them, so tavla's answer cannot drift from the other seven lanes'.
///
/// An unsigned fact is left to the spine's own admission — a keyless test
/// spine takes it, a signing spine refuses it — because whether this log
/// signs is a property of the log.
fn admit(
	fact: &Fact<Stamped>,
	doc: Option<&common::federation::Doc>,
) -> Result<(), Error> {
	let op = &fact.op.op;
	for (what, value) in [("conversation", op.conversation()), ("user", op.user())] {
		if !spine::path_component(value) {
			return Err(Error::invalid(format!(
				"'{value}' isn't a {what} a transcript can live under."
			)));
		}
	}
	if let Op::MessageAdded {
		node,
		parent,
		message,
		..
	} = op
	{
		let derived =
			spine::node_key(parent.as_deref(), &fact.author, fact.op.counter, message);
		if *node != derived {
			return Err(Error::invalid(format!(
				"A message's node key '{node}' isn't the one its fact derives \
				 ('{derived}')."
			)));
		}
	}
	admit_fact(fact, doc)
}

impl Intake for Relay {
	/// The fold-lane answer to the union verb's offer question: does this
	/// log already hold `(user, op)`? The same lookup
	/// [`Intake::facts_held`] answers in bulk.
	fn seen(&self, user: &str, op: &str) -> bool { self.spine.rlock().has_fact(user, op) }

	/// **Not a shape tavla has.** A carried entry is a client journal's
	/// write; tavla's writes arrive through its HTTP door and its sockets.
	/// A mailbox-lane cargo for this dataset is a carrier that read the lane
	/// wrong, and the shape is not tavla's and no record makes it so —
	/// `Invalid`, not `Refused`: this will refuse identically on every round
	/// (`Intake::take`'s own split).
	fn take(&self, from: &str, user: &str, entry: &Entry) -> Result<Took, Error> {
		let _ = entry;
		Err(Error::invalid(format!(
			"{from} carried {user}'s write to tavla, but tavla folds facts — it \
			 takes no carried entries."
		)))
	}

	/// The whole log, as union names. Always `Some`: every tavla box boots a
	/// spine, and an empty log is a real answer — not "I can't fold".
	fn facts_held(&self) -> Option<Vec<Held>> { Some(self.spine.rlock().held()) }

	/// The facts `want` names, as JSON `Fact<Stamped>` values — the
	/// carriage half. A fact that doesn't serialize drops the whole answer
	/// rather than riding half-formed: the caller keeps every one it already
	/// had and asks again next tick.
	fn facts_cargo(&self, want: &[Held]) -> Option<Vec<serde_json::Value>> {
		cargo_json(self.spine.rlock().cargo(want))
	}

	/// **Parse, verify, adopt, fold, materialize** — the receiver's one call
	/// for a whole cargo, refused whole when anything in it is wrong.
	fn adopt_facts(&self, facts: &[serde_json::Value]) -> Result<usize, Error> {
		if facts.is_empty() {
			return Ok(0);
		}
		// Parse and admit the whole cargo before a single entry is written: a
		// malformed or forged fact refuses the cargo, not just itself. The
		// record in force is asked once, for the whole cargo.
		let doc = Plane::current().and_then(|plane| plane.doc());
		let mut cargo = Vec::with_capacity(facts.len());
		for value in facts {
			let fact: Fact<Stamped> = serde_json::from_value(value.clone()).map_err(|err| {
				Error::invalid(format!("A fact for tavla's spine didn't parse: {err}"))
			})?;
			admit(&fact, doc.as_deref())?;
			cargo.push(fact);
		}
		self.absorb_facts(&cargo).map_err(Error::invalid)
	}
}

#[cfg(test)]
mod tests {
	use std::path::Path;

	use client::union::{Offer, wanted};
	use common::{error::Kind, spine::FactKey, test_env::TmpDir};
	use tokio::sync::broadcast;

	use super::*;
	use crate::types::Message;

	fn tmp(test: &str) -> TmpDir { TmpDir::new("tavla_relay", test) }

	fn spine_at(dir: &Path) -> Arc<Spine> {
		Arc::new(Spine::open(&dir.join("tavla.spine.redb")).unwrap())
	}

	/// One box: a keyless spine on disk, its files in the same folder, and
	/// the fanout under test — the shape a boot builds (minus the key, which
	/// the relay tests that need one install themselves).
	fn boxed(
		test: &str,
	) -> (
		TmpDir,
		Arc<Spine>,
		Relay,
		broadcast::Receiver<ResourceMessage>,
	) {
		let dir = tmp(test);
		let spine = spine_at(&dir);
		let (tx, rx) = broadcast::channel(16);
		let lock = Arc::new(std::sync::RwLock::new(spine.clone()));
		let relay = Relay::new(lock, dir.path().to_path_buf(), tx);
		(dir, spine, relay, rx)
	}

	fn ask(author: &str, counter: u64, text: &str, at: u64) -> Fact<Stamped> {
		let message = Message::user(text);
		let node = spine::node_key(None, author, counter, &message);
		Fact::new(
			author,
			Stamped::new(counter, Op::MessageAdded {
				conversation: "conv".into(),
				user: "anna".into(),
				node,
				parent: None,
				message,
				at,
			}),
		)
	}

	/// A child of `parent`, said by `author`.
	fn answer(
		author: &str,
		counter: u64,
		parent: &str,
		text: &str,
		at: u64,
	) -> Fact<Stamped> {
		let message = Message::assistant(Some(text.into()));
		let node = spine::node_key(Some(parent), author, counter, &message);
		Fact::new(
			author,
			Stamped::new(counter, Op::MessageAdded {
				conversation: "conv".into(),
				user: "anna".into(),
				node,
				parent: Some(parent.to_string()),
				message,
				at,
			}),
		)
	}

	fn head(author: &str, counter: u64, to: &str) -> Fact<Stamped> {
		Fact::new(
			author,
			Stamped::new(counter, Op::HeadMoved {
				conversation: "conv".into(),
				user: "anna".into(),
				head: Some(to.to_string()),
			}),
		)
	}

	/// The union verb's four messages over the relay's JSON face, no socket:
	/// `from` offers, `to` asks for what it lacks, the cargo comes back.
	fn union(from: &Relay, to: &Relay) -> Vec<serde_json::Value> {
		let offer = Offer {
			dataset: "tavla".into(),
			held: from.facts_held().expect("a spine"),
		};
		let known: BTreeSet<Held> = to.facts_held().expect("a spine").into_iter().collect();
		let want = wanted(&offer, |held| known.contains(held));
		from.facts_cargo(&want.want).expect("a spine")
	}

	fn file(dir: &Path, user: &str) -> std::path::PathBuf {
		spine::conversation_path(dir, user, "conv")
	}

	fn folded(spine: &Spine) -> serde_json::Value {
		serde_json::to_value(spine.fold()).unwrap()
	}

	/// The face speaks the wire's JSON both ways: one box's log is offered,
	/// carried, parsed and landed at the other — the transcript file is
	/// materialized, one ping goes out, and a replay lands nothing and pings
	/// nobody.
	#[test]
	fn the_facts_face_speaks_json_and_lands_a_cargo() {
		let (dir_a, spine_a, a, _rx_a) = boxed("face_a");
		let (dir_b, _spine_b, b, mut rx_b) = boxed("face_b");
		spine_a
			.apply_facts(&[ask("anna", 1, "hello", 100)])
			.unwrap();

		let cargo = union(&a, &b);
		assert_eq!(cargo.len(), 1, "one fact is one message");
		assert_eq!(b.adopt_facts(&cargo).unwrap(), 1);
		assert!(rx_b.try_recv().is_ok(), "one ping after the cargo landed");
		assert!(rx_b.try_recv().is_ok(), "…and one for the transcript");
		assert_eq!(
			a.facts_held().unwrap(),
			b.facts_held().unwrap(),
			"both boxes hold the same log"
		);

		let written = std::fs::read_to_string(file(&dir_b, "anna")).unwrap();
		assert!(
			written.contains("hello"),
			"the cargo materialized: {written}"
		);
		assert!(
			!file(&dir_a, "anna").exists(),
			"box A applied facts directly, so its file repair waits for boot"
		);

		assert_eq!(b.adopt_facts(&cargo).unwrap(), 0, "a replay lands nothing");
		assert!(rx_b.try_recv().is_err(), "and pings nobody");
	}

	/// **Two boxes, one transcript.** A and B hold the same ask, then each
	/// mints a child under it while parted; the two deliveries cross, and
	/// both folds land on the same tree — keys and all — with both children
	/// under the one parent.
	#[test]
	fn two_boxes_converge_on_concurrent_children() {
		let (dir_a, spine_a, a, _rx_a) = boxed("children_a");
		let (dir_b, spine_b, b, _rx_b) = boxed("children_b");
		let root = ask("anna", 1, "ask", 100);
		let root_key = match &root.op.op {
			Op::MessageAdded { node, .. } => node.clone(),
			_ => unreachable!(),
		};
		spine_a.apply_facts(std::slice::from_ref(&root)).unwrap();
		let cargo = union(&a, &b);
		assert_eq!(b.adopt_facts(&cargo).unwrap(), 1);

		// Both boxes answer the same ask, neither knowing the other did.
		spine_a
			.apply_facts(&[answer("anna", 2, &root_key, "mine", 110)])
			.unwrap();
		spine_b
			.apply_facts(&[answer("bob", 1, &root_key, "theirs", 111)])
			.unwrap();

		let a_to_b = union(&a, &b);
		let b_to_a = union(&b, &a);
		assert_eq!(b.adopt_facts(&a_to_b).unwrap(), 1);
		assert_eq!(a.adopt_facts(&b_to_a).unwrap(), 1);

		assert_eq!(folded(&spine_a), folded(&spine_b), "one fold, two boxes");
		let tree = spine_a.fold();
		let conv = tree.get("conv").unwrap();
		assert_eq!(conv.nodes.len(), 3, "the ask and both answers");
		let children: Vec<&str> = conv
			.nodes
			.iter()
			.flat_map(|node| node.children.iter())
			.map(|&i| conv.nodes[i].message.content.as_deref().unwrap())
			.collect();
		assert_eq!(children.len(), 2, "both children hang off the ask");
		assert!(
			children.contains(&"mine") && children.contains(&"theirs"),
			"one node per child, not a collision: {children:?}"
		);
		assert_eq!(
			std::fs::read_to_string(file(&dir_a, "anna")).unwrap(),
			std::fs::read_to_string(file(&dir_b, "anna")).unwrap(),
			"the materialized views agree too"
		);
	}

	/// A concurrent head move picks the same head on both boxes: registers
	/// are last-writer-wins under `(counter, author, op_id)`.
	#[test]
	fn a_concurrent_head_move_picks_the_same_head() {
		let (_dir_a, spine_a, a, _rx_a) = boxed("head_a");
		let (_dir_b, spine_b, b, _rx_b) = boxed("head_b");
		let root = ask("anna", 1, "ask", 100);
		spine_a.apply_facts(std::slice::from_ref(&root)).unwrap();
		let cargo = union(&a, &b);
		b.adopt_facts(&cargo).unwrap();

		// The same counter from two authors: the greater author wins, on
		// both boxes, whichever delivery order they see.
		spine_a.apply_facts(&[head("anna", 1, "babab")]).unwrap();
		spine_b.apply_facts(&[head("bob", 1, "dabab")]).unwrap();
		let a_to_b = union(&a, &b);
		let b_to_a = union(&b, &a);
		b.adopt_facts(&a_to_b).unwrap();
		a.adopt_facts(&b_to_a).unwrap();

		assert_eq!(folded(&spine_a), folded(&spine_b));
		assert_eq!(
			spine_a.fold().get("conv").unwrap().metrics.head.as_deref(),
			Some("dabab"),
			"the same counter, the greater author wins"
		);
	}

	/// A delete removes the conversation everywhere — the fold drops it and
	/// the materialized file goes with it.
	#[test]
	fn a_delete_removes_it_everywhere() {
		let (dir_a, spine_a, a, _rx_a) = boxed("delete_a");
		let (dir_b, spine_b, b, _rx_b) = boxed("delete_b");
		spine_a
			.apply_facts(&[ask("anna", 1, "hello", 100)])
			.unwrap();
		let cargo = union(&a, &b);
		b.adopt_facts(&cargo).unwrap();
		assert!(file(&dir_b, "anna").exists());

		spine_a
			.apply_facts(&[Fact::new(
				"anna",
				Stamped::new(2, Op::ConversationDeleted {
					conversation: "conv".into(),
					user: "anna".into(),
				}),
			)])
			.unwrap();
		let cargo = union(&a, &b);
		assert_eq!(b.adopt_facts(&cargo).unwrap(), 1);

		assert!(spine_a.fold().get("conv").is_none());
		assert!(spine_b.fold().get("conv").is_none());
		assert!(
			!file(&dir_a, "anna").exists(),
			"the tombstone is an absence"
		);
		assert!(!file(&dir_b, "anna").exists());
	}

	/// **A forged proof refuses the whole cargo** — the signature no longer
	/// covers the op it rode with — and the box logs nothing, good facts
	/// included.
	#[test]
	fn a_forged_fact_refuses_the_whole_cargo() {
		let (_dir_a, spine_a, a, _rx_a) = boxed("forged_a");
		let (_dir_b, _spine_b, b, _rx_b) = boxed("forged_b");
		spine_a.sign_facts_with(FactKey::from_bytes([7; 32]));
		let good = ask("anna", 1, "hello", 100);
		spine_a
			.try_commit((), vec![good.op.clone()], "anna", true)
			.unwrap();

		let cargo = a.facts_cargo(&a.facts_held().unwrap()).unwrap();
		let mut tampered: Fact<Stamped> = serde_json::from_value(cargo[0].clone()).unwrap();
		tampered.op.counter += 1;
		let err = b
			.adopt_facts(&[serde_json::to_value(&tampered).unwrap()])
			.expect_err("a forged fact is refused");
		assert_eq!(err.kind(), Kind::Invalid);
		assert!(b.facts_held().unwrap().is_empty(), "nothing landed");
	}

	/// **A proof from a node no record enrolls is refused.** The signature
	/// is good; the record is what says who may write, and this test process
	/// enrolls only its own fixture key.
	#[test]
	fn a_proof_from_an_unenrolled_node_is_refused() {
		let (_dir_a, spine_a, a, _rx_a) = boxed("enrolled_a");
		let (_dir_b, _spine_b, b, _rx_b) = boxed("enrolled_b");
		spine_a.sign_facts_with(FactKey::from_bytes([5; 32]));
		let good = ask("anna", 1, "hello", 100);
		spine_a.try_commit((), vec![good.op], "anna", true).unwrap();

		let cargo = a.facts_cargo(&a.facts_held().unwrap()).unwrap();
		let err = b
			.adopt_facts(&cargo)
			.expect_err("nobody signs for an unknown key");
		assert_eq!(err.kind(), Kind::Refused);
		assert!(b.facts_held().unwrap().is_empty(), "nothing landed");
	}

	/// A message whose carried key isn't the one its fact derives is refused
	/// whole — the content-derived rule is the schema's, and the receiver is
	/// where a foreign writer meets it.
	#[test]
	fn a_wrong_node_key_refuses_the_cargo() {
		let (_dir_a, _spine_a, _a, _rx_a) = boxed("key_a");
		let (_dir_b, _spine_b, b, _rx_b) = boxed("key_b");
		let mut fact = ask("anna", 1, "hello", 100);
		if let Op::MessageAdded { node, .. } = &mut fact.op.op {
			*node = "babab_babab_babab_babab".into();
		}
		let err = b
			.adopt_facts(&[serde_json::to_value(&fact).unwrap()])
			.expect_err("a node key that doesn't derive is refused");
		assert_eq!(err.kind(), Kind::Invalid);
		assert!(b.facts_held().unwrap().is_empty(), "nothing landed");
	}
}
