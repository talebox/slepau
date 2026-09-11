//! **The pool's maintenance pass, on a schedule.** The one thing in a
//! running node that calls [`pool::Pool::heal`].
//!
//! Placement happens twice, and the two halves answer different questions:
//!
//! - **At seal time** ([`common::init::backup`]) `ensure_durable` ranks the
//!   new manifest over the doc's placement nodes and pushes the copies it is
//!   missing. That is the fast path, and on a federation where everyone is
//!   awake it is the *only* path — a blob sealed at north is at south before
//!   anything here wakes up.
//! - **Here**, afterwards, for the copies that didn't happen: the cousin's
//!   box was off, a disk was pulled, a node joined and owes a drain. Nothing
//!   else in the process re-reads the whole pool and asks who holds what.
//!
//! Lazy repair is never the mechanism. A pool that only healed what somebody
//! happened to read would have durability that depends on what got looked
//! at, which is the same as not having any.
//!
//! ## Why the loop lives in the binary and not beside the seal
//!
//! Four reasons, in the order they'd bite:
//!
//! 1. **One pool, five carried services.** `backup_service` runs once per
//!    service ([`crate::serve::carried`]) over the *one*
//!    [`common::init::pool`]. A heal loop there would be five loops over one
//!    pool, five censuses of every peer, and five `fed_heal` records per
//!    pass all disagreeing about the same numbers.
//! 2. **The record.** A pass writes `fed_heal` and `fed_k_health`
//!    ([`vreji::fed`]), and `common` cannot depend on `vreji` — vreji
//!    depends on `common`. A loop in `common` could only write the record by
//!    inverting that or by restating the key, and a duplicated series key is
//!    a column nobody can read back.
//! 3. **The doc is the binary's.** The `Fed` this reads is the one
//!    `serve.rs` opened and handed to the wire, the front door and the
//!    plane. Heal ranking over a second reader of the same file is two
//!    answers to "who holds a copy".
//! 4. It is how [`crate::update::spawn`] and [`crate::fed::spawn`] are done,
//!    and shutdown already knows how to join one more of those.
//!
//! ## What a scheduled pass refuses to do
//!
//! - **Repair on sight.** [`pool::scrub::HEAL_MISSING_FOR_SECS`] is an hour:
//!   longer than any reboot, shorter than a working day. A node coming back
//!   up finds its peers briefly unreachable, and without the window that is
//!   indistinguishable from data loss — the cure being to re-replicate
//!   terabytes over somebody's uplink to answer a question that answers
//!   itself the moment the peers are reachable again. `0` is for a test and
//!   for a human draining a node on purpose. A scheduled pass is never given
//!   it, and [`Opts::from_env`] says so out loud when somebody sets it.
//! - **Saturate the uplink.** [`HEAL_MAX_BYTES`] per pass, the same
//!   [`pool::Budget`] a seal takes, for the same reason: the box has to keep
//!   answering HTTP while it works. A spent budget is a pause, not a
//!   failure — the ledger remembers where the pass stopped.
//! - **Start on the way out.** The shutdown every service shares is checked
//!   before a pass begins, so a `systemctl stop` or a self-update never
//!   opens a drain it would then have to wait for. A pass already running is
//!   *awaited*, not abandoned — [`crate::serve::run`] joins this task like
//!   every other, and half a heal that dropped its ledger write would be a
//!   window restarted rather than a window respected. The budget is what
//!   makes that wait bounded, which is the second reason the default is
//!   finite.
//! - **Run on a box that isn't counted.** See [`Plan::of`].
//!
//! ## Configuration
//!
//! | env | default | meaning |
//! |---|---|---|
//! | `TALEBOX_HEAL` | on | `0`/`off`/`false`/`no` and no pass ever runs |
//! | `TALEBOX_HEAL_SECS` | `21600` (6h) | how often to look |
//! | `TALEBOX_HEAL_MISSING_SECS` | `3600` (1h) | hysteresis. `0` repairs on sight — **tests and deliberate drains only** |
//! | `TALEBOX_HEAL_MAX_BYTES` | `1073741824` (1 GiB) | copied bytes per pass; `0` uncaps |
//! | `TALEBOX_HEAL_MAX_BLOBS` | unset | copies per pass; `0`/unset uncaps |
//! | `TALEBOX_HEAL_PACE_MS` | `0` | rest after each copy, for a loaded Pi |

use std::{collections::BTreeSet, env, sync::Arc, time::Duration};

use common::federation::{Doc, Fed};
use log::{error, info, warn};
use pool::{
	Budget, Node, Policy, Pool,
	scrub::{HEAL_MISSING_FOR_SECS, HealOpts, HealResult},
};
use tokio::{sync::watch, task::JoinHandle, time};

/// How often a scheduled pass runs.
///
/// Six hours, not one. A pass is a census — [`pool::Placer::holds`] is a
/// round trip per blob per candidate — so its cost scales with the pool and
/// not with the damage, which is the opposite of what an hourly cadence
/// wants. Six hours means a copy a peer missed while it was off is back
/// within a working day, and the seal path has already placed everything
/// sealed since. Scrub re-hashes the same pool daily; this is the same order
/// of patience.
pub const HEAL_EVERY_SECS: u64 = 6 * 60 * 60;

/// Copied bytes one pass may spend, before `TALEBOX_HEAL_MAX_BYTES`.
///
/// A gigabyte, four times a day, is repair — not seeding. Seeding a
/// multi-TB archive onto a new box is [`pool::exit`]'s `export`/`import`
/// over a disk in a bag, and it always was: a drain that tried to do it over
/// a domestic uplink would hold the link for a week and still lose to the
/// postman. `0` uncaps it for the human who has decided otherwise.
pub const HEAL_MAX_BYTES: u64 = 1024 * 1024 * 1024;

// ── configuration ──────────────────────────────────────────────────────

/// The cadence and the ceiling, read once at boot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Opts {
	pub secs: u64,
	pub heal: HealOpts,
}

impl Default for Opts {
	fn default() -> Self {
		Self {
			secs: HEAL_EVERY_SECS,
			heal: HealOpts {
				missing_for_secs: HEAL_MISSING_FOR_SECS,
				budget: Budget {
					max_new_bytes: Some(HEAL_MAX_BYTES),
					max_new_blobs: None,
					pace: None,
				},
			},
		}
	}
}

impl Opts {
	/// The knobs, with `0` meaning *uncapped* everywhere it is a ceiling and
	/// *on sight* where it is a delay — which is the one place the two
	/// meanings diverge, so that one is said out loud in the log.
	pub fn from_env() -> Self {
		let default = Self::default();
		let missing = number("TALEBOX_HEAL_MISSING_SECS");
		if missing == Some(0) {
			warn!(
				"[heal] TALEBOX_HEAL_MISSING_SECS=0: this box repairs on sight, with \
				 no hysteresis. That is a test's setting, or a human draining a node \
				 on purpose \u{2014} on a real schedule it re-replicates the pool every time \
				 a peer reboots."
			);
		}
		let bytes = number("TALEBOX_HEAL_MAX_BYTES").unwrap_or(HEAL_MAX_BYTES);
		Self {
			secs: number("TALEBOX_HEAL_SECS")
				.filter(|v| *v > 0)
				.unwrap_or(default.secs),
			heal: HealOpts {
				missing_for_secs: missing.unwrap_or(default.heal.missing_for_secs),
				budget: Budget {
					max_new_bytes: (bytes > 0).then_some(bytes),
					max_new_blobs: number("TALEBOX_HEAL_MAX_BLOBS")
						.filter(|v| *v > 0)
						.map(|v| v as usize),
					pace: number("TALEBOX_HEAL_PACE_MS")
						.filter(|v| *v > 0)
						.map(Duration::from_millis),
				},
			},
		}
	}
}

fn number(name: &str) -> Option<u64> {
	env::var(name).ok().and_then(|v| v.trim().parse().ok())
}

/// `TALEBOX_HEAL=0` and nothing here ever runs. The same spelling
/// `TALEBOX_WEB` uses, because an operator should only have to learn one.
fn switched_off() -> bool {
	matches!(
		env::var("TALEBOX_HEAL").as_deref(),
		Ok("0" | "off" | "false" | "no")
	)
}

// ── whose pass it is ───────────────────────────────────────────────────

/// What one pass ranks over: the doc's placement set, and the policy it is
/// measured against.
#[derive(Debug)]
pub struct Plan {
	pub policy: Policy,
	pub nodes: Vec<Node>,
	/// Households *enrolled to spread across* — not households holding any
	/// one blob. The difference is the whole two-households honesty line, and
	/// the safety screen cannot draw it without this number.
	pub households: u64,
}

impl Plan {
	/// The plan, or the reason this is not this box's pass to run.
	///
	/// Two refusals, both of which would otherwise show up as a screen full
	/// of red on a box that is fine:
	///
	/// - **A doc naming one placement node.** There is nowhere to put a
	///   second copy, so every blob would come back short forever. That is
	///   already `pool_shortfall`'s sentence at seal time, and `fed_k_health`
	///   is documented to stay quiet on a federation of one rather than
	///   restate it.
	/// - **A box the doc doesn't count.** A `mobile` node's copies never
	///   count toward K (*pins hold, never count*), so its census reads the
	///   entire pool as short and it would spend every pass pushing claims at
	///   peers that already hold everything. The nodes that *are* counted run
	///   their own passes; this one has nothing to add.
	///
	/// The per-dataset `policy` override is deliberately **not** honoured
	/// here, and that is a real edge: [`pool::Pool::heal`] walks every blob
	/// every head reaches, and a blob does not carry the dataset it was
	/// sealed under. So a pass measures against the doc's *default* policy,
	/// and a dataset with a stricter one is topped up by its next seal
	/// ([`common::init::backup::placement`], which does read the override)
	/// rather than by a heal pass.
	pub fn of(doc: &Doc, me: &[u8; 32]) -> Result<Self, &'static str> {
		let nodes = doc.placement_nodes();
		if nodes.len() < 2 {
			return Err(
				"the doc names one placement node, so there is nowhere to heal to. \
				 A pool of one is amber at seal time, not a repair job.",
			);
		}
		if !nodes.iter().any(|node| &node.key == me) {
			return Err(
				"this box isn't in the doc's placement set \u{2014} mobile, or weight 0. \
				 Pins hold and never count, so its census would read the whole pool \
				 as short; the boxes that are counted run their own pass.",
			);
		}
		let households = nodes
			.iter()
			.map(|n| n.household.as_str())
			.collect::<BTreeSet<_>>()
			.len() as u64;
		Ok(Self {
			policy: doc.dataset_defaults.pool(),
			nodes,
			households,
		})
	}
}

// ── the loop ───────────────────────────────────────────────────────────

/// The heal loop, or nothing at all.
///
/// Nothing at all when this box has no wire (no pool, or no root public key
/// to verify a doc against) or when `TALEBOX_HEAL` is off. A box that has a
/// `Fed` but no doc *does* grow the task, and the pass it runs costs one
/// `RwLock` read before it gives up: a doc arrives at a blank box by
/// ceremony, mid-run, and a loop that had refused to exist at boot would
/// need a restart to notice.
pub fn spawn(
	node: Option<Arc<crate::fed::Node>>,
	shutdown: watch::Receiver<()>,
) -> Vec<JoinHandle<()>> {
	let (Some(node), Some(pool)) = (node, common::init::pool()) else {
		return vec![];
	};
	if switched_off() {
		info!("[heal] TALEBOX_HEAL is off; nothing will repair this pool but a human.");
		return vec![];
	}
	let opts = Opts::from_env();
	info!(
		"[heal] Healing every {}s, after {}s short, up to {} per pass.",
		opts.secs,
		opts.heal.missing_for_secs,
		match opts.heal.budget.max_new_bytes {
			Some(bytes) => format!("{bytes} byte(s)"),
			None => "however many bytes it takes".into(),
		}
	);
	vec![tokio::spawn(run(node.fed.clone(), pool, opts, shutdown))]
}

async fn run(
	fed: Arc<Fed>,
	pool: &'static Pool,
	opts: Opts,
	mut shutdown: watch::Receiver<()>,
) {
	// So a box that is legitimately not healing says so once and then stops
	// filling the log with the same sentence four times a day
	let mut said: Option<&'static str> = None;
	loop {
		// Sleep first, and check the shutdown on the same select: a node
		// coming up has a recovery and a first seal to do before it censuses
		// every peer, and a node going down must not open a drain on its way
		// out.
		tokio::select! {
			_ = shutdown.changed() => return,
			_ = time::sleep(Duration::from_secs(opts.secs)) => {},
		}
		let Some(doc) = fed.doc() else {
			say(
				&mut said,
				"no placement doc yet \u{2014} a federation of zero has nothing to heal.",
			);
			continue;
		};
		let plan = match Plan::of(&doc, &pool.node_public()) {
			Ok(plan) => plan,
			Err(why) => {
				say(&mut said, why);
				continue;
			},
		};
		said = None;
		pass(pool, plan, opts.heal.clone()).await;
	}
}

/// Says it once. A reason that has not changed since the last pass is not
/// news, and a log nobody reads is the same as no log.
fn say(said: &mut Option<&'static str>, why: &'static str) {
	if said.replace(why) != Some(why) {
		info!("[heal] Not healing: {why}");
	}
}

/// One pass, off the runtime, and the two records it leaves behind.
async fn pass(pool: &'static Pool, plan: Plan, opts: HealOpts) {
	let Plan {
		policy,
		nodes,
		households,
	} = plan;
	let wanted = policy.blobs.wanted(&nodes) as u64;
	// Re-hashing nothing, but a census is a round trip per blob and a repair
	// is a disk write: neither belongs on a runtime worker.
	let done = tokio::task::spawn_blocking(move || pool.heal(&policy, &nodes, &opts)).await;
	match done {
		Ok(Ok(r)) => {
			report(&r);
			// Two records, one pass: `fed_heal` is what this box *did*,
			// `fed_k_health` is where the pool stands. The safety screen's
			// K-health column reads both, and until now nothing wrote either —
			// so the column was amber by assumption. It is now amber by
			// measurement, and it stays amber on `blobs:2 × 2 households`
			// because `households` is the count *enrolled*, not the count
			// holding: two households survive the fire, not the failure after
			// it.
			vreji::fed::log_heal(&r);
			// Only when the pass looked at something: `worst_copies` means
			// nothing on `checked == 0`, and a record carrying that zero would
			// read on the safety screen as a blob at zero copies — which,
			// when `checked > 0`, is exactly what a zero *does* mean.
			if r.checked > 0 {
				vreji::fed::log_k_health(
					r.checked as u64,
					r.short as u64,
					r.worst_copies as u64,
					wanted,
					households,
				);
			}
		},
		Ok(Err(err)) => error!("[heal] Couldn't heal the pool: {err}"),
		Err(err) => error!("[heal] The heal task went down: {err}"),
	}
}

fn report(r: &HealResult) {
	// `worst_copies` only says anything when the pass looked at something;
	// a pass over nothing gets one quiet line and no verdict.
	if r.checked == 0 {
		info!("[heal] Nothing checked this pass.");
		return;
	}
	let unread = match r.unreadable_heads {
		0 => String::new(),
		n => format!(" {n} head(s) were unreadable \u{2014} checked what the rest reach."),
	};
	// The contract on a checked pass: worst 0 is a blob at ZERO copies. The
	// loudest number there is, so the loudest line this module has.
	if r.worst_copies == 0 {
		error!(
			"[heal] A blob is down to ZERO copies \u{2014} the next loss is for good. \
			{} of {} blob(s) short, {} copy(ies) placed ({} bytes). Check your boxes now.{}",
			r.short, r.checked, r.repaired, r.bytes_copied, unread
		);
		return;
	}
	if r.short == 0 {
		info!(
			"[heal] {} blob(s) checked, every one at policy (worst {} copies).{}",
			r.checked, r.worst_copies, unread
		);
		return;
	}
	info!(
		"[heal] {} of {} blob(s) short (worst {} copies): {} copy(ies) placed \
		({} bytes), {} still inside the hysteresis window{}.{}",
		r.short,
		r.checked,
		r.worst_copies,
		r.repaired,
		r.bytes_copied,
		r.deferred,
		match r.budget_exhausted {
			true => ", and the budget ran out \u{2014} the rest is the next pass's",
			false => "",
		},
		unread
	)
}

#[cfg(test)]
mod tests {
	use common::federation::{BoxEntry, Tier};

	use super::*;

	fn entry(pk: u8, household: &str, tier: Tier, mobile: bool) -> BoxEntry {
		BoxEntry {
			key: [pk; 32],
			household: household.into(),
			share: 1,
			at: vec![format!("http://{household}.example")],
			root: tier == Tier::Root,
			blind: tier == Tier::Blind,
			mobile,
			pin: vec![],
		}
	}

	fn doc_of(entries: &[(u8, &str, Tier, bool)]) -> Doc {
		let mut doc = Doc::bootstrap("babab", [1u8; 32], "north");
		doc.boxes.clear();
		for (pk, household, tier, mobile) in entries {
			let entry = entry(*pk, household, *tier, *mobile);
			doc.boxes.insert(Doc::node_name(&entry.key), entry);
		}
		doc
	}

	#[test]
	fn a_federation_of_one_has_nowhere_to_heal_to() {
		let doc = doc_of(&[(1, "north", Tier::Member, false)]);
		let why = Plan::of(&doc, &[1u8; 32]).unwrap_err();
		assert!(why.contains("nowhere to heal to"), "{why}");
	}

	/// **Pins hold, never count** — and a box whose copies don't count is not
	/// the box to run the census. Otherwise the Pi in the rucksack reads the
	/// entire pool as short and says so, four times a day, in a series the
	/// safety screen folds by newest.
	#[test]
	fn a_mobile_box_does_not_run_the_pass() {
		let doc = doc_of(&[
			(1, "north", Tier::Member, false),
			(2, "south", Tier::Member, false),
			(3, "north", Tier::Member, true),
		]);
		let why = Plan::of(&doc, &[3u8; 32]).unwrap_err();
		assert!(why.contains("placement set"), "{why}");

		// …and the two that are counted do, over each other and not the Pi.
		let plan = Plan::of(&doc, &[1u8; 32]).unwrap();
		assert_eq!(plan.nodes.len(), 2, "the mobile box is not a candidate");
		assert_eq!(plan.households, 2);
		assert_eq!(plan.policy.blobs, doc.dataset_defaults.blobs);
	}

	/// Two boxes under one roof are one household, so a `blobs: 2 ×
	/// households` policy is still short — and the number the screen needs to
	/// say so is the *enrolled* count, which is what this carries.
	#[test]
	fn households_are_roofs_and_not_boxes() {
		let doc = doc_of(&[
			(1, "north", Tier::Member, false),
			(2, "north", Tier::Member, false),
		]);
		let plan = Plan::of(&doc, &[1u8; 32]).unwrap();
		assert_eq!((plan.nodes.len(), plan.households), (2, 1));
	}

	#[test]
	fn the_defaults_are_the_patient_ones() {
		let opts = Opts::default();
		assert_eq!(opts.secs, HEAL_EVERY_SECS);
		assert_eq!(
			opts.heal.missing_for_secs, HEAL_MISSING_FOR_SECS,
			"a scheduled pass is never given 0"
		);
		assert_eq!(opts.heal.budget.max_new_bytes, Some(HEAL_MAX_BYTES));
		assert!(opts.heal.budget.pace.is_none());
	}
}
