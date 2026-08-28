//! **The release wave.** Whether this node may install the new build yet,
//! and why.
//!
//! A federated household updates in an order the root signs
//! ([`pool::release::Gate`]), so the box the family types into is the last
//! one to move. [`wave_gate`] is the whole of it from `serve.rs`'s side:
//! the same [`crate::update`] loop, under a predicate. With no wire, or no
//! gate on the release, it *is* `update::spawn` and nothing else.

use std::{
	collections::{BTreeMap, BTreeSet},
	path::Path,
	sync::{Arc, RwLock},
};

use common::{federation::Doc, wire::Beacon};
use log::info;
use pool::release::Gate;
use tokio::{sync::watch, task::JoinHandle};

use super::node::Node;

// ── the release wave ───────────────────────────────────────────────────

/// Whether this node may install the new build yet, and why.
///
/// The `why` is not decoration: a node that quietly declines to update for
/// six hours is indistinguishable from a node whose updater is broken, and
/// the difference is the one thing an operator needs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Wave {
	pub ready: bool,
	pub why: String,
}

impl Wave {
	fn go(why: impl Into<String>) -> Self {
		Self {
			ready: true,
			why: why.into(),
		}
	}
	fn hold(why: impl Into<String>) -> Self {
		Self {
			ready: false,
			why: why.into(),
		}
	}
}

/// **Readers first, owner last** — the wave, from beacons.
///
/// The split of labour is the point, and it is upstream's: **the wire
/// counts beacons, `pool` decides.** This function does the counting — how
/// many of the nodes holding our datasets are reporting [`Gate::beacon`] —
/// and hands the number to [`Gate::satisfied`], which is root-signed
/// arithmetic no node can talk itself out of. Reimplementing the rule here
/// would be a second copy of a decision the publisher signed.
///
/// A release with **no gate** is not gated. The publisher didn't ask for an
/// order, so inventing one here would be this node deciding its own release
/// policy — precisely what the signed field exists to prevent.
///
/// Pure over its inputs, because "does this box update now" is a decision
/// that should be a test rather than a six-hour wait.
pub fn wave_ready(
	gate: Option<&Gate>,
	version: &str,
	i_own: bool,
	holders: &[String],
	beacons: &BTreeMap<String, Beacon>,
	waited: u64,
) -> Wave {
	let Some(gate) = gate else {
		return Wave::go(format!(
			"{version} carries no release gate, so there is no wave to wait for."
		));
	};
	// Healthy readers are the *holders* running the build the gate names —
	// not every peer. A node that holds none of our datasets surviving the
	// new build says nothing about whether ours will.
	let (healthy, waiting): (Vec<&String>, Vec<&String>) = holders
		.iter()
		.partition(|name| beacons.get(*name).is_some_and(|b| b.build == gate.beacon));
	let count = healthy.len() as u32;

	if !gate.satisfied(count, waited, i_own) {
		return Wave::hold(format!(
			"{version} wants {} holder(s) on {} first and {count} has/have \
			 beaconed it; still waiting on {}. The owner goes last.",
			gate.readers,
			gate.beacon,
			join(&waiting)
		));
	}
	if !i_own {
		return Wave::go(format!(
			"This node owns nothing, so it takes {version} on sight of the head \u{2014} \
			 readers first."
		));
	}
	if gate.grace_secs > 0 && waited >= gate.grace_secs && count < gate.readers {
		return Wave::go(format!(
			"Waited {waited}s for {} \u{2014} past the {}s grace, so a dead peer \
			 doesn't pin the fleet. Taking {version}.",
			join(&waiting),
			gate.grace_secs
		));
	}
	Wave::go(format!(
		"{count} holder(s) are on {}; the owner goes last, so {version} it is.",
		gate.beacon
	))
}

fn join(names: &[&String]) -> String {
	if names.is_empty() {
		return "nobody".into();
	}
	names
		.iter()
		.map(|v| v.as_str())
		.collect::<Vec<_>>()
		.join(", ")
}

/// The nodes that hold a replica of anything this box owns — the set an
/// owner waits on. Derived from the doc, so it moves when placement does.
///
/// Mobile nodes are excluded for the same reason placement excludes them:
/// **pins hold, never count**, and an owner held on an old build by a Pi
/// that drove away is exactly the corpse the grace window exists for.
pub fn my_holders(doc: &Doc, me: &str) -> Vec<String> {
	let mut out: BTreeSet<String> = BTreeSet::new();
	for (name, entry) in &doc.nodes {
		if name == me || entry.is_mobile() {
			continue;
		}
		out.insert(name.clone());
	}
	out.into_iter().collect()
}

/// Does this node hold the pen for anything? The doc's default rule is
/// "nodes own what they mint", so a node with a name owns its own prefix
/// the moment anything under it exists. [`wave_ready`]'s `i_own`.
pub fn owns_anything(doc: &Doc, me: &str, datasets: &[String]) -> bool {
	datasets
		.iter()
		.any(|dataset| doc.owner_of(dataset) == Some(me))
}

/// The release this node's channel points at, or `None` for a node that
/// follows none, can't read one, or has never had one published to it.
///
/// Never an error: a node that cannot reach its channel keeps running the
/// build it has, and a *wave* that cannot read one must not hold the
/// updater it is standing in front of.
fn head_release() -> Option<pool::release::Release> {
	use pool::release::{Channel, root_public};
	let channel = crate::update::channel_from_env()?;
	let pool = common::init::pool()?;
	let root = root_public(Path::new(pool::K_RELEASE_PUB.as_str())).ok()?;
	Channel::open(pool, root, &channel)
		.ok()?
		.latest()
		.ok()
		.flatten()
		.map(|signed| signed.release)
}

impl Node {
	/// This node's turn, or not, as of now.
	///
	/// `waited` is how long this node has been holding — the caller's clock,
	/// because the grace window is measured from when *this* box first saw
	/// the release and not from when the publisher signed it.
	pub fn wave(&self, waited: u64) -> Wave {
		let Some(release) = head_release() else {
			return Wave::go("No release channel to read, so nothing to wait for.");
		};
		if release.version == crate::VERSION {
			return Wave::go(format!("Already on {}.", release.version));
		}
		let (Some(doc), Some(me)) = (self.doc(), self.me()) else {
			// A federation of zero has no readers to go first and no owner to
			// go last. Chapter 2's behaviour, which is "just update".
			return Wave::go(format!(
				"This box isn't in a placement doc, so there is no wave: taking {}.",
				release.version
			));
		};
		let datasets = self.heads.datasets().unwrap_or_default();
		wave_ready(
			release.gate.as_ref(),
			&release.version,
			owns_anything(&doc, &me, &datasets),
			&my_holders(&doc, &me),
			&self.beacons(),
			waited,
		)
	}
}

/// **The self-update loop, behind the wave.**
///
/// Replaces `serve.rs`'s bare [`crate::update::spawn`] with the same loop
/// under a predicate: the binary is pulled, verified and staged as eagerly
/// as ever, and only the *promote* waits for [`Node::wave`] to say it is
/// this node's turn. An owner therefore spends the wait one rename away
/// from the new build instead of one download away, and still does not go
/// in front of the readers whose survival the publisher asked to see.
///
/// Two behaviours from before the wave, kept: a node that follows no
/// channel grows no task at all, and a node with no wire goes straight
/// through.
pub fn wave_gate(
	node: Option<Arc<Node>>,
	shutdown_tx: watch::Sender<()>,
	shutdown_rx: watch::Receiver<()>,
) -> Vec<JoinHandle<()>> {
	// A node that follows no channel has no updater and must not grow a task
	// here either — `update::spawn` answers `None` for exactly this, and a
	// gate in front of nothing is still nothing.
	if crate::update::channel_from_env().is_none() {
		return vec![];
	}
	let Some(node) = node else {
		// No wire, so no beacons to count and no doc to read an owner out of.
		// Straight through, exactly as before the wave existed.
		return crate::update::spawn(shutdown_tx, shutdown_rx)
			.into_iter()
			.collect();
	};
	// The grace window is measured from when *this* box first saw the
	// release and not from when the publisher signed it: a box that spent a
	// week switched off must not wake up already past its own grace and skip
	// the wave it exists to take part in.
	let since = pool::now_secs();
	let said = RwLock::new(String::new());
	crate::update::spawn_gated(shutdown_tx, shutdown_rx, move |_release| {
		// The release is `Node::wave`'s to read: it asks the channel head
		// itself, and that head is the document being offered here.
		let wave = node.wave(pool::now_secs().saturating_sub(since));
		// Once per reason, not once a tick: a held node should be visible in
		// a log a human reads, and a held node repeating itself every minute
		// is how a log stops being read.
		if *said.read().unwrap() != wave.why {
			match wave.ready {
				true => info!("[fed] {}", wave.why),
				false => info!("[fed] Holding the self-update. {}", wave.why),
			}
			*said.write().unwrap() = wave.why.clone();
		}
		wave.ready
	})
	.into_iter()
	.collect()
}
