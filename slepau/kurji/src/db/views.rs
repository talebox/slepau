//! Views (`docs/kurji.md`, "Views — membership, layout, fence"; the
//! ratified contract at the phase 7 brief's `CONTRACT-views.md`): the unit
//! of organization, and the only one. A view is membership + layout +
//! fence — kurji resolves the filters it owns (kind, date, arrival,
//! batch, folder) over its own facts; meaning filters (label, person,
//! event, text) are lanli's, resolved through `POST /lanli/resolve` and
//! folded in by set arithmetic. **Seam 2** built membership + layout +
//! the starter set, read-only. **Seam 3** gives the fence its two verbs
//! (`DB::fence_view`) and the honesty line (`DB::view_edge`) — both live
//! on `DB::resolve_view`.
//!
//! **The question is the whole rule.** `resolve_view` is
//! `resolve_membership` minus `fence.out`, and nothing else: a `fence.in_`
//! entry is the record of a drop's told, never a membership claim exempt
//! from the filters (the owner's ruling). That is why a drop asks the
//! question again after its commit — a mount and a web listing can never
//! disagree because both read the same answer.
//!
//! **The edit generation guards the question, and only the question.**
//! [`DB::edit_view`]'s `at` refuses a write written from a question the
//! view has moved past, and an edit that asks for exactly what the record
//! already holds is **no write at all**: nothing is persisted, the
//! generation stays put ([`Edit::is_identity`]), so an autosave that
//! changed nothing can never move a view out from under another tab.
//! [`DB::fence_commit`]'s `at` guards its *adding* half for the same
//! reason — a told is aimed at the question the plan read — while the
//! erasing verbs (`out`, `unin`, `unout`) take something back off the
//! view's own record and are never stale.
//!
//! **Built 2026-09-08 — the grammar the builder wanted** (`docs/kurji.md`,
//! "What the builder wanted and the grammar can't say"): a window that
//! rolls ([`Window`]), a date filter that names its clock ([`Clock`]), a
//! shelf and a machine, eight kinds instead of five, a floor under the
//! scored filters ([`Detent`]), an [`Order`] on the view, `tree` as a
//! layout, and `Near` on the wire. Every one of them is additive: an old
//! view blob loads and means exactly what it meant.
//!
//! **Joined 2026-09-09**: lanli answers `Near` now (its `near` clause on
//! `/members`, its vectors underneath), and [`Order::Closest`] gets its
//! number from `POST /lanli/closest` — a *rank over the membership*, at
//! the widest detent, never a second gate. The one thing a `near` never
//! carries is a [`Detent`]: a cosine is a distance and a detent is a
//! confidence in a judgment, and the wire's single float cannot mean
//! both.
//!
//! And, underneath all of it, the rule that makes adding any of them
//! safe: **anything this build can't read resolves honest-absent.** An
//! unrecognized filter type, kind, clock, window, detent or seed kind
//! becomes its type's `Unknown` — the word it was written in where the
//! type is a word, **the JSON it arrived as** where it isn't — never
//! vacuously true and never silently dropped — because `K_VIEWS` is one
//! blob holding every owner's views, and a hard decode error in one of
//! them used to reset the box's whole view set to empty with nothing
//! said.

use std::collections::{BTreeSet, HashMap};

use common::{
	proquint::Proquint,
	utils::{LockRecover, LockedAtomic, get_secs},
};
use lazy_static::lazy_static;
use serde::{Deserialize, Serialize, ser::SerializeStruct};

use super::{Arrived, DB, Media, MediaId, oplog::Op, spine, tree, view::KindFacet};

/// A view's own id — a proquint, like every other id
/// ([`docs/anchor.md`]'s convention; see [`MediaId`]).
pub type ViewId = Proquint<u64>;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct View {
	pub id: ViewId,
	/// "wedding" — the dirname under `kurji/` once dacru mounts it
	/// (seam 4; not built here).
	pub name: String,
	/// A view is one person's; the scoping invariant holds
	/// (`docs/lanli.md`) — every read and write below is owner-checked.
	pub owner: String,
	pub membership: Membership,
	pub layout: Layout,
	/// What comes first (item 9) — part of the question, remembered.
	/// `#[serde(default)]` so every blob written before it existed loads
	/// as [`Order::Newest`], which is what it always was.
	#[serde(default)]
	pub order: Order,
	/// Which clock the question reads **when its membership names none** —
	/// the record's half of `docs/room.md` §3's
	/// `question = {membership, q, clock, order, layout}`. A date range
	/// carries its own clock ([`Filter::DateRange`]) and that one wins
	/// where it exists; this is the fallback a When-clock pick with no date
	/// filter needs, so a choice that changes the reading — the
	/// histogram's clock, the undated counts, the display order — is in the
	/// record instead of resetting on reload. Never a filter: it resolves
	/// nothing and changes no membership.
	///
	/// `#[serde(default)]` is [`Clock::Taken`], which is what every view
	/// meant before the field existed.
	#[serde(default)]
	pub clock: Clock,
	#[serde(default)]
	pub fence: Fence,
	/// The **edit generation**: how many times this view has been written,
	/// bumped by [`DB::persist_view`] on every write there is — a rename, a
	/// membership PATCH, a fence commit, a migration. It is what makes the
	/// fence's two phases honest: [`DB::fence_plan`] reads under a read
	/// lock, the tolds go over the wire with **no** lock held, and
	/// [`DB::fence_commit`] refuses if the view moved in between, instead
	/// of applying a plan that was decided about a different question.
	///
	/// A write that asks for what the record already holds never reaches
	/// [`DB::persist_view`] ([`Edit::is_identity`]), so an unchanged save
	/// leaves the generation — and every other tab's `at` — where it was.
	///
	/// `#[serde(default)]`, so every view written before it existed loads
	/// as generation 0 and gets its first bump on its next write.
	#[serde(default)]
	pub edits: u64,
	pub created: u64,
	/// A worked example, minted the first time a person touches their
	/// views at all ([`DB::ensure_starters`]) — deletable, and nothing
	/// breaks when it goes: no code may assume a starter exists.
	#[serde(default)]
	pub starter: bool,
	/// **The room's own home view — `library`** ([`HOME_VIEW_NAME`]).
	/// Exactly one per owner,
	/// minted for every owner by [`DB::ensure_home`] whether or not they
	/// already had views, so an existing box meets it on its next ask
	/// (`docs/kurji.md`, "Where views are born, and live"). Its content is
	/// the blank question: [`Membership::default`] (the settled
	/// everything), flat, given names, [`Order::Newest`], no fence — an
	/// ordinary view in every way a person can act on, except that
	/// [`DB::delete_view`] refuses it: the room's floor is not a thing to
	/// be left without.
	///
	/// `#[serde(default)]`, so every blob written before the marker
	/// existed loads as `false` — and the first ask mints the home view
	/// such a box never had rather than promoting one it did:
	/// [`DB::create_view`]'s names are only trimmed, never unique, so a
	/// person's own view called `library` is theirs, and this flag is what
	/// tells the two apart.
	#[serde(default)]
	pub root: bool,
}

impl View {
	/// Whether [`Order::Closest`] is even on offer: closeness needs
	/// something to be close *to*, which is at least one scored filter in
	/// the question (`docs/kurji.md`, item 9). With none it is **disabled,
	/// not silently equal to newest** — a mode that quietly does nothing
	/// is a mode that lies about what it did.
	pub fn can_order_closest(&self) -> bool {
		filters_of(&self.membership)
			.any(|f| matches!(f, Filter::Near { .. }) || f.min().is_some() || !f.is_local())
	}

	/// The order this box will actually use: the person's, unless it isn't
	/// on offer or this build can't read it — then newest, the honest
	/// fallback for a thing that is half question and half render.
	pub fn effective_order(&self) -> Order {
		match self.order.degraded() {
			Order::Closest if !self.can_order_closest() => Order::Newest,
			other => other,
		}
	}
}

/// What one `PATCH` asks the store to change — every field optional
/// (absent leaves the record's own), carried as one value so the version
/// guard and the fields it guards can't drift apart. The door's
/// `ViewEdit` body maps straight onto it.
#[derive(Default, Clone, Debug)]
pub struct Edit {
	/// The [`View::edits`] the question was written from. `Some(gen)`
	/// refuses the whole write when the view has moved since —
	/// [`VIEW_MOVED`], answered `409` by the door, the fence's own shape
	/// ([`DB::fence_commit`]). `None` is an older client's PATCH, and means
	/// exactly what every PATCH meant before the field existed:
	/// last-writer-wins, making no claim about what the writer holds.
	pub at: Option<u64>,
	pub name: Option<String>,
	pub membership: Option<Membership>,
	pub layout: Option<Layout>,
	pub order: Option<Order>,
	/// The question's clock, when its membership names none
	/// ([`View::clock`]).
	pub clock: Option<Clock>,
}

impl Edit {
	/// Whether this edit asks the record for nothing: every field it names
	/// already holds the value it would write, and a field it doesn't name
	/// is untouched either way. `at` is the guard — a claim about what the
	/// writer holds, not a field to compare — and is deliberately not
	/// consulted here.
	///
	/// The comparison is structural, on the decoded values: a `Membership`
	/// (or a layout, order or clock) that was re-serialized but decodes
	/// equal is equal, and equal means no write — the safe direction, since
	/// writing an identical value back is the same record either way,
	/// while anything that decodes different writes.
	pub fn is_identity(&self, view: &View) -> bool {
		self.name.as_ref().is_none_or(|v| *v == view.name)
			&& self
				.membership
				.as_ref()
				.is_none_or(|v| *v == view.membership)
			&& self.layout.as_ref().is_none_or(|v| *v == view.layout)
			&& self.order.as_ref().is_none_or(|v| *v == view.order)
			&& self.clock.as_ref().is_none_or(|v| *v == view.clock)
	}
}

/// A query over the whole corpus: `all of / any of / none of` groups of
/// flat filters, one level of nesting — never a `Filter` holding another
/// `Membership` — plus the user's real folders, held whole, by reference.
///
/// **A folder entry is a real path or the view doesn't decode**, the same
/// refusal `Vec<String>` gives a `5` one level down. `""` — or `"///"` —
/// is not "no path": [`DB::resolve_tree_path`] drops the empty segments
/// and hands back the tree's own root, so the walk under it would hold
/// **every** record the tree names, and `subtract_folders_out` would shut
/// every one of them out. No writer mints one, and "everything" is the
/// worse of the two wrong answers (`docs/room.md` §5's machine name that
/// names no machine is the same rule one level down), so the whole view is
/// refused at the door rather than answered with a superset. A list that
/// isn't a list is the derive's own refusal.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Membership {
	pub all_of: Vec<Filter>,
	pub any_of: Vec<Filter>,
	pub none_of: Vec<Filter>,
	/// Real tree paths (`docs/anchor.md`'s tree — `hosts/<machine>/…`
	/// until M3's canonical `tree/` lands), by reference: the actual
	/// folder, whole, never copied.
	#[serde(default, deserialize_with = "folder_paths")]
	pub folders: Vec<String>,
	/// `folders`' subtractive twin (`docs/room.md` §5): a record with any
	/// tree path under one of these sits outside the view entirely,
	/// whatever the groups and `folders` said — the resolve readout's ×.
	#[serde(default, deserialize_with = "folder_paths")]
	pub folders_out: Vec<String>,
}

/// One folder list off the wire — `Vec<String>`, and every entry a path
/// that names a folder. `""` and `"///"` name the tree's own root
/// instead: [`DB::resolve_tree_path`] skips the empty segments, so the
/// walk under it is **every** record the tree names, never none. That is
/// the same "everything" [`Filter::Machine`]'s nameless spelling
/// refuses one level down, and no writer in the tree mints one — so the
/// shape is refused rather than answered ([`db::spine::load_views`] keeps
/// the view verbatim and never serves it). Missing the field is still no
/// list: `#[serde(default)]` on the fields answers it here.
fn folder_paths<'de, D>(deserializer: D) -> Result<Vec<String>, D::Error>
where
	D: serde::Deserializer<'de>,
{
	let paths = Vec::<String>::deserialize(deserializer)?;
	if paths.iter().any(|p| p.trim_matches('/').is_empty()) {
		return Err(serde::de::Error::custom(
			"a folder path that names no folder",
		));
	}
	Ok(paths)
}

///
/// **The wire is read by hand, and the reason is `docs/kurji.md`'s
/// forward-compat fix.** `#[serde(other)]` on an adjacently tagged enum
/// routes an unknown `type` to a *unit* variant and then still tries to
/// read the `value` into it — so `{"type":"hologram","value":7}`, which is
/// exactly the shape a newer box writes, is a hard error, and a hard error
/// in one filter used to reset every owner's views on the box. So:
/// [`FilterWire`] carries the variants this build knows, an untagged
/// wrapper catches everything else, and the original JSON rides along in
/// [`Filter::Unknown`] — read back out verbatim on the way to disk, so an
/// older box passing a newer view through never quietly flattens it.
#[derive(Clone, Debug, PartialEq)]
pub enum Filter {
	/// media resolves — off [`KindFacet::matches`], eight kinds since
	/// 2026-09-08.
	Kind(KindFacet),
	/// media resolves — a span on one of the record's three clocks,
	/// inclusive both ends.
	DateRange {
		from: Option<u64>,
		to: Option<u64>,
		/// A relative bound, resolved at read time — a window that rolls
		/// forever ("the last 30 days" is a standing question, never a
		/// snapshot of the day it was minted). When set it **wins over**
		/// `from`/`to`.
		within: Option<Window>,
		/// Which clock this range means. Absent is [`Clock::Taken`], which
		/// is exactly what every blob written before this field meant.
		clock: Option<Clock>,
	},
	/// media resolves — [`Media::arrival`]'s `how`.
	Arrival(Arrived),
	/// media resolves — [`Media::arrival`]'s `batch`, verbatim.
	Batch(String),
	/// lanli resolves.
	Label(Scored),
	/// lanli resolves.
	Person(Scored),
	/// lanli resolves.
	Event(Scored),
	/// lanli resolves — caption/seen/told text.
	Text(Scored),
	/// lanli resolves — `keep` / `tuck` / `system`, the judgment that keeps
	/// a view from filling with build output and app data. A judgment, so
	/// it is tellable, and so it is lanli's and not local.
	Shelf(Scored<ShelfFacet>),
	/// media resolves — which machine's tree these bytes arrived on, off
	/// the `hosts/<machine>/…` path the tree already keys everything by.
	/// A fact about how it got here, so a drop can't rewrite it.
	///
	/// The name is read the way every other path is: [`DB::resolve_tree_path`]
	/// drops the empty segments, so `"//anna"`, `"/anna"` and `"anna/"`
	/// all name the machine `anna`, and a value with a real segment after
	/// the first (`"anna//Pictures"`) names that folder under it. A name
	/// with no segment at all (`""`, `"//"`) is the whole `hosts/` root
	/// instead — every machine's tree — and is refused ([`Filter::unreadable`]).
	Machine(String),
	/// media resolves — [`DB::on_the_counter`]'s word: `true` is the
	/// counter (the gallery), `false` is the attic. The old counter-only
	/// gallery becomes a chip on the one universe (`docs/room.md` §5).
	Counted(bool),
	/// "Like this" — an item, a word, or a whole place to be near
	/// (`docs/kurji.md`, item 10). lanli resolves it, off the vectors it
	/// keeps: the clause goes out as `{"near": {"seed", "threshold"?}}`
	/// and comes back scored by the cosine itself.
	///
	/// `threshold` absent means **lanli's own cut, picked by seed kind**
	/// — not a detent. A word is one token weighed against a fifty-token
	/// recipe and an item is a recipe against a recipe; the two sit a
	/// factor of five apart, so there is deliberately no single default
	/// and usually nothing to send.
	Near { seed: Seed, threshold: Option<f32> },
	/// A filter type a newer Talebox knows and this one doesn't, carrying
	/// the words it was written in. It resolves like a meaning filter that
	/// couldn't be answered — never vacuously true, never silently
	/// dropped, never a reason to lose the view it sits in — and it is
	/// written back out **exactly as it came**, so passing through an
	/// older box costs a person nothing.
	Unknown(serde_json::Value),
}

/// [`Filter`]'s wire, for the variants this build knows — the derive that
/// does the real reading and writing. `Filter::Unknown` has no row here on
/// purpose: it is everything this enum *can't* say.
#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
enum FilterWire {
	Kind(KindFacet),
	DateRange {
		#[serde(default, skip_serializing_if = "Option::is_none")]
		from: Option<u64>,
		#[serde(default, skip_serializing_if = "Option::is_none")]
		to: Option<u64>,
		#[serde(default, skip_serializing_if = "Option::is_none")]
		within: Option<Window>,
		#[serde(default, skip_serializing_if = "Option::is_none")]
		clock: Option<Clock>,
	},
	Arrival(Arrived),
	Batch(String),
	Label(Scored),
	Person(Scored),
	Event(Scored),
	Text(Scored),
	Shelf(Scored<ShelfFacet>),
	Machine(String),
	Counted(bool),
	Near {
		seed: Seed,
		#[serde(default, skip_serializing_if = "Option::is_none")]
		threshold: Option<f32>,
	},
}
// Both directions are exhaustive matches, so a variant added to one and
// forgotten in the other doesn't compile. That is the whole reason the
// mirror is safe to keep.
impl From<FilterWire> for Filter {
	fn from(w: FilterWire) -> Self {
		match w {
			FilterWire::Kind(k) => Filter::Kind(k),
			FilterWire::DateRange {
				from,
				to,
				within,
				clock,
			} => Filter::DateRange {
				from,
				to,
				within,
				clock,
			},
			FilterWire::Arrival(a) => Filter::Arrival(a),
			FilterWire::Batch(b) => Filter::Batch(b),
			FilterWire::Label(s) => Filter::Label(s),
			FilterWire::Person(s) => Filter::Person(s),
			FilterWire::Event(s) => Filter::Event(s),
			FilterWire::Text(s) => Filter::Text(s),
			FilterWire::Shelf(s) => Filter::Shelf(s),
			FilterWire::Machine(m) => Filter::Machine(m),
			FilterWire::Counted(c) => Filter::Counted(c),
			FilterWire::Near { seed, threshold } => Filter::Near { seed, threshold },
		}
	}
}
impl<'a> TryFrom<&'a Filter> for FilterWire {
	type Error = &'a serde_json::Value;
	fn try_from(f: &'a Filter) -> Result<Self, Self::Error> {
		Ok(match f {
			Filter::Kind(k) => FilterWire::Kind(k.clone()),
			Filter::DateRange {
				from,
				to,
				within,
				clock,
			} => FilterWire::DateRange {
				from: *from,
				to: *to,
				within: within.clone(),
				clock: clock.clone(),
			},
			Filter::Arrival(a) => FilterWire::Arrival(*a),
			Filter::Batch(b) => FilterWire::Batch(b.clone()),
			Filter::Label(s) => FilterWire::Label(s.clone()),
			Filter::Person(s) => FilterWire::Person(s.clone()),
			Filter::Event(s) => FilterWire::Event(s.clone()),
			Filter::Text(s) => FilterWire::Text(s.clone()),
			Filter::Shelf(s) => FilterWire::Shelf(s.clone()),
			Filter::Machine(m) => FilterWire::Machine(m.clone()),
			Filter::Counted(c) => FilterWire::Counted(*c),
			Filter::Near { seed, threshold } => FilterWire::Near {
				seed: seed.clone(),
				threshold: *threshold,
			},
			// The one that isn't a variant: it goes back as it came.
			Filter::Unknown(raw) => return Err(raw),
		})
	}
}
impl Serialize for Filter {
	fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
		match FilterWire::try_from(self) {
			Ok(wire) => wire.serialize(s),
			Err(raw) => raw.serialize(s),
		}
	}
}
impl<'de> Deserialize<'de> for Filter {
	fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
		/// Known first; anything else is kept whole rather than refused.
		#[derive(Deserialize)]
		#[serde(untagged)]
		enum Wire {
			Known(FilterWire),
			Unknown(serde_json::Value),
		}
		Ok(match Wire::deserialize(d)? {
			Wire::Known(w) => w.into(),
			Wire::Unknown(raw) => Filter::Unknown(raw),
		})
	}
}

/// The box's one sentence for a clause — or a whole membership — it can't
/// read: [`Filter::unreadable`]'s words, in one place so no surface restates
/// them, and the room mirrors them verbatim (`web/apps/kurji/views.js`'s
/// `UNREADABLE_LINE`, pinned by the membership parity corpus).
pub const UNREADABLE_LINE: &str =
	"Part of this view was written by a newer Talebox — I can't read it from here.";

impl Filter {
	/// Whether media can judge this filter alone, off its own facts. The
	/// meaning filters never are — lanli owns meaning, and this is the
	/// line that keeps it that way (`docs/kurji.md`: "the division that
	/// keeps lanli a placard-writer"). A positive list on purpose: a
	/// filter this build can't read must never fall through to lanli.
	pub fn is_local(&self) -> bool {
		matches!(
			self,
			Filter::Kind(_)
				| Filter::DateRange { .. }
				| Filter::Arrival(_)
				| Filter::Batch(_)
				| Filter::Machine(_)
				| Filter::Counted(_)
				| Filter::Unknown(_)
		)
	}

	/// Why this filter can't be answered here, if it can't — the
	/// honest-absent line, one sentence, in the house voice. Two reasons
	/// are left: something in it is spelled in a language this build
	/// doesn't speak — a newer box wrote it — or it names nothing that can
	/// be named: a `machine` whose name has no segment at all (`""`,
	/// `"//"` — the walk drops the empty ones, so `hosts/<name>` is the
	/// whole `hosts/` root, *every* machine's tree, never none, and the
	/// clause is refused rather than answered "everything"). (`Near` used
	/// to be the third; lanli answers it now.)
	///
	/// [`DB::resolve_membership`] checks this **first**, before a single
	/// record is looked at, so an unreadable filter can never read as
	/// "nothing matched".
	pub fn unreadable(&self) -> Option<String> {
		let newer = || Some(UNREADABLE_LINE.to_string());
		if matches!(self.min(), Some(Detent::Unknown(_))) {
			return newer();
		}
		match self {
			Filter::Unknown(_) => newer(),
			Filter::Kind(KindFacet::Unknown(_)) => newer(),
			Filter::Shelf(s) if matches!(&s.name, ShelfFacet::Unknown(_)) => newer(),
			Filter::DateRange { within, clock, .. }
				if matches!(within, Some(Window::Unknown(_)))
					|| matches!(clock, Some(Clock::Unknown(_))) =>
			{
				newer()
			},
			Filter::Machine(name) if name.trim_matches('/').is_empty() => newer(),
			// lanli resolves this one now (`POST /lanli/closest`, and the
			// `near` clause on `/members`). What's left unreadable is a
			// seed *kind* a newer box named — never a `Near` as such.
			Filter::Near {
				seed: Seed::Unknown(_),
				..
			} => newer(),
			_ => None,
		}
	}

	/// The floor under a scored filter, when the person set one. `None`
	/// means today's behaviour, [`Detent::Likely`] — item 8's own
	/// requirement, and what every blob written before detents existed
	/// says.
	pub fn min(&self) -> Option<Detent> {
		match self {
			Filter::Label(s) | Filter::Person(s) | Filter::Event(s) | Filter::Text(s) => {
				s.min.clone()
			},
			Filter::Shelf(s) => s.min.clone(),
			_ => None,
		}
	}

	/// [`Filter::min`] as the number the index is thresholded against.
	/// Never shown to anyone — 0.62 means one thing for a name and another
	/// for a guess, so the three words do the talking and this stays
	/// inside.
	///
	/// **A `Near` has no floor here, and that is not an oversight.** Its
	/// scores are cosines and a detent is a confidence in a judgment: one
	/// float cannot mean both, and `Likely`'s 0.60 over a word seed —
	/// whose whole population lives under 0.34 — would cut every member
	/// and read as an empty corpus rather than a mismatched unit. lanli
	/// already cut the set at the seed's own threshold
	/// (`near::Near::cut`), so nothing is cut twice.
	pub fn floor(&self) -> f32 {
		match self {
			Filter::Near { .. } => 0.0,
			_ => self.min().unwrap_or(Detent::Likely).floor(),
		}
	}

	/// Judges a local filter against one record. Never called with a
	/// meaning filter — [`DB::resolve_membership`] detours those through
	/// lanli before a single record is looked at. `pub(super)` so
	/// `DB::on_the_counter` (defined in the parent `db` module) can route
	/// its Arrival check through the same code the general resolver uses.
	///
	/// `local` carries what the record itself can't answer: the one clock
	/// a rolling window rolls against, and the tree's word on which
	/// machines named these bytes and when they last changed. Built once
	/// per resolve ([`DB::local_facts`]), never once per record.
	pub(super) fn matches_local(&self, media: &Media, local: &Local) -> bool {
		// A filter with a word in it this build can't read is never true —
		// not even by falling back to the half of itself it *can* read. A
		// rolling window whose span is unknown must not quietly become "any
		// date at all"; that is vacuous truth, which is the one thing the
		// forward-compat rule forbids.
		if self.unreadable().is_some() {
			return false;
		}
		match self {
			Filter::Kind(k) => k.matches(media),
			Filter::DateRange {
				from,
				to,
				within,
				clock,
			} => {
				let (from, to) = Window::bounds(*from, *to, within.clone(), local.now);
				// An absent date is an honest "I don't know when this is
				// from", and it is not in any range. What it must never be
				// is *invisible*: the counts door reports it per clock
				// (`undated`) so a person sees what a clock costs before
				// they pick one.
				let Some(ts) = clock.clone().unwrap_or_default().of(media, local) else {
					return false;
				};
				from.is_none_or(|f| ts >= f) && to.is_none_or(|t| ts <= t)
			},
			Filter::Arrival(how) => media.arrival.as_ref().is_some_and(|a| a.how == *how),
			Filter::Batch(b) => media.arrival.as_ref().is_some_and(|a| &a.batch == b),
			Filter::Machine(name) => local.on_machine(name, media.id),
			Filter::Counted(value) => DB::on_the_counter(media) == *value,
			// Never vacuously true. An unreadable filter is caught by
			// `unreadable()` long before this, and a meaning filter never
			// arrives here at all — but "no" is the safe answer either way.
			Filter::Unknown(_)
			| Filter::Label(_)
			| Filter::Person(_)
			| Filter::Event(_)
			| Filter::Text(_)
			| Filter::Shelf(_)
			| Filter::Near { .. } => false,
		}
	}

	/// The one word a tellable filter would put on a record — the word an
	/// `any_of` refusal names back when there is more than one to choose
	/// between ([`drop_plan`]). `None` for everything a told can't say.
	fn told_word(&self) -> Option<&str> {
		match self {
			Filter::Label(v) | Filter::Person(v) | Filter::Event(v) => Some(&v.name),
			Filter::Shelf(s) => s.name.word(),
			_ => None,
		}
	}

	/// Which dimension this filter asks about — what the counts door
	/// scopes a candidate against ("everything but me": the membership
	/// with every filter of the candidate's own type removed). Two filters
	/// share a dimension exactly when tapping one should not shrink the
	/// other's count.
	pub fn dimension(&self) -> &'static str {
		match self {
			Filter::Kind(_) => "kind",
			Filter::DateRange { .. } => DIM_DATE,
			Filter::Arrival(_) => "arrival",
			Filter::Batch(_) => "batch",
			Filter::Label(_) => "label",
			Filter::Person(_) => "person",
			Filter::Event(_) => "event",
			Filter::Text(_) => "text",
			Filter::Shelf(_) => "shelf",
			Filter::Machine(_) => "machine",
			Filter::Counted(_) => "counted",
			Filter::Near { .. } => "near",
			Filter::Unknown(_) => "unknown",
		}
	}

	/// The wire shape lanli's meaning doors read
	/// (`{filters: [{label|person|event|text|shelf: "…", min?}, …]}`,
	/// `slepau/lanli/src/resolve.rs`) — only ever called with a meaning
	/// filter, and deliberately not this enum's own `Filter` serde shape
	/// (`{type, value}`): the two are different wires for different
	/// readers.
	///
	/// The floor rides across as the **number**, and only when the person
	/// set one: lanli's index cuts at its own default otherwise, so a
	/// `maybe` that never reached it would find nothing to loosen. kurji
	/// spells the three detents a person sees and sends what they mean;
	/// the number never reaches a screen, and a filter nobody tuned sends
	/// exactly the wire it always sent.
	///
	/// **A `near` clause carries `threshold` and never `min`.** The
	/// [`Seed`] rides over verbatim — lanli's own `Seed` is adjacently
	/// tagged exactly like this enum's, so there is no mapping to get
	/// wrong — and the cut is lanli's, picked by seed kind when no
	/// `threshold` is named (a word is one token against a fifty-token
	/// recipe and an item is a recipe against a recipe; the two sit a
	/// factor of five apart, both measured). Sending a detent here would
	/// hand a confidence to a distance, and `certain` over a word seed
	/// would answer nothing at all.
	fn meaning_wire(&self) -> serde_json::Value {
		let mut wire = match self {
			Filter::Label(v) => serde_json::json!({ "label": v.name }),
			Filter::Person(v) => serde_json::json!({ "person": v.name }),
			Filter::Event(v) => serde_json::json!({ "event": v.name }),
			Filter::Text(v) => serde_json::json!({ "text": v.name }),
			Filter::Shelf(v) => serde_json::json!({ "shelf": v.name.word() }),
			Filter::Near { seed, threshold } => {
				let mut near = serde_json::json!({ "seed": seed });
				if let Some(t) = threshold {
					near["threshold"] = serde_json::json!(t);
				}
				return serde_json::json!({ "near": near });
			},
			_ => {
				unreachable!("meaning_wire only ever called with a meaning filter")
			},
		};
		if self.min().is_some() {
			wire["min"] = serde_json::json!(self.floor());
		}
		wire
	}
}

/// The `date_range` dimension, named once: the When strip scopes itself
/// by it exactly as a date chip does.
const DIM_DATE: &str = "date_range";

/// The most places one record answers with ([`DB::places_of`]) — the
/// same number `attic::spots` caps its own list at, and plenty for a box
/// per folder. A blob linked a thousand times is a box, not a shape.
const MAX_PLACES: usize = 12;

/// A relative bound on a date range — the half of item 1 that makes a
/// window *roll*. Serialized as the plain word a human can read in a view
/// blob (`{"type":"date_range","value":{"within":"30d"}}`) and parsed to
/// seconds at read time, never at mint time: the moment it is frozen into
/// an absolute `from` it stops being a standing question.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(from = "String", into = "String")]
pub enum Window {
	D7,
	D30,
	D90,
	D365,
	/// A span a newer Talebox knows and this one doesn't — **the word it
	/// was written in**, kept. This build can't resolve with it (its
	/// filter answers honest-absent), and that is no reason to answer with
	/// a *different* word: `K_VIEWS` holds every owner's views in one blob
	/// and every write restates the whole map, so re-spelling an unknown
	/// window as the literal `unknown` used to rewrite every other owner's
	/// question on their behalf.
	Unknown(String),
}
impl Window {
	pub fn secs(self) -> Option<u64> {
		let days: u64 = match self {
			Self::D7 => 7,
			Self::D30 => 30,
			Self::D90 => 90,
			Self::D365 => 365,
			Self::Unknown(_) => return None,
		};
		Some(days * 24 * 60 * 60)
	}

	/// The absolute bounds a date range actually answers with, `now`
	/// resolved once per resolve. A `within` **wins over** `from`/`to`:
	/// the two are the same field asked two ways, and the rolling one is
	/// the one the person last chose.
	fn bounds(
		from: Option<u64>,
		to: Option<u64>,
		within: Option<Window>,
		now: u64,
	) -> (Option<u64>, Option<u64>) {
		match within.and_then(Window::secs) {
			Some(span) => (Some(now.saturating_sub(span)), None),
			None => (from, to),
		}
	}
}
impl From<String> for Window {
	fn from(s: String) -> Self {
		match s.as_str() {
			"7d" => Self::D7,
			"30d" => Self::D30,
			"90d" => Self::D90,
			"365d" => Self::D365,
			// Not one of ours: kept as the word it was written in, never
			// flattened to `"unknown"` on the way back out.
			_ => Self::Unknown(s),
		}
	}
}
impl From<Window> for String {
	fn from(w: Window) -> Self {
		match w {
			Window::D7 => "7d".to_string(),
			Window::D30 => "30d".to_string(),
			Window::D90 => "90d".to_string(),
			Window::D365 => "365d".to_string(),
			// Verbatim: an older box hands the question on, it doesn't
			// rewrite it.
			Window::Unknown(word) => word,
		}
	}
}

/// Which of the record's three clocks a date range means (item 2). They
/// answer different questions and a real corpus disagrees with itself
/// about half the time, so the filter carries the one it asked — there is
/// no ladder inside a filter, because a ladder makes "when do I *not*
/// know?" unanswerable, which is the whole complaint.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
#[serde(from = "String", into = "String")]
pub enum Clock {
	/// [`Media::taken`] — EXIF, a date in the name, a person's word. Often
	/// nothing, and the default because it is what every date range meant
	/// before this field existed.
	#[default]
	Taken,
	/// [`Media::created`] — when this box first wrote the record. Always
	/// there, and never a memory.
	Created,
	/// The tree entry's `mtime` — what the machine said. Nothing for a
	/// hand drop.
	Mtime,
	/// A clock a newer Talebox knows and this one doesn't — **the word it
	/// was written in**, kept (`Window::Unknown`'s rule: an older box
	/// passes the question on, it never re-spells it).
	Unknown(String),
}
impl Clock {
	/// This clock's reading for one record, in seconds since epoch, or
	/// `None` for the honest "I don't know when this is from".
	pub fn of(&self, media: &Media, local: &Local) -> Option<u64> {
		match self {
			Self::Taken => media.taken.filter(|t| t.ts >= 0).map(|t| t.ts as u64),
			Self::Created => Some(media.created),
			Self::Mtime => local.mtime(media.id),
			Self::Unknown(_) => None,
		}
	}
}

impl From<String> for Clock {
	fn from(s: String) -> Self {
		match s.as_str() {
			"taken" => Self::Taken,
			"created" => Self::Created,
			"mtime" => Self::Mtime,
			_ => Self::Unknown(s),
		}
	}
}
impl From<Clock> for String {
	fn from(c: Clock) -> Self {
		match c {
			Clock::Taken => "taken".to_string(),
			Clock::Created => "created".to_string(),
			Clock::Mtime => "mtime".to_string(),
			Clock::Unknown(word) => word,
		}
	}
}

/// How sure the box has to be before a scored filter counts something in
/// (item 8). Three words named by outcome, never the number — 0.62 means
/// one thing for a name a person typed and another for a guess, so a
/// single float across all of them lies. The counts do the talking.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
#[serde(from = "String", into = "String")]
pub enum Detent {
	/// A rule fired, a person said it, or the model was sure.
	Certain,
	/// Today's gate, and the default when a filter names no floor.
	#[default]
	Likely,
	/// Anything the box has any reason to believe.
	Maybe,
	/// A detent a newer Talebox knows and this one doesn't — **the word it
	/// was written in**, kept (`Window::Unknown`'s rule).
	Unknown(String),
}
impl Detent {
	/// The floor, pinned here and nowhere else.
	pub fn floor(self) -> f32 {
		match self {
			Self::Certain => 0.80,
			Self::Likely => 0.60,
			Self::Maybe => 0.01,
			// Unreachable through a resolve — an unknown detent makes its
			// filter unreadable — and a floor nothing clears if it ever is.
			Self::Unknown(_) => f32::INFINITY,
		}
	}
}
impl From<String> for Detent {
	fn from(s: String) -> Self {
		match s.as_str() {
			"certain" => Self::Certain,
			"likely" => Self::Likely,
			"maybe" => Self::Maybe,
			_ => Self::Unknown(s),
		}
	}
}
impl From<Detent> for String {
	fn from(d: Detent) -> Self {
		match d {
			Detent::Certain => "certain".to_string(),
			Detent::Likely => "likely".to_string(),
			Detent::Maybe => "maybe".to_string(),
			Detent::Unknown(word) => word,
		}
	}
}

/// A scored filter's payload: what was asked for, and the floor under it.
///
/// **The wire is the bare word when no floor is set** —
/// `{"type":"label","value":"dog"}`, exactly what every blob written
/// before detents existed says — and grows to
/// `{"type":"label","value":{"name":"dog","min":"maybe"}}` the moment one
/// is. That is the whole of item 8's backward compatibility, and it is
/// why this is a payload rather than a second field on six variants.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Scored<T = String> {
	pub name: T,
	pub min: Option<Detent>,
}
impl<T> From<T> for Scored<T> {
	fn from(name: T) -> Self { Self { name, min: None } }
}
impl From<&str> for Scored {
	fn from(name: &str) -> Self { Self::from(name.to_string()) }
}
impl PartialEq<str> for Scored {
	fn eq(&self, other: &str) -> bool { self.name == other }
}
impl std::fmt::Display for Scored {
	fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
		f.write_str(&self.name)
	}
}
impl<T: Serialize> Serialize for Scored<T> {
	fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
		match &self.min {
			None => self.name.serialize(s),
			Some(min) => {
				let mut o = s.serialize_struct("Scored", 2)?;
				o.serialize_field("name", &self.name)?;
				o.serialize_field("min", &min)?;
				o.end()
			},
		}
	}
}
/// The two shapes, read in order: a bare word first, so a blob from
/// before detents existed never even meets the object form.
#[derive(Deserialize)]
#[serde(untagged)]
enum ScoredWire<T> {
	Bare(T),
	Full {
		name: T,
		#[serde(default)]
		min: Option<Detent>,
	},
}
impl<'de, T: Deserialize<'de>> Deserialize<'de> for Scored<T> {
	fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
		Ok(match ScoredWire::<T>::deserialize(d)? {
			ScoredWire::Bare(name) => Self { name, min: None },
			ScoredWire::Full { name, min } => Self { name, min },
		})
	}
}

/// lanli's shelf, mirrored: the judgment that keeps a view from filling
/// with build output and app data (`docs/lanli.md`'s `Shelf`).
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
#[serde(from = "String", into = "String")]
pub enum ShelfFacet {
	#[default]
	Keep,
	Tuck,
	System,
	/// A shelf a newer Talebox knows and this one doesn't — **the word it
	/// was written in**, kept (`Window::Unknown`'s rule).
	Unknown(String),
}
impl ShelfFacet {
	/// The word lanli answers to, and `None` for one this build can't
	/// read — which is also why an unknown shelf is never *sent* anywhere:
	/// its filter answers [`Filter::unreadable`] first.
	pub fn word(&self) -> Option<&'static str> {
		Some(match self {
			Self::Keep => "keep",
			Self::Tuck => "tuck",
			Self::System => "system",
			Self::Unknown(_) => return None,
		})
	}
}
impl From<String> for ShelfFacet {
	fn from(s: String) -> Self {
		match s.as_str() {
			"keep" => Self::Keep,
			"tuck" => Self::Tuck,
			"system" => Self::System,
			_ => Self::Unknown(s),
		}
	}
}
impl From<ShelfFacet> for String {
	fn from(s: ShelfFacet) -> Self {
		match s {
			// The word it came in as: lanli can't answer it and this box
			// can't resolve with it, but neither may rewrite it.
			ShelfFacet::Unknown(word) => word,
			other => other.word().unwrap_or("unknown").to_string(),
		}
	}
}

/// What a `Near` filter is near: an item, a word, or a whole place
/// (item 10). Adjacently tagged exactly like lanli's own `Seed`, so it
/// re-serializes into a lanli request with no mapping at all.
///
/// **Read by hand, and [`Filter`]'s reason one level down.** serde's own
/// `#[serde(other)]` on an adjacently tagged enum is a hard error for the
/// shape a newer box writes — `{"type":"hologram","value":{"x":1}}`
/// answers *"invalid type: map, expected unit variant `Seed::Unknown`"* —
/// so a `Near` whose seed kind is newer was swallowed **whole** by
/// [`Filter::Unknown`]: lossless on disk, but the view no longer said it
/// was a near question at all (its dimension, its chip, and any ask built
/// from it read `unknown`). [`SeedWire`] carries the kinds this build
/// knows, and [`Seed::Unknown`] keeps the JSON it arrived as — written
/// back out verbatim, so a pass through an older box costs nothing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Seed {
	/// One record — "more like this one".
	Item(MediaId),
	/// A typed word, embedded rather than looked up: a word the corpus
	/// never wrote down is exactly the miss `Near` exists to remove.
	Word(String),
	/// A whole folder, by tree path — "more like what's in here".
	Place(String),
	/// A seed kind a newer Talebox knows and this one doesn't — **the
	/// JSON it arrived as**, kept ([`Shape::Unknown`]'s rule). It rides
	/// back out byte for byte, it is never sent to lanli
	/// ([`meaning_of`]), and it resolves no membership
	/// ([`Filter::unreadable`]).
	Unknown(serde_json::Value),
}
/// [`Seed`]'s wire, for the kinds this build knows — the derive that does
/// the real reading and writing. `Seed::Unknown` has no row here on
/// purpose: it is everything this enum *can't* say.
#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
enum SeedWire {
	Item(MediaId),
	Word(String),
	Place(String),
}
// Both directions are exhaustive matches, so a variant added to one and
// forgotten in the other doesn't compile — `FilterWire`'s own rule.
impl From<SeedWire> for Seed {
	fn from(w: SeedWire) -> Self {
		match w {
			SeedWire::Item(id) => Seed::Item(id),
			SeedWire::Word(word) => Seed::Word(word),
			SeedWire::Place(path) => Seed::Place(path),
		}
	}
}
impl Serialize for Seed {
	fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
		match self {
			Seed::Item(id) => SeedWire::Item(*id).serialize(s),
			Seed::Word(word) => SeedWire::Word(word.clone()).serialize(s),
			Seed::Place(path) => SeedWire::Place(path.clone()).serialize(s),
			// The one that isn't a variant: it goes back as it came.
			Seed::Unknown(raw) => raw.serialize(s),
		}
	}
}
impl<'de> Deserialize<'de> for Seed {
	fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
		/// Known first; anything else — an unknown `type`, or a known one
		/// whose `value` this build can't read — is kept whole rather than
		/// refused.
		#[derive(Deserialize)]
		#[serde(untagged)]
		enum Wire {
			Known(SeedWire),
			Unknown(serde_json::Value),
		}
		Ok(match Wire::deserialize(d)? {
			Wire::Known(w) => w.into(),
			Wire::Unknown(raw) => Seed::Unknown(raw),
		})
	}
}

/// What comes first (item 9). Part of the *question*, not the layout: a
/// mode the person picks and the view remembers, never a side effect of
/// tapping a chip — relevance order and the layout are the same real
/// estate, and a grid that re-sorted itself under a reaching finger is
/// hostile.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
#[serde(from = "String", into = "String")]
pub enum Order {
	#[default]
	Newest,
	/// By how strongly a record answers what was asked. **A different
	/// number from the one that decides membership** (`docs/kurji.md`,
	/// item 11): the gate is min-of-max, the order is a weighted sum, and
	/// only the second one may move the grid. Offered only when there is
	/// something to be close to ([`View::can_order_closest`]); scored by
	/// `POST /lanli/closest` ([`lanli_closest`]) and applied by
	/// [`rank_by_closest`].
	Closest,
	/// An order a newer Talebox knows and this one doesn't — **the word it
	/// was written in**, kept (`Window::Unknown`'s rule). Degrades to
	/// [`Order::Newest`] — an order is a render, so degrading is honest.
	Unknown(String),
}
impl Order {
	/// What this box will actually order by. Same rule as
	/// [`Shape::degraded`]: a presentation spec falls back rather than
	/// refusing.
	pub fn degraded(&self) -> Order {
		match self {
			Self::Unknown(_) => Self::Newest,
			other => other.clone(),
		}
	}
}
impl From<String> for Order {
	fn from(s: String) -> Self {
		match s.as_str() {
			"newest" => Self::Newest,
			"closest" => Self::Closest,
			_ => Self::Unknown(s),
		}
	}
}
impl From<Order> for String {
	fn from(o: Order) -> Self {
		match o {
			Order::Newest => "newest".to_string(),
			Order::Closest => "closest".to_string(),
			Order::Unknown(word) => word,
		}
	}
}

/// What a local filter needs beyond the record's own fields: the one
/// clock a rolling window rolls against, and the tree's word on where the
/// bytes came from.
///
/// **Built once per resolve, never once per record per filter**
/// ([`DB::local_facts`]) — and built empty unless the membership actually
/// asks: a machine set is one range scan under `hosts/<machine>/`, and
/// the mtime map is one walk of the tree's file entries, so neither is
/// something to pay for a view that never mentions them.
#[derive(Default, Debug)]
pub struct Local {
	/// Now, read once. A window that rolls has to roll against one clock,
	/// not one per record.
	pub now: u64,
	/// Per machine the membership named: every record of the asker's the
	/// tree holds under `hosts/<machine>/…`.
	machines: HashMap<String, BTreeSet<MediaId>>,
	/// The newest tree mtime naming each record's bytes, in seconds.
	/// Empty unless a filter asked for the `mtime` clock.
	mtimes: HashMap<MediaId, u64>,
}
impl Local {
	/// A context with nothing but the clock — what a caller judging a
	/// record against a filter that needs no tree (an `Arrival`, a `Kind`)
	/// hands in.
	pub fn now() -> Self {
		Self {
			now: get_secs(),
			..Default::default()
		}
	}
	fn on_machine(&self, machine: &str, id: MediaId) -> bool {
		self
			.machines
			.get(machine)
			.is_some_and(|ids| ids.contains(&id))
	}
	fn mtime(&self, id: MediaId) -> Option<u64> { self.mtimes.get(&id).copied() }
}

/// Presentation, not a place: computed at render, never stored per record
/// and never a directory in the database (`docs/kurji.md`: "Layout is a
/// spec, not a place").
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Layout {
	pub shape: Shape,
	pub name: NameScheme,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Shape {
	Flat,
	ByDate,
	ByPerson,
	ByKind,
	/// `group-by-<label>` — the label named, not the word "label".
	GroupBy(String),
	/// *Where these things live* (item 5) — a box per folder, boxes
	/// inside boxes, loose cells for what's in no folder, one box for the
	/// same folder name on three machines. Same membership, same fence,
	/// both renderers; **nothing server-side renders a shape**, so this is
	/// the wire and the renderers own the rest.
	Tree,
	/// A shape a newer Talebox knows and this one doesn't — **the JSON it
	/// arrived as**, kept: a word, or a tagged object this build can't
	/// even parse. Degrades to [`Shape::Flat`] — a layout is a render, so
	/// degrading is honest and a view never vanishes over one — but the
	/// degrade is for the *render*; the wire goes back out as it came.
	Unknown(serde_json::Value),
}
/// The wire, by hand — a word, the one tagged object, or **verbatim what
/// this build couldn't read**. This is `Window::Unknown`'s rule at the
/// layout, where an unknown isn't always a word: `{"cluster-by":"dog"}`
/// from a newer box must come back out as that object, never as the
/// literal `"unknown"`.
impl Serialize for Shape {
	fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
		match self {
			Shape::Flat => "flat".serialize(s),
			Shape::ByDate => "by-date".serialize(s),
			Shape::ByPerson => "by-person".serialize(s),
			Shape::ByKind => "by-kind".serialize(s),
			Shape::Tree => "tree".serialize(s),
			Shape::GroupBy(label) => {
				#[derive(Serialize)]
				struct Group<'a> {
					#[serde(rename = "group-by")]
					group_by: &'a str,
				}
				Group { group_by: label }.serialize(s)
			},
			Shape::Unknown(raw) => raw.serialize(s),
		}
	}
}
impl Shape {
	/// What this box will actually draw. A shape it can't read is a flat
	/// grid and says so, rather than refusing the view.
	pub fn degraded(&self) -> Shape {
		match self {
			Self::Unknown(_) => Self::Flat,
			other => other.clone(),
		}
	}
}
/// The two wire shapes a layout comes in — a word, or the one tagged
/// object — plus everything else, which the catch-all [`Shape::Unknown`]
/// keeps whole. Serde's own `#[serde(other)]` needs a tagged enum and
/// drops the payload on the way, and this one is neither, so the fallback
/// is spelled out.
#[derive(Deserialize)]
#[serde(untagged)]
enum ShapeWire {
	Word(String),
	Group {
		#[serde(rename = "group-by")]
		group_by: String,
	},
	Other(serde_json::Value),
}
impl<'de> Deserialize<'de> for Shape {
	fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
		Ok(match ShapeWire::deserialize(d)? {
			ShapeWire::Word(w) => match w.as_str() {
				"flat" => Shape::Flat,
				"by-date" => Shape::ByDate,
				"by-person" => Shape::ByPerson,
				"by-kind" => Shape::ByKind,
				"tree" => Shape::Tree,
				_ => Shape::Unknown(serde_json::Value::String(w)),
			},
			ShapeWire::Group { group_by } => Shape::GroupBy(group_by),
			ShapeWire::Other(raw) => Shape::Unknown(raw),
		})
	}
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum NameScheme {
	/// The name the file already carries.
	Given,
	/// Derived from immutable facts (`docs/kurji.md`, "Filenames"): taken
	/// time, extension kept, `_2` on collision — never a caption. Seam 4's
	/// renderers read this; nothing here computes a filename yet.
	Datetime,
}

/// The view's accumulated human words (`docs/kurji.md`, "The fence"),
/// written by [`DB::fence_view`]'s two verbs. One of them changes the
/// answer: `out`, which [`DB::resolve_view`] subtracts from the
/// membership's own result. The other does not — see `in_`'s own doc.
///
/// Both lists hold each id at most once and neither grows past
/// [`FENCE_CAP`] — [`DB::fence_commit`] is the only door that appends,
/// and it holds both rules.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
#[serde(default)]
pub struct Fence {
	/// The record of a drop-in's told: which ids the person dropped into
	/// this view, and therefore what they grew. It is **not** membership
	/// and nothing reads it that way — a view holds exactly what its
	/// question answers, minus `out`, so the drop is in only when its told
	/// made the question true (`crate::views::views_fence` asks once more
	/// after the commit). This list is what `unin` erases, what the
	/// `FENCE_CAP` ceiling counts, and the record the undo toast answers
	/// from.
	#[serde(rename = "in")]
	pub in_: Vec<MediaId>,
	/// Hand-removed — the built-in `none of`, and the only fence part that
	/// changes what a view holds.
	pub out: Vec<MediaId>,
}

/// What lanli answers a meaning ask with, or why it can't — a closure so
/// the crate's own tests can fake the door, and so the real one can be
/// asked *before* any lock is taken: see [`DB::resolve_membership`]'s doc
/// for the contract an implementation must uphold, [`lanli_resolve`] for
/// the real ask, and [`answered`] for the closure that reads it back.
pub type AskLanli<'a> = dyn Fn(&[Filter]) -> Result<BTreeSet<MediaId>, String> + 'a;

/// What lanli said about each meaning filter, asked once, off any lock —
/// **with the score**, since item 8: a placard that was 0.61 sure and a
/// word a person typed used to be the same claim, and the difference is
/// the only thing a person actually wants to tune. [`answered`] applies
/// each filter's own floor and turns it into the [`AskLanli`] the
/// resolvers want.
pub type MeaningAnswers = Vec<(Filter, ScoredSet)>;

/// One meaning filter's members and how strongly each one answers it.
pub type ScoredSet = std::collections::BTreeMap<MediaId, f32>;

/// Every filter a membership carries, all three groups, in order.
pub fn filters_of(membership: &Membership) -> impl Iterator<Item = &Filter> {
	membership
		.all_of
		.iter()
		.chain(&membership.any_of)
		.chain(&membership.none_of)
}

/// Every meaning filter a membership carries, once each, that this build
/// can read — what a door has to have lanli answer before it may resolve
/// the view. [`Filter::unreadable`] is honest-absent's own line: a filter
/// that can't be read is never sent, the positive-list rule
/// [`Filter::is_local`] states, applied to the value-level unknowns
/// `is_local` alone can't catch.
pub fn meaning_of(membership: &Membership) -> Vec<Filter> {
	let mut out: Vec<Filter> = Vec::new();
	for f in filters_of(membership) {
		// A filter this build can't read is honest-absent by itself
		// ([`Filter::unreadable`]) — asking lanli about it would send
		// words neither side can answer, so it is never carried.
		if !f.is_local() && f.unreadable().is_none() && !out.contains(f) {
			out.push(f.clone());
		}
	}
	out
}

/// …plus the one extra ask the honesty line's near-miss band makes
/// ([`DB::view_edge`]): a label/event/person's band is the same word
/// through lanli's weaker `Text` filter, at the widest detent — the band
/// is what a floor already excluded, so carrying the floor into it would
/// answer nothing.
pub fn meaning_of_edge(membership: &Membership) -> Vec<Filter> {
	let mut out = meaning_of(membership);
	for f in membership.all_of.iter().chain(&membership.any_of) {
		if let Filter::Label(s) | Filter::Event(s) | Filter::Person(s) = f {
			let text = Filter::Text(Scored::from(s.name.clone()));
			if !out.contains(&text) {
				out.push(text);
			}
		}
	}
	out
}

/// Pre-fetched answers, read back as the closure [`DB::resolve_view`] and
/// [`DB::view_edge`] ask through. A filter nobody pre-fetched is the
/// honest-absent line (`docs/kurji.md`, "What must not happen"), never a
/// silent empty set that would read as "this view is empty".
///
/// The filter's own [`Filter::floor`] is applied here, on the way out: the
/// index keeps everything it was told, and *the filter* decides how sure
/// the box has to be. No floor named is [`Detent::Likely`] — today's gate,
/// exactly.
pub fn answered(
	answers: &MeaningAnswers,
) -> impl Fn(&[Filter]) -> Result<BTreeSet<MediaId>, String> + '_ {
	move |asked: &[Filter]| {
		let mut out: Option<BTreeSet<MediaId>> = None;
		for f in asked {
			// lanli ANDs a whole request's filters together, so a slice of
			// them intersects here — the resolvers only ever ask one at a
			// time, and this keeps the two shapes honest with each other.
			let floor = f.floor();
			let ids: BTreeSet<MediaId> = answers
				.iter()
				.find(|(seen, _)| seen == f)
				.map(|(_, scores)| {
					scores
						.iter()
						.filter(|(_, score)| **score >= floor)
						.map(|(id, _)| *id)
						.collect()
				})
				.ok_or_else(|| {
					"Meaning filters (label, person, event, text) need lanli, and it didn't \
					 answer."
						.to_string()
				})?;
			out = Some(match out.take() {
				Some(prev) => prev.intersection(&ids).copied().collect(),
				None => ids,
			});
		}
		Ok(out.unwrap_or_default())
	}
}

/// The `auth` cookie off a request's raw headers — the asker's own token,
/// forwarded verbatim so lanli answers scoped to them
/// (`docs/kurji.md`: "Scoped to the asker's token, like `/search` and
/// `/about`"). `UserClaims` doesn't carry the raw token back out, so this
/// reads the header directly — same shape as `tavla::config::auth_cookie`.
pub fn auth_cookie(headers: &axum::http::HeaderMap) -> Option<String> {
	headers
		.get(axum::http::header::COOKIE)?
		.to_str()
		.ok()?
		.split(';')
		.filter_map(|kv| kv.trim().split_once('='))
		.find(|(k, _)| *k == "auth")
		.map(|(_, v)| v.to_string())
}

/// Where lanli listens, kurji's own copy of the cross-service discovery
/// rule (`progra::anchor::kurji_url`, `tavla::config::lanli_url`):
/// `KURJI_LANLI_URL`/`LANLI_URL`, else `KURJI_LANLI_SOCKET`/`LANLI_SOCKET`
/// dressed as a loopback URL. `None` means this box has no lanli — the
/// honest-absent line, same as a lanli that's merely down.
fn lanli_url() -> Option<String> {
	common::conf::Conf::var(crate::serve::SERVICE, "LANLI_URL").or_else(|| {
		common::conf::Conf::var(crate::serve::SERVICE, "LANLI_SOCKET")
			.map(|v| format!("http://{}", v.replace("0.0.0.0", "127.0.0.1")))
	})
}

lazy_static! {
	/// One client for the process — connection reuse, and one place the
	/// timeout lives. A librarian that doesn't answer inside it is the
	/// honest-absent line ([`DB::resolve_membership`]'s `Err`), never a
	/// door that holds a browser open.
	static ref LANLI: reqwest::Client = reqwest::Client::builder()
		.timeout(std::time::Duration::from_secs(20))
		.build()
		.unwrap_or_default();
}

/// The sentence a box with no librarian answers a meaning ask with.
const NO_LANLI: &str = "Meaning filters (label, person, event, text) need lanli, and \
                        this box has none configured.";

#[cfg(test)]
thread_local! {
	/// The librarian **this thread** is pretending to have — the one seam
	/// a test can answer a meaning filter through, read by both doors
	/// below ([`lanli_resolve`] for the REST half, [`lanli_resolve_now`]
	/// for the socket's).
	///
	/// Faking a librarian any other way means a real listener plus
	/// `KURJI_LANLI_URL`, and that is process-global state in a binary
	/// whose other tests are asserting this box has *no* librarian
	/// (`socket::tests::a_view_needing_a_down_lanli_answers_honestly_incomplete`,
	/// `views::tests::views_get_members_are_honestly_absent_when_meaning_cant_resolve`)
	/// — one `set_var` and they start passing against somebody else's
	/// fake. A thread-local can't reach them: it is set on the test's own
	/// thread, read on that same thread by both entry points, and gone
	/// when the guard drops.
	///
	/// It stands in at the *transport* and nowhere else, so everything
	/// under it stays real: [`answered`]'s floors, the owner's own corpus,
	/// the fence, the page.
	static FAKE_LANLI: std::cell::RefCell<Option<MeaningAnswers>> =
		const { std::cell::RefCell::new(None) };
}

/// Answers every meaning ask on this thread with `answers` until the
/// guard drops. Membership only — `closest`'s rank ([`lanli_closest`])
/// still wants a real librarian.
#[cfg(test)]
pub(crate) fn fake_lanli(answers: MeaningAnswers) -> FakeLanli {
	FAKE_LANLI.with(|f| *f.borrow_mut() = Some(answers));
	FakeLanli
}

/// [`fake_lanli`]'s guard: the pretence lasts exactly as long as this
/// does, so a test can't leak a librarian into the one that runs after it
/// on the same thread.
#[cfg(test)]
pub(crate) struct FakeLanli;
#[cfg(test)]
impl Drop for FakeLanli {
	fn drop(&mut self) { FAKE_LANLI.with(|f| *f.borrow_mut() = None); }
}

/// What the fake would say, if this thread has one. A filter it holds no
/// answer for is left out, so [`answered`] still draws the honest-absent
/// line over it rather than reading it as an empty set.
#[cfg(test)]
fn faked_lanli() -> Option<MeaningAnswers> { FAKE_LANLI.with(|f| f.borrow().clone()) }

/// The real ask: **one** `POST {lanli}/members {filters: […]} → {sets:
/// [[[id, score], …], …]}` — one scored set per requested filter, in
/// request order, never merged. One request for a whole membership, and
/// the engine the counts door needs (`docs/kurji.md`, item 6).
///
/// Falls back to the older `POST /resolve`, asked once per distinct
/// filter, when a box's lanli doesn't have `/members` yet. That door
/// answers a plain id list at its own fixed 0.6 gate, so a filter naming
/// an explicit floor is **honestly absent** there rather than quietly
/// answered at the wrong one — the difference between a guess a person
/// tuned and a number nobody can see is the whole of item 8.
///
/// **Asked before the DB lock is taken, and `async` on purpose.** This
/// used to be a `reqwest::blocking` client called from inside axum's own
/// async handlers, underneath a held `db.read()`: in a debug build that
/// panics the moment the box actually has a lanli to reach ("cannot drop
/// a runtime in a context where blocking is not allowed"), in a release
/// build it blocks a runtime worker with the DB lock in hand — so the
/// meaning half of views was dead exactly when a librarian existed, and
/// looked healthy only because no shipped config named one.
///
/// `token` is the asker's own `auth` cookie ([`auth_cookie`]) — an empty
/// one still asks (a public/logged-out caller has views of their own to
/// resolve against, same as any door), lanli's own auth decides the rest.
pub async fn lanli_resolve(
	token: &str,
	filters: &[Filter],
) -> Result<MeaningAnswers, String> {
	if filters.is_empty() {
		return Ok(Vec::new());
	}
	// A librarian this thread is pretending to have ([`fake_lanli`]),
	// answered before the URL is even looked up.
	#[cfg(test)]
	if let Some(answers) = faked_lanli() {
		return Ok(answers);
	}
	let Some(base) = lanli_url() else {
		return Err(NO_LANLI.into());
	};
	// Distinct, in order: a filter repeated across groups costs one ask.
	let mut wanted: Vec<&Filter> = Vec::new();
	for f in filters {
		if !wanted.contains(&f) {
			wanted.push(f);
		}
	}
	match lanli_members(&base, token, &wanted).await {
		Ok(answers) => return Ok(answers),
		// A transport failure is honestly absent — only a door that isn't
		// there falls back to the older one.
		Err(MembersMiss::Down(why)) => return Err(why),
		Err(MembersMiss::Absent) => {},
	}
	let mut answers: MeaningAnswers = Vec::new();
	for f in wanted {
		// The old door answers a plain id list at its own fixed gate, so a
		// floor that isn't that gate can't be honoured there — and a floor
		// answered at the wrong number is worse than an honest "I can't".
		if f.min().is_some_and(|d| d != Detent::Likely) {
			return Err(
				"This box's librarian can't tell me how sure it is yet, so I can't answer \
				 *how sure*."
					.into(),
			);
		}
		// A lanli old enough to have no `/members` has no `near` either —
		// and it would read the clause's other keys, find none, and answer
		// an empty set. That reads as "nothing is like this", which is a
		// lie about a door that was never asked.
		if matches!(f, Filter::Near { .. }) {
			return Err(
				"This box's librarian doesn't do \"like this\" yet, so I can't answer it.".into(),
			);
		}
		let body = serde_json::json!({ "filters": [f.meaning_wire()] });
		let res = LANLI
			.post(format!("{base}/resolve"))
			.header(reqwest::header::COOKIE, format!("auth={token}"))
			.header("x-real-ip", "127.0.0.1")
			.json(&body)
			.send()
			.await
			.map_err(|e| format!("lanli didn't answer: {e}"))?;
		if !res.status().is_success() {
			return Err(format!("lanli said no: {}", res.status()));
		}
		let value: serde_json::Value = res.json().await.map_err(|e| format!("lanli: {e}"))?;
		answers.push((
			f.clone(),
			value["ids"]
				.as_array()
				.into_iter()
				.flatten()
				.filter_map(|v| v.as_str())
				.filter_map(|s| MediaId::from_quint(s).ok())
				// `/resolve` is the pre-scores door: everything it hands
				// back cleared its own 0.6 gate and nothing else is
				// knowable, so that is exactly the score claimed.
				.map(|id| (id, Detent::Likely.floor()))
				.collect(),
		));
	}
	Ok(answers)
}

/// Why `/members` didn't answer: it isn't there (an older lanli — try the
/// door that is), or the librarian is down (honestly absent, and no
/// second ask will change that).
enum MembersMiss {
	Absent,
	Down(String),
}

/// `POST {lanli}/members` itself — one request, one scored set per
/// filter, in request order (`CONTRACT-strips.md` §6a).
async fn lanli_members(
	base: &str,
	token: &str,
	filters: &[&Filter],
) -> Result<MeaningAnswers, MembersMiss> {
	let body = serde_json::json!({
		"filters": filters.iter().map(|f| f.meaning_wire()).collect::<Vec<_>>(),
	});
	let res = LANLI
		.post(format!("{base}/members"))
		.header(reqwest::header::COOKIE, format!("auth={token}"))
		.header("x-real-ip", "127.0.0.1")
		.json(&body)
		.send()
		.await
		.map_err(|e| MembersMiss::Down(format!("lanli didn't answer: {e}")))?;
	let status = res.status();
	if status == reqwest::StatusCode::NOT_FOUND
		|| status == reqwest::StatusCode::METHOD_NOT_ALLOWED
	{
		return Err(MembersMiss::Absent);
	}
	if !status.is_success() {
		return Err(MembersMiss::Down(format!("lanli said no: {status}")));
	}
	let value: serde_json::Value = res
		.json()
		.await
		.map_err(|e| MembersMiss::Down(format!("lanli: {e}")))?;
	let sets = value["sets"]
		.as_array()
		.ok_or(MembersMiss::Absent)?
		.to_owned();
	if sets.len() != filters.len() {
		return Err(MembersMiss::Down(
			"lanli answered a different number of sets than I asked about.".into(),
		));
	}
	Ok(
		filters
			.iter()
			.zip(sets)
			.map(|(f, set)| {
				let scores: ScoredSet = set
					.as_array()
					.into_iter()
					.flatten()
					.filter_map(|pair| {
						let id = MediaId::from_quint(pair.get(0)?.as_str()?).ok()?;
						Some((id, pair.get(1)?.as_f64()? as f32))
					})
					.collect();
				((*f).clone(), scores)
			})
			.collect(),
	)
}

/// **The order, never the gate** (`docs/kurji.md`, item 11):
/// `POST {lanli}/closest {filters: […]} → {closest: [[id, score], …]}`,
/// strongest first — one score per record, the weighted mean across every
/// clause of the question, at the widest detent.
///
/// A different number from the one that decided membership, computed by a
/// different reducer over the same inputs, and **only this one may move
/// the grid**. It is a *union rank*: lanli answers about records this
/// view never held and says nothing about ones it does, so the caller
/// intersects with its own membership and keeps its own tie-break for the
/// rest ([`rank_by_closest`]). An `Err` is an order that couldn't be had,
/// which degrades to newest — an order is a render, and a render falls
/// back rather than refusing (`Order::degraded`).
pub async fn lanli_closest(
	token: &str,
	filters: &[Filter],
) -> Result<HashMap<MediaId, f32>, String> {
	if filters.is_empty() {
		return Ok(HashMap::new());
	}
	let Some(base) = lanli_url() else {
		return Err(NO_LANLI.into());
	};
	let body = serde_json::json!({
		"filters": filters.iter().map(|f| f.meaning_wire()).collect::<Vec<_>>(),
	});
	let res = LANLI
		.post(format!("{base}/closest"))
		.header(reqwest::header::COOKIE, format!("auth={token}"))
		.header("x-real-ip", "127.0.0.1")
		.json(&body)
		.send()
		.await
		.map_err(|e| format!("lanli didn't answer: {e}"))?;
	if !res.status().is_success() {
		return Err(format!("lanli said no: {}", res.status()));
	}
	let value: serde_json::Value = res.json().await.map_err(|e| format!("lanli: {e}"))?;
	Ok(
		value["closest"]
			.as_array()
			.into_iter()
			.flatten()
			.filter_map(|pair| {
				let id = MediaId::from_quint(pair.get(0)?.as_str()?).ok()?;
				Some((id, pair.get(1)?.as_f64()? as f32))
			})
			.collect(),
	)
}

/// A lanli ask for a caller that has no `.await` to spend: the socket's
/// dispatch is a plain `Fn` (`common::socket::handle_socket`'s handler),
/// so its one ask has to be waited for right here. On a multi-thread
/// runtime that's `block_in_place` — tokio hands this worker's other
/// tasks to a sibling for the duration; anywhere else, a thread of its
/// own with a runtime of its own. Either way the ask happens *before* the
/// DB lock is taken, never underneath it.
fn ask_now<T: Send>(
	fut: impl Future<Output = Result<T, String>> + Send,
) -> Result<T, String> {
	use tokio::runtime::{Handle, RuntimeFlavor};
	match Handle::try_current() {
		Ok(h) if matches!(h.runtime_flavor(), RuntimeFlavor::MultiThread) => {
			tokio::task::block_in_place(|| h.block_on(fut))
		},
		_ => std::thread::scope(|s| {
			s.spawn(|| {
				tokio::runtime::Builder::new_current_thread()
					.enable_all()
					.build()
					.map_err(|e| format!("lanli couldn't be asked: {e}"))?
					.block_on(fut)
			})
			.join()
			.map_err(|_| "lanli couldn't be asked.".to_string())?
		}),
	}
}

/// [`lanli_resolve`], waited for ([`ask_now`]).
pub fn lanli_resolve_now(
	token: &str,
	filters: &[Filter],
) -> Result<MeaningAnswers, String> {
	if filters.is_empty() {
		return Ok(Vec::new());
	}
	// Asked *here*, on the caller's own thread: [`ask_now`] runs the
	// future on a thread of its own wherever there is no multi-thread
	// runtime to lend, and a thread-local doesn't travel.
	#[cfg(test)]
	if let Some(answers) = faked_lanli() {
		return Ok(answers);
	}
	ask_now(lanli_resolve(token, filters))
}

/// [`lanli_closest`], waited for ([`ask_now`]) — the socket's page is
/// where an order actually lands.
pub fn lanli_closest_now(
	token: &str,
	filters: &[Filter],
) -> Result<HashMap<MediaId, f32>, String> {
	if filters.is_empty() {
		return Ok(HashMap::new());
	}
	ask_now(lanli_closest(token, filters))
}

/// What a page is **actually** ordered in, what to rank it by, and — when
/// that isn't what was asked for — why.
///
/// `Newest` is the default and the fallback (`docs/kurji.md`, item 9),
/// and the rule that matters is that a fallback is never silent. Three
/// answers, and only one of them is a failure:
///
/// - the person asked for newest, or asked for closest with nothing to be
///   close to ([`View::can_order_closest`] already folded that to
///   newest) — newest, no reason, nothing happened;
/// - closest, and lanli ranked something — closest;
/// - closest, and lanli ranked **nothing**: an empty rank moves no
///   record, so the page is newest and says newest. Not a failure — the
///   librarian answered, it just had nothing to say;
/// - closest, and lanli **couldn't be asked** — newest, *with the
///   reason*. A page that claims an order it didn't apply is a page that
///   lies, and one that falls back with nothing said is one nobody can
///   act on. The membership is untouched either way: an order is a
///   render and a render falls back, while a question does not.
pub fn ordered_page(
	asked: Order,
	ranked: Result<HashMap<MediaId, f32>, String>,
) -> (Order, HashMap<MediaId, f32>, Option<String>) {
	match (asked, ranked) {
		(Order::Closest, Ok(r)) if !r.is_empty() => (Order::Closest, r, None),
		(Order::Closest, Err(why)) => (Order::Newest, HashMap::new(), Some(why)),
		_ => (Order::Newest, HashMap::new(), None),
	}
}

/// [`Order::Closest`], applied — and item 11's binding rule in one
/// place: **a union rank, never a gate.**
///
/// `items` is the membership, already decided and already in the
/// caller's own order (newest first). Nothing joins it and nothing
/// leaves it here: a score for a record this view doesn't hold is
/// dropped on the floor, and a member lanli says nothing about is
/// **unranked, not last** — it keeps the order it came in with, because
/// the sort is stable and an unscored record sorts as a tie with every
/// other one. Changing the order must never change the answer to the
/// question; that is the whole of item 11's first warning.
pub fn rank_by_closest(
	items: &mut [LockedAtomic<Media>],
	ranked: &HashMap<MediaId, f32>,
) {
	if ranked.is_empty() {
		return;
	}
	items.sort_by_cached_key(|m| {
		let score = ranked.get(&m.rlock().id).copied().unwrap_or(0.0).max(0.0);
		// `f32` has no `Ord`, and these are cosines: six decimals is far
		// past anything that separates two records.
		std::cmp::Reverse((score * 1_000_000.0) as i64)
	});
}

/// One sentence a drop-in has to say, and the structured hints lanli
/// files it under. The hints are what make `docs/kurji.md`'s "a label is
/// **always invertible**" true: `POST /lanli/correct` only ever pulls a
/// label out of a sentence when a model is configured, so a box with no
/// model would keep the words and silently lose the word that made the
/// drop true — the view would hold its member by fence alone and nothing
/// else in the house would ever agree.
///
/// The same rule holds for a person, an event and a shelf, and for the
/// same reason: the words "Rosa is in this one." are not something
/// `POST /lanli/resolve {person: "Rosa"}` can ever find again, and a
/// shelf's own reader reads told rows' `shelf` field, never labels.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Told {
	pub text: String,
	/// Sent as `label` to `POST /lanli/correct`, where it is what
	/// `POST /lanli/resolve {label}` looks the record back up by.
	pub label: Option<String>,
	/// Sent as `person`, and read back by `POST /lanli/resolve {person}`.
	pub person: Option<String>,
	/// Sent as `event`, and read back by `POST /lanli/resolve {event}`.
	pub event: Option<String>,
	/// Sent as `shelf`, and read back by `POST /lanli/resolve {shelf}`
	/// (lanli's `CorrectBody` has carried the field all along; kurji used
	/// to send a shelf as a `label` instead, which no shelf reader reads).
	pub shelf: Option<String>,
}

/// A drop-in's told, written *as the person* — never kurji's own service
/// identity (`docs/kurji.md`'s write-semantics table). A closure, like
/// [`AskLanli`], so the crate's own tests can fake the door: `b3s` are
/// the hashes the told is about, and the [`Told`] is the sentence in the
/// house voice ([`invert_filter`] composes it).
pub type TellLanli<'a> = dyn Fn(&[String], &Told) -> Result<(), String> + 'a;

/// The real door: `POST {lanli}/correct {b3s, text, label?, person?,
/// event?, shelf?} → the row` — this side only cares that it landed, not
/// what lanli read out of it (`docs/lanli.md`: lanli holds no pen; the
/// sentence itself is the whole ask). The four structured fields are
/// the part that survives a box with no model: a field is sent only when
/// the filter named it, never as `null`. Async, and called with no lock
/// held, for [`lanli_resolve`]'s reasons exactly.
///
/// Answers the told's **id**, out of the row lanli hands back — the one
/// thing that makes a told take-back-able ([`lanli_unsay`]). `Ok(None)`
/// is the honest middle: the word landed, but this lanli didn't name it,
/// so nothing here can ever take it back again.
pub async fn lanli_say(
	token: &str,
	b3s: &[String],
	told: &Told,
) -> Result<Option<String>, String> {
	let Some(base) = lanli_url() else {
		return Err("Telling it needs lanli, and this box has none configured.".into());
	};
	let body = correct_body(b3s, told);
	let res = LANLI
		.post(format!("{base}/correct"))
		.header(reqwest::header::COOKIE, format!("auth={token}"))
		.header("x-real-ip", "127.0.0.1")
		.json(&body)
		.send()
		.await
		.map_err(|e| format!("lanli didn't answer: {e}"))?;
	if !res.status().is_success() {
		return Err(format!("lanli said no: {}", res.status()));
	}
	let row: serde_json::Value = res.json().await.unwrap_or_default();
	Ok(
		row
			.get("id")
			.and_then(|id| id.as_str())
			.map(|id| id.to_string()),
	)
}

/// [`lanli_say`]'s inverse: `DELETE {lanli}/told/{id}` — the author's own
/// take-back door (`slepau/lanli/src/ends.rs`'s `told_delete`), reached
/// with the person's own token because the told was written in the
/// person's own voice and nobody else may pull it.
///
/// Why kurji ever needs it: a drop-in's told is said over the wire with
/// **no lock held**, and the commit that follows can still refuse (the
/// view moved, [`View::edits`]). A refusal that left the sentence
/// standing would have put words in someone's mouth for a membership
/// that never happened — so the flow takes them back. Async, and called
/// with no lock held, for [`lanli_say`]'s reasons exactly.
pub async fn lanli_unsay(token: &str, told_id: &str) -> Result<(), String> {
	let Some(base) = lanli_url() else {
		return Err("Taking it back needs lanli, and this box has none configured.".into());
	};
	let res = LANLI
		.delete(format!("{base}/told/{told_id}"))
		.header(reqwest::header::COOKIE, format!("auth={token}"))
		.header("x-real-ip", "127.0.0.1")
		.send()
		.await
		.map_err(|e| format!("lanli didn't answer: {e}"))?;
	if !res.status().is_success() {
		return Err(format!("lanli said no: {}", res.status()));
	}
	Ok(())
}

/// [`lanli_say`]'s wire, alone, so it can be read without a lanli to
/// answer: `{b3s, text}` always, plus whichever of `label` / `person` /
/// `event` / `shelf` the filter named — a field absent means "not part of
/// this told", which is not the same thing as `null`.
fn correct_body(b3s: &[String], told: &Told) -> serde_json::Value {
	let mut body = serde_json::json!({ "b3s": b3s, "text": told.text });
	for (field, value) in [
		("label", &told.label),
		("person", &told.person),
		("event", &told.event),
		("shelf", &told.shelf),
	] {
		if let Some(value) = value {
			body[field] = serde_json::json!(value);
		}
	}
	body
}

/// One filter's answer to "can a drop-in make this true?" — the
/// write-semantics table (`docs/kurji.md`, folded 2026-09-08), read one
/// filter at a time.
enum Invert {
	/// Already true for this record — nothing to tell.
	True,
	/// A told, in the house voice, that would make it true.
	Told(Told),
	/// Can't — the sentence names the door that works.
	Refuse(String),
}

/// A date band's own "one confidence band out", both for a drop-in's
/// leniency check and the honesty line's near-miss band: real days past
/// either bound. `docs/kurji.md`'s "Honesty" section names the rule; a
/// week is generous enough to catch a timezone-off EXIF stamp without
/// pulling in a whole different trip.
const NEAR_DATE_BAND_SECS: u64 = 7 * 24 * 60 * 60;

/// [`Invert`] for one filter against one record — the write-semantics
/// table, verbatim: kind/arrival/batch/machine are facts a told can't
/// rewrite; a date range needs a real date; label/event/person/shelf are
/// judgments and therefore tellable; free text never is (a search hit
/// isn't a sentence anyone said), and neither is a vector derived from
/// bytes the box was given.
///
/// **Every refusal names the door that works** — never "unsupported
/// filter". `local` is the same per-resolve context the membership scan
/// uses, so a machine or an `mtime` clock is answered off the tree here
/// too and not guessed.
fn invert_filter(filter: &Filter, media: &Media, local: &Local) -> Invert {
	if let Some(why) = filter.unreadable() {
		return Invert::Refuse(why);
	}
	match filter {
		Filter::Kind(k) => {
			if k.matches(media) {
				Invert::True
			} else {
				Invert::Refuse(format!(
					"That's {} and this view is {}. It'll stay where you put it.",
					KindFacet::of(media).singular(),
					k.word()
				))
			}
		},
		Filter::DateRange { clock, .. } => {
			if filter.matches_local(media, local) {
				Invert::True
			} else {
				Invert::Refuse(match clock.clone().unwrap_or_default() {
					// The two facts a person can't hand a file: when the
					// machine last wrote it, and when this box first saw it.
					// Both name the clock that *is* tellable.
					Clock::Mtime => "That's when your machine last wrote it; I can't \
					                 rewrite that. Ask by taken date and a date lands."
						.into(),
					Clock::Created => "That's when this box first saw it, and I can't \
					                   rewrite that. Ask by taken date and a date lands."
						.into(),
					_ => "I don't know when this is from. Give it a date and it lands.".to_string(),
				})
			}
		},
		Filter::Arrival(how) => {
			if media.arrival.as_ref().is_some_and(|a| a.how == *how) {
				Invert::True
			} else {
				Invert::Refuse("That's how it arrived; I can't rewrite that.".into())
			}
		},
		Filter::Batch(b) => {
			if media.arrival.as_ref().is_some_and(|a| &a.batch == b) {
				Invert::True
			} else {
				Invert::Refuse("That's how it arrived; I can't rewrite that.".into())
			}
		},
		Filter::Machine(name) => {
			if local.on_machine(name, media.id) {
				Invert::True
			} else {
				Invert::Refuse(format!(
					"That didn't come from {name}, and I can't rewrite where it came from. \
					 Copy it there and it'll show up."
				))
			}
		},
		// Which side of the counter a record sits on is the hand's own
		// verb (`DB::put_on_the_counter`, the PATCH `counted` flip) — a
		// drop here would be that verb wearing a costume, so the refusal
		// names the real door instead.
		Filter::Counted(want) => {
			if DB::on_the_counter(media) == *want {
				Invert::True
			} else if *want {
				Invert::Refuse(
					"That's in the attic. Put it on the counter and it'll show up here.".into(),
				)
			} else if media
				.arrival
				.as_ref()
				.is_some_and(|a| a.how == Arrived::Drop)
			{
				// A drop sits on the counter by arrival, and arrival can't
				// be rewritten.
				Invert::Refuse("You added that by hand, so it stays on the counter.".into())
			} else {
				Invert::Refuse(
					"That's on the counter. Take it off and it'll show up here.".into(),
				)
			}
		},
		Filter::Label(s) => Invert::Told(Told {
			text: format!("This wears the {} label.", s.name),
			label: Some(s.name.clone()),
			..Default::default()
		}),
		Filter::Event(s) => Invert::Told(Told {
			text: format!("This belongs to the {} event.", s.name),
			event: Some(s.name.clone()),
			..Default::default()
		}),
		Filter::Person(s) => Invert::Told(Told {
			text: format!("{} is in this one.", s.name),
			person: Some(s.name.clone()),
			..Default::default()
		}),
		// A shelf is a judgment, so it is tellable — the sentence is the
		// whole ask, and lanli's shelf reader files the shelf out of the
		// structured `shelf` field it has always accepted. A label would
		// not do: the shelf resolution reads told rows' `shelf`, and a
		// shelf sent as a label is a drop nothing else in the house ever
		// agrees with.
		Filter::Shelf(s) => match s.name.word() {
			Some(shelf) => Invert::Told(Told {
				text: format!("This belongs on the {shelf} shelf."),
				shelf: Some(shelf.to_string()),
				..Default::default()
			}),
			None => Invert::Refuse(UNREADABLE_LINE.into()),
		},
		Filter::Text(q) => Invert::Refuse(format!(
			"I can't put words in it. Want to tag it {} instead?",
			q.name
		)),
		// A vector is derived from the bytes the box was given, like a
		// thumbnail — there is nothing a person could truthfully say that
		// would move it.
		Filter::Near { .. } => Invert::Refuse(
			"I can't put something *near* a thing. Tell me a label or an event and I'll \
			 find it that way."
				.into(),
		),
		// Caught by `unreadable()` above; here so the match stays total.
		Filter::Unknown(_) => Invert::Refuse(UNREADABLE_LINE.into()),
	}
}

/// "dog", "dog or cat", "dog, cat or bird" — how a refusal reads a list
/// of words back to a person.
fn or_list(words: &[&str]) -> String {
	match words {
		[] => String::new(),
		[one] => (*one).to_string(),
		[rest @ .., last] => format!("{} or {last}", rest.join(", ")),
	}
}

/// What a drop into `membership` needs, for one record: every told to
/// write, in order — or the first refusal a filter that can't be inverted
/// hands back. A membership with nothing set at all (the library's blank
/// question) or folders-only (`research/`'s shape, `docs/kurji.md`)
/// needs no told either way: the first matches everything already, and
/// the second can only be entered by a real `mv`, which this door isn't.
///
/// `any_of` is the one group with a choice in it, and this door never
/// makes that choice: a filter the record already satisfies wins
/// wherever it sits in the group, a lone tellable filter lands like it
/// would in `all of`, and two or more tellable ones refuse by name
/// ("Which is it — dog or cat?").
fn drop_plan(
	membership: &Membership,
	media: &Media,
	local: &Local,
) -> Result<Vec<Told>, String> {
	let groups_empty = membership.all_of.is_empty()
		&& membership.any_of.is_empty()
		&& membership.none_of.is_empty();
	if groups_empty {
		if membership.folders.is_empty() {
			return Ok(Vec::new());
		}
		return Err(
			"That's a real folder — move the file into it and it'll show up here.".into(),
		);
	}

	let mut tolds = Vec::new();
	for f in &membership.all_of {
		match invert_filter(f, media, local) {
			Invert::True => {},
			Invert::Told(t) => tolds.push(t),
			Invert::Refuse(why) => return Err(why),
		}
	}
	if !membership.any_of.is_empty() {
		// The whole group is read before anything is decided: an `any_of`
		// is the person's own "either of these", so the door may never
		// pick which — not by position, not by luck of the ordering.
		let mut already_true = false;
		let mut tellable: Vec<(&Filter, Told)> = Vec::new();
		let mut last_refuse = String::new();
		for f in &membership.any_of {
			match invert_filter(f, media, local) {
				Invert::True => already_true = true,
				Invert::Told(t) => tellable.push((f, t)),
				Invert::Refuse(why) => last_refuse = why,
			}
		}
		if !already_true {
			match tellable.len() {
				// Nothing in the group can be made true by a told.
				0 => return Err(last_refuse),
				// One tellable filter is not a choice — it lands, exactly
				// as the same filter in `all of` would.
				1 => tolds.push(tellable.pop().unwrap().1),
				// Two or more, and only the person knows which. Naming
				// them back is the whole refusal: it's a question with an
				// answer, not a wall.
				_ => {
					let words: Vec<&str> =
						tellable.iter().filter_map(|(f, _)| f.told_word()).collect();
					return Err(format!(
						"Which is it — {}? Tag it and it lands.",
						or_list(&words)
					));
				},
			}
		}
	}
	// A crisp `none_of` the record already trips can't be inverted by a
	// positive told either — only local facts are checked here; a meaning
	// `none_of` would need a negative told this door doesn't build yet.
	for f in &membership.none_of {
		if f.is_local() && f.matches_local(media, local) {
			return Err(match f {
				Filter::Kind(k) => format!(
					"That's {} and this view excludes {}. It'll stay where you put it.",
					KindFacet::of(media).singular(),
					k.word()
				),
				_ => "This view rules that out; dragging it in won't change that.".into(),
			});
		}
	}
	Ok(tolds)
}

/// One refused id, and the one sentence naming the door that works.
#[derive(Serialize, Debug, Clone, PartialEq, Eq)]
pub struct Refusal {
	pub id: MediaId,
	pub why: String,
}

/// One drop-in's plan: which record, its hash, and every told that has to
/// land before it may join the fence. [`DB::fence_plan`] decides it under
/// a read lock; the caller says the tolds with **no** lock held, then
/// [`DB::fence_commit`] takes the write lock.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DropIn {
	pub id: MediaId,
	/// The record's blake3, hex — empty exactly when `tolds` is, because
	/// a membership nothing has to be told about needs no hash either.
	pub b3: String,
	pub tolds: Vec<Told>,
}

impl DropIn {
	/// Says every told this drop needs, answering the first refusal — the
	/// synchronous composition [`DB::fence_view`] uses; the async door
	/// awaits [`lanli_say`] over the same list.
	pub fn say(&self, tell: &TellLanli) -> Option<String> {
		let b3s = [self.b3.clone()];
		self.tolds.iter().find_map(|told| tell(&b3s, told).err())
	}
}

/// One `POST .../fence`'s drop-in half: which ids **the view holds** and
/// why the rest didn't — never a silent no-op, and one id's refusal never
/// blocks another's success. An id whose told is said and whose fence
/// entry is written, but whose question still leaves it out, is not
/// `added`: it answers in `refused` with [`ON_RECORD_NOT_HELD`].
#[derive(Default, Serialize, Debug, PartialEq)]
pub struct FenceInResult {
	pub added: Vec<MediaId>,
	pub refused: Vec<Refusal>,
}

/// How many ids one side of one view's fence may hold. The fence is a
/// person's hand-corrections to a question, not a place to keep a list:
/// a view that needs more than this many exceptions is a view whose
/// question is wrong, and an uncapped vector here is a savefile that
/// grows forever off a loop nobody is watching. Both sides are capped
/// separately, and the refusal names the way out.
pub const FENCE_CAP: usize = 4096;

/// What a fence commit says when a plan that carried additions was
/// committed against a view that moved under it — one sentence, and the
/// only thing the person has to do about it is the thing they were
/// already doing. The erasing verbs are exempt: taking something back is
/// never stale ([`DB::fence_commit`]). Named rather than written out
/// twice so the door can answer it as the conflict it is (`409`) rather
/// than dressing a race up as a missing view.
pub const VIEW_MOVED: &str = "The view moved while we were asking — try again.";

/// What a drop-in is told when its told is said and its `fence.in_` entry
/// is written, but the view's question still leaves it out — the honest
/// gap an exemption used to paper over. The told is **not** unsaid: it is
/// the record of what the person said, and `unin` is the verb that takes
/// the fence entry back. This sentence refuses the *membership claim*,
/// nothing else.
pub const ON_RECORD_NOT_HELD: &str =
	"That's on record now, but the question still leaves it out — this view won't hold it.";

/// What [`DB::delete_view`] says about the home view ([`View::root`]) —
/// one sentence, and the only thing to do about it is nothing: the
/// library is the room's own, and the flag — never the name, which its
/// owner may change — is what that means. Named rather than written out
/// twice so the door can answer it as the conflict it is (`409`, exactly
/// the way [`VIEW_MOVED`] is answered) rather than dressing a view that
/// plainly exists up as a missing one.
pub const HOME_VIEW_STAYS: &str = "That's the room's own view — it stays.";

/// The home view's name — and it is **lowercase**, like every other view
/// name this island mints (`added`, `recent`): a view's name is a dirname under `kurji/` on the mount,
/// and no minted name has ever carried a capital. The name is the
/// person's to change ([`DB::edit_view`]); this is only what the mint
/// writes.
pub const HOME_VIEW_NAME: &str = "library";

/// [`DB::fence_plan`]'s whole answer: the view's **edit generation** when
/// the plan was made, and what each dropped id would need said.
///
/// The generation is the point. The plan is decided under a read lock,
/// the tolds are said over the wire with none held, and
/// [`DB::fence_commit`] takes the write lock afterwards — so between the
/// two the view can be renamed, re-questioned, or deleted out from under
/// the plan. Handing `at` back to the commit turns told-then-commit into
/// told-then-verify-commit: a view that moved refuses a commit that still
/// carries additions, and the caller takes its tolds back
/// ([`lanli_unsay`]).
#[derive(Debug, Default)]
pub struct FencePlan {
	/// [`View::edits`] as the plan read it.
	pub at: u64,
	/// One outcome per *distinct* id asked for, in the order asked. An id
	/// named twice in one call is planned once — asking twice is the same
	/// as asking once, and the answer for it is its first outcome.
	pub drops: Vec<Result<DropIn, Refusal>>,
}

/// The honesty line (`GET .../edge`): how many are in, how many *look
/// close*, and which. `None` is the same honest-absent line a view's own
/// count carries — a meaning filter needed lanli and it couldn't answer.
#[derive(Serialize, Debug, PartialEq, Default)]
pub struct Edge {
	#[serde(rename = "in")]
	pub in_: Option<usize>,
	pub close: Option<usize>,
	pub near: Vec<MediaId>,
	/// **Why** the three above are absent, when they are. This was the
	/// one honest-absent door with no reason attached: `{in: null,
	/// close: null, near: []}` reads the same whether nothing matched or
	/// the librarian couldn't be asked, and an asker who can't tell them
	/// apart can't act on either. Same sentence the paged door answers
	/// with (`crate::socket`'s `reason`), left out of the answer
	/// entirely when there's nothing to explain — old clients ignore it.
	#[serde(skip_serializing_if = "Option::is_none")]
	pub reason: Option<String>,
}

impl Edge {
	/// The honest-absent answer, with the reason attached — every field
	/// `None`/empty, exactly as [`Edge::default`], plus why.
	pub fn unaskable(why: String) -> Self {
		Self {
			reason: Some(why),
			..Default::default()
		}
	}
}

impl DB {
	fn new_view_id(&self) -> ViewId {
		let mut id;
		let mut i = 0;
		loop {
			id = Default::default();
			if !self.views.contains_key(&id) && !self.unread_views.contains_key(&id) {
				break;
			}
			if i > 10 {
				panic!("View id clashing too much");
			}
			i += 1;
		}
		id
	}

	/// Writes one view whole — small and per-person, so create and edit
	/// both restate the full record (`reconcile_public`'s precedent):
	/// there is no partial row worth patching. Rides the savefile whole,
	/// one JSON config key on the spine (`db::spine`'s `K_VIEWS`), same
	/// courtesy as `public_sources`.
	///
	/// **Every write bumps [`View::edits`]** — this is the one door every
	/// view write goes through, so it is the one place the edit generation
	/// can be counted without a caller ever having to remember. The bump
	/// counts from what is *stored*, never from the caller's copy, so a
	/// caller holding a stale clone can't wind the generation back. The
	/// written view is answered back for exactly that reason: a caller that
	/// hands its copy on (`edit_view`, `create_view`, `fence_commit`) must
	/// hand on the generation it actually wrote, not the one before it.
	pub(super) fn persist_view(&mut self, view: &View) -> View {
		let mut view = view.clone();
		view.edits = self.views.get(&view.id).map_or(view.edits, |old| old.edits) + 1;
		self.views.insert(view.id, view.clone());
		if self.spine.is_some() {
			let mut rows = spine::Rows::default();
			// The whole map is restated, so it is restated *whole*: the views
			// this build decoded and the ones it couldn't, verbatim
			// ([`DB::unread_views`]). This is the write that used to erase
			// them. A blob that can't be built is a write that doesn't happen
			// — the old one stays, the edit waits — never a shorter one.
			if let Some(blob) = spine::views_bytes(self.views.iter(), &self.unread_views) {
				rows.views_put = Some(blob);
			}
			self.spine_commit(
				rows,
				vec![Op::ViewSet { view: view.clone() }],
				&view.owner,
				true,
			);
		}
		view
	}

	/// The memory half of [`Op::ViewSet`]/[`Op::ViewDel`] — the replay
	/// path, so it must never write through.
	pub(crate) fn apply_view_set(&mut self, view: &View) {
		self.views.insert(view.id, view.clone());
		// A fact carries the whole view, so a raw copy of a row this build
		// couldn't read is stale the moment one decodes for that id.
		self.unread_views.remove(&view.id);
	}
	pub(crate) fn apply_view_del(&mut self, id: ViewId) {
		self.views.remove(&id);
		// A tombstone speaks for a view this build couldn't decode too: the
		// fact says *delete*, and keeping the raw bytes here would resurrect
		// it on the next write.
		self.unread_views.remove(&id);
	}

	/// The room's own home view — `library` (`docs/kurji.md`, "Where views
	/// are born, and live"): exactly one per owner, minted on the first
	/// ask for their views whether or not they already had any, so a box
	/// that predates the marker gets one too. Its content is the blank
	/// question — [`Membership::default`], flat, given names, newest
	/// first, no fence — and it is started **before** the starter set so
	/// that, on a fresh owner, it is minted first (`created` carries whole
	/// seconds, so both mints landing in one second tie and
	/// [`DB::views_of_read`]'s sort leaves those ties in `HashMap` order —
	/// nothing here pretends to break that tie; a tab row that wants the
	/// library first pins it itself).
	///
	/// Idempotence is the contract: a second call, a restart, two callers
	/// racing on the door's write lock — the check is the mint, and there
	/// is no state between them. `starter: false` is deliberate: it is no
	/// worked example, and no migration may treat it as one
	/// ([`DB::reconcile_starters`]).
	pub fn ensure_home(&mut self, owner: &str) {
		if self.views.values().any(|v| v.owner == owner && v.root) {
			return;
		}
		let view = View {
			id: self.new_view_id(),
			name: HOME_VIEW_NAME.into(),
			owner: owner.into(),
			membership: Membership::default(),
			layout: Layout {
				shape: Shape::Flat,
				name: NameScheme::Given,
			},
			order: Order::default(),
			clock: Clock::default(),
			fence: Fence::default(),
			edits: 0,
			created: get_secs(),
			starter: false,
			root: true,
		};
		self.persist_view(&view);
	}

	/// The starter set (`docs/kurji.md`, "The starter set"): two worked
	/// examples, minted once per person the first time they touch their
	/// views at all — the listing *or* a create (`views_post` asks first),
	/// because a person whose first act was building their own view used
	/// to get none of the worked examples, ever. Nothing else checks for
	/// their presence — deleting one is exactly as safe as deleting any
	/// other.
	///
	/// The guard asks whether a view is *there*, and the home view counts:
	/// [`DB::mint_views`] asks the same question **before** it mints the
	/// home view, which is why a fresh owner still meets the worked
	/// examples ([`DB::mint_starters`] is that call, without the guard).
	pub fn ensure_starters(&mut self, owner: &str) {
		if self.views.values().any(|v| v.owner == owner) {
			return;
		}
		self.mint_starters(owner);
	}

	/// [`DB::ensure_starters`] without the guard — the two worked
	/// examples, minted, whatever the owner already holds. Only
	/// [`DB::mint_views`] calls it, and only after asking its own
	/// question: *did this person hold a view before the room minted
	/// them one?*
	fn mint_starters(&mut self, owner: &str) {
		for (name, membership, layout) in Self::starter_set() {
			let view = View {
				id: self.new_view_id(),
				name: name.into(),
				owner: owner.into(),
				membership,
				layout,
				order: Order::default(),
				clock: Clock::default(),
				fence: Fence::default(),
				edits: 0,
				created: get_secs(),
				starter: true,
				root: false,
			};
			self.persist_view(&view);
		}
	}

	/// The two worked examples, as they are minted today. **`recent` is a
	/// rolling window** ([`Window::D30`]) since 2026-09-08, not `now - 30
	/// days` frozen at mint time: "the last 30 days" is a standing
	/// question, and a starter that answered it once on the day it was
	/// made was a snapshot pretending to be one.
	///
	/// **`added` asks `Arrival(Drop) | Counted(true)`** — what its name
	/// always meant: a record the person dropped in, or one a hand put on
	/// the counter. The `counted` half is the record's own fact, read by
	/// the question like any other filter; the fence is not a place a
	/// promotion gets recorded ([`DB::put_on_the_counter`]).
	fn starter_set() -> [(&'static str, Membership, Layout); 2] {
		[
			(
				"added",
				Membership {
					any_of: vec![Filter::Arrival(Arrived::Drop), Filter::Counted(true)],
					..Default::default()
				},
				Layout {
					shape: Shape::Flat,
					name: NameScheme::Given,
				},
			),
			(
				"recent",
				Membership {
					all_of: vec![Filter::DateRange {
						from: None,
						to: None,
						within: Some(Window::D30),
						clock: None,
					}],
					..Default::default()
				},
				Layout {
					shape: Shape::ByDate,
					name: NameScheme::Given,
				},
			),
		]
	}

	/// One line per rename the starter set has been through: a stored starter
	/// still carrying the left name is renamed **in place** to the right one
	/// at boot ([`DB::reconcile_starters`]). In place and not a
	/// delete-and-re-mint, because [`DB::ensure_starters`] mints nothing once
	/// a person holds any view: a fresh mint would never reach an existing
	/// box, and re-minting would lose the id, the fence, the order, the
	/// clock and the layout of a view a person may have made their own.
	/// Next to [`DB::starter_set`], the other list of what the set is called,
	/// so the next rename is one line here.
	fn starter_renames() -> [(&'static str, &'static str); 2] {
		[("added by hand", "added"), ("recent arrivals", "recent")]
	}

	/// The starters the set has stopped minting, by the name they were minted
	/// under. A stored starter carrying one is **unmarked, never deleted**
	/// ([`DB::reconcile_starters`]): `starter: false`, its name and contents
	/// untouched, so it becomes an ordinary view the person can keep, edit or
	/// delete in one tap, and no later pass touches it again. `timeline`
	/// retired when the set went to two: the `by-date` layout is a
	/// first-class capability, but the starter was only a worked example of
	/// it.
	fn retired_starters() -> [&'static str; 1] { ["timeline"] }

	/// The starters' boot reconcile, in three moves — all of them on
	/// `starter: true` views:
	///
	/// 1. **Rename** a stored starter still carrying an old name
	///    ([`DB::starter_renames`]) to today's, in place.
	/// 2. **Upgrade** a starter the set still mints to today's question — so
	///    a box made before the rolling window or before `added` learned to
	///    read the record's own `counted` answers like a fresh one from this
	///    boot on.
	/// 3. **Retire** a starter the set no longer mints
	///    ([`DB::retired_starters`]): unmark it, never delete it.
	///
	/// One function and not one per seam: [`DB::starter_set`] is the only list
	/// of what a starter is today, so the next change to it upgrades, renames
	/// or retires old boxes without a new migration.
	///
	/// **Only `starter: true` views.** A person's own hand-made view — an
	/// absolute range that is a real trip, an `Arrival(Drop)` of their own, a
	/// view they renamed and this pass therefore no longer recognizes — is
	/// their question, and rewriting it would answer something they didn't
	/// ask. Idempotent: a starter already where today's set wants it is not
	/// written at all, so a second pass, a restart or two racing callers find
	/// nothing to do.
	pub fn reconcile_starters(&mut self) {
		let set = Self::starter_set();
		let renames = Self::starter_renames();
		let retired = Self::retired_starters();
		let starters: Vec<View> =
			self.views.values().filter(|v| v.starter).cloned().collect();
		for mut view in starters {
			let before = view.clone();
			let stored_name = view.name.clone();
			if let Some((_, new)) = renames.iter().find(|(old, _)| *old == stored_name) {
				view.name = (*new).into();
			}
			if let Some((_, membership, _)) = set.iter().find(|(name, ..)| *name == view.name) {
				view.membership = membership.clone();
			} else if retired.contains(&stored_name.as_str()) {
				view.starter = false;
			}
			if view != before {
				self.persist_view(&view);
			}
		}
	}

	/// The asker's views, whole — [`DB::mint_views`] first, then the read.
	pub fn views_of(&mut self, owner: &str) -> Vec<View> {
		self.mint_views(owner);
		self.views_of_read(owner).unwrap_or_default()
	}

	/// The minting half of [`DB::views_of`]: the room's home view for
	/// every owner, the starter set for a person who holds none — home
	/// first, so on a fresh owner it is the oldest view, then the
	/// starters.
	///
	/// **The freshness is read before the home view is minted**, and it
	/// has to be: [`DB::ensure_starters`]'s rule is "a person who already
	/// holds a view has met the worked examples", and the home view is a
	/// view the room holds *for* a person, not one they made. Read after
	/// the mint, that rule would hand every existing box the starters
	/// again — and a household that deleted them would meet them again,
	/// home view or no home view. Read before it, nothing about the
	/// starter set changes: no views, no starters; any view, no starters.
	pub fn mint_views(&mut self, owner: &str) {
		let first_touch = !self.views.values().any(|v| v.owner == owner);
		self.ensure_home(owner);
		if first_touch {
			self.mint_starters(owner);
		}
	}

	/// [`DB::views_of`] without the minting: `None` — never an empty
	/// `Vec` — for a person whose views need a mint, which is the **one**
	/// case that needs the global write lock. Two things need one:
	/// nothing at all (the starter set), and a view set with no home view
	/// in it (the migration — a box that predates the marker gets its
	/// home view on the next ask, and until then its view set is not the
	/// one this build promises).
	///
	/// Both list doors (`GET /kurji/views`, the socket's `views`) used to
	/// take that lock every time, for every listing, to find out there
	/// was nothing to mint. A person mints once in their life; everyone
	/// else reads — and an owner who already has their home view still
	/// reads, however many times they list.
	pub fn views_of_read(&self, owner: &str) -> Option<Vec<View>> {
		let mut out: Vec<View> = self
			.views
			.values()
			.filter(|v| v.owner == owner)
			.cloned()
			.collect();
		if out.is_empty() || !out.iter().any(|v| v.root) {
			return None;
		}
		out.sort_by_key(|v| v.created);
		Some(out)
	}

	pub fn get_view(&self, id: ViewId, owner: &str) -> Option<View> {
		self.views.get(&id).filter(|v| v.owner == owner).cloned()
	}

	/// The blank-clock mint — [`DB::create_view_with_clock`] with
	/// [`Clock::default`]: what the home view, the starter set and every
	/// test want. The door's own mint is the clocked one (`views_post`).
	pub fn create_view(
		&mut self,
		owner: String,
		name: String,
		membership: Membership,
		layout: Layout,
		order: Order,
	) -> View {
		self.create_view_with_clock(owner, name, membership, layout, order, Clock::default())
	}

	/// [`DB::create_view`] with the question's clock named — the door's own
	/// mint (`views_post`): a `+` scratch may read a clock no date filter
	/// names, and that choice has to be in the record or it resets on
	/// reload (the audit's item 4b). The plain [`DB::create_view`] is this
	/// with [`Clock::default`], which is what every other mint wants — the
	/// home view, the starter set, every test.
	pub fn create_view_with_clock(
		&mut self,
		owner: String,
		name: String,
		membership: Membership,
		layout: Layout,
		order: Order,
		clock: Clock,
	) -> View {
		let view = View {
			id: self.new_view_id(),
			name,
			owner,
			membership,
			layout,
			order,
			clock,
			fence: Fence::default(),
			edits: 0,
			created: get_secs(),
			starter: false,
			root: false,
		};
		self.persist_view(&view)
	}

	/// Edits membership/layout/order/clock/name — `None` leaves a field
	/// untouched. A write written from a question the view has moved past
	/// is refused **before anything is written** (`VIEW_MOVED`, the fence's
	/// own `at`), so a stale `PATCH` can never replace a newer question.
	/// Errors name the door a stranger or a typo actually hit, never
	/// leaking whether someone else's id exists.
	///
	/// The guard runs **first**, identity or not: what a stale write is
	/// refused for is the claim it makes about what the writer holds, and
	/// an unchanged body makes that claim too.
	///
	/// An edit that asks for nothing — every field it names already holds
	/// that value ([`Edit::is_identity`]), or it names none at all — is
	/// **no write**: nothing is persisted, [`View::edits`] stays where it
	/// is, and the current record is answered back unchanged. The bool says
	/// whether a write happened, so the door can ping `views` only when one
	/// did: an autosave that changed nothing must not bump the generation
	/// out from under another tab's `at`.
	pub fn edit_view(
		&mut self,
		id: ViewId,
		owner: &str,
		edit: Edit,
	) -> Result<(View, bool), String> {
		let mut view = self
			.get_view(id, owner)
			.ok_or_else(|| "No view like that — it may have been deleted.".to_string())?;
		if edit.at.is_some_and(|at| at != view.edits) {
			return Err(VIEW_MOVED.into());
		}
		if edit.is_identity(&view) {
			return Ok((view, false));
		}
		if let Some(name) = edit.name {
			view.name = name;
		}
		if let Some(membership) = edit.membership {
			view.membership = membership;
		}
		if let Some(layout) = edit.layout {
			view.layout = layout;
		}
		if let Some(order) = edit.order {
			view.order = order;
		}
		if let Some(clock) = edit.clock {
			view.clock = clock;
		}
		Ok((self.persist_view(&view), true))
	}

	/// Deletes a view — a starter deletes like any other
	/// (`docs/kurji.md`), and nothing else in this crate reads `views`
	/// except through this owner-scoped API, so nothing breaks.
	///
	/// **The one view that stays is the home view** ([`View::root`]). It
	/// is the room's floor, not a thing a person chose, and a box left
	/// without one is a box whose mount has no `kurji/library/` and whose
	/// listing has no home — so the refusal is a sentence,
	/// [`HOME_VIEW_STAYS`], and the door answers it as the conflict it is
	/// rather than dressing it up as a missing view. An owner who renamed
	/// it still cannot delete it: the marker, never the name, is what
	/// this reads.
	pub fn delete_view(&mut self, id: ViewId, owner: &str) -> Result<(), String> {
		let Some(view) = self.get_view(id, owner) else {
			return Err("No view like that — it may have been deleted.".into());
		};
		if view.root {
			return Err(HOME_VIEW_STAYS.into());
		}
		self.views.remove(&id);
		if self.spine.is_some() {
			let mut rows = spine::Rows::default();
			// Restated whole, the kept views included — deleting a view this
			// build *can* read must not cost one it can't.
			if let Some(blob) = spine::views_bytes(self.views.iter(), &self.unread_views) {
				rows.views_put = Some(blob);
			}
			self.spine_commit(rows, vec![Op::ViewDel { id }], owner, true);
		}
		Ok(())
	}

	/// Resolves one membership over `owner`'s whole corpus
	/// ([`DB::owned`] — every record they hold, both wings; a view
	/// generalizes the gallery, it doesn't narrow to it). media judges its
	/// own facts locally; meaning filters detour through `ask_lanli` once,
	/// whole, before a single record is looked at.
	///
	/// **The flat shape can't tell "totally empty" from "folders only"
	/// apart by construction**, so this settles it the way both starters
	/// and `research/`-style views need: a membership with *nothing at
	/// all* set (no groups, no folders — [`Membership::default`]) matches
	/// everything, exactly what the room's own `library` is. The moment
	/// anything is set — a filter group or a folder — the filter groups
	/// stop being vacuously true and answer only what they actually say;
	/// folders still union in on top. That is why `all_of: []` on a view
	/// that also names `folders` contributes nothing instead of
	/// everything. `folders_out` subtracts **last, from every shape
	/// above** — blank, folders-only or full — so a record shut out by
	/// folder sits outside the view entirely (`docs/room.md` §5).
	///
	/// `Err` is the honest-absent line (`docs/kurji.md`, "What must not
	/// happen"): at least one meaning filter was asked and lanli couldn't
	/// answer, or the membership holds a filter this build can't read
	/// ([`Filter::unreadable`]) — an unreadable filter never resolves
	/// vacuously true and is never silently dropped. Never a plausible
	/// subset: the caller must not fall back to the local-only match on
	/// this path.
	///
	/// **A record the box can't describe is not a member** (2026-09-26).
	/// An ingested record whose tree leg hasn't named it yet
	/// ([`Media::still_arriving`]) has bytes, no name and no place — a
	/// question can't be *about* it and the door can say nothing about it —
	/// so the last word here takes it back (`retain_describable`);
	/// it counts in `facts/mine`'s `arriving` and joins the moment its leg
	/// names it. One last word, said once, because [`DB::resolve_view`],
	/// the REST door, the socket's page and the edge all read this answer.
	pub fn resolve_membership(
		&self,
		owner: &str,
		membership: &Membership,
		ask_lanli: &AskLanli,
	) -> Result<BTreeSet<MediaId>, String> {
		let mut ids = self.membership_of(owner, membership, ask_lanli)?;
		self.retain_describable(&mut ids);
		Ok(ids)
	}

	/// [`DB::resolve_membership`]'s query, with no last word said: the
	/// answer exactly as the filter groups and the folders have it. The
	/// public door adds the one thing every caller must agree on — a record
	/// still crossing is not a member ([`DB::retain_describable`]) — so
	/// the rule lives on that one path and never again per door.
	fn membership_of(
		&self,
		owner: &str,
		membership: &Membership,
		ask_lanli: &AskLanli,
	) -> Result<BTreeSet<MediaId>, String> {
		let groups_empty = membership.all_of.is_empty()
			&& membership.any_of.is_empty()
			&& membership.none_of.is_empty();
		if groups_empty && membership.folders.is_empty() {
			// Totally empty: the blank question's "everything" — minus
			// what `folders_out` shuts out, the one narrowing a blank
			// question can still carry (`docs/room.md` §5). The shortcut
			// must never skip the subtraction.
			//
			// Straight off the owner index (wave 0a): the box's most-asked
			// view is this one, and it used to upgrade every weak ref and
			// take every record's lock to learn ids it already had indexed.
			let mut result: BTreeSet<MediaId> =
				self.owner_ids(owner).cloned().unwrap_or_default();
			self.subtract_folders_out(owner, membership, &mut result);
			return Ok(result);
		}
		if groups_empty {
			// Folders only (`research/`'s shape): the filter groups
			// contribute nothing — vacuous truth would otherwise hand back
			// the whole universe, which is exactly the ambiguity the
			// totally-empty check above exists to avoid.
			let mut result = BTreeSet::new();
			for path in &membership.folders {
				result.extend(self.folder_members(owner, path));
			}
			self.subtract_folders_out(owner, membership, &mut result);
			return Ok(result);
		}

		// A question with a word in it this build doesn't know is an
		// honest "I can't read part of this", said before anything is
		// counted — never a filter quietly skipped, and never a whole view
		// lost over it.
		for f in filters_of(membership) {
			if let Some(why) = f.unreadable() {
				return Err(why);
			}
			// …and a `near` whose seed this box can't find at all, which
			// lanli would answer as an empty set ([`DB::near_unaskable`]).
			if let Some(why) = self.near_unaskable(owner, f) {
				return Err(why);
			}
		}
		// What the record can't answer for itself, gathered once: the
		// clock a rolling window rolls against, the machines the tree
		// names, the mtimes the machines reported.
		let local = self.local_facts(owner, membership);
		// The records themselves, and only now: the two shortcuts above
		// answer out of the owner index without upgrading a single weak
		// ref, and this is the one branch that has to read each record.
		let universe = self.owned(owner);

		// lanli's own door ANDs a whole request's filters together
		// (`slepau/lanli/src/resolve.rs`) — the right shape for one
		// `all_of` clause, wrong for `any_of`'s OR. So each distinct
		// meaning filter is asked on its own, once, and looked back up by
		// value: `all_of`'s intersection and `any_of`'s union both fall
		// out of the same per-filter answer, and a filter repeated across
		// groups costs one ask, not two.
		let mut meaning_answers: Vec<(&Filter, BTreeSet<MediaId>)> = Vec::new();
		for f in filters_of(membership).filter(|f| !f.is_local()) {
			if meaning_answers.iter().any(|(seen, _)| *seen == f) {
				continue;
			}
			meaning_answers.push((f, ask_lanli(std::slice::from_ref(f))?));
		}
		let matches = |f: &Filter, media: &Media| -> bool {
			if f.is_local() {
				f.matches_local(media, &local)
			} else {
				meaning_answers
					.iter()
					.find(|(seen, _)| *seen == f)
					.is_some_and(|(_, ids)| ids.contains(&media.id))
			}
		};

		let mut result: BTreeSet<MediaId> = universe
			.iter()
			.filter_map(|locked| {
				let media = locked.rlock();
				let all_ok = membership.all_of.iter().all(|f| matches(f, &media));
				let any_ok = membership.any_of.is_empty()
					|| membership.any_of.iter().any(|f| matches(f, &media));
				let none_ok = !membership.none_of.iter().any(|f| matches(f, &media));
				(all_ok && any_ok && none_ok).then_some(media.id)
			})
			.collect();

		for path in &membership.folders {
			result.extend(self.folder_members(owner, path));
		}
		self.subtract_folders_out(owner, membership, &mut result);
		Ok(result)
	}

	/// The membership's last word: a record still crossing
	/// ([`Media::still_arriving`]) is in no view yet, so it is taken back
	/// before any caller sees the set — bytes with no name are not
	/// something the box can be asked about, and a view is a question about
	/// what the box can say (`docs/kurji.md`, "Views"). One batched read of
	/// the answer ([`DB::get_many`]): a cold corpus costs one spine
	/// transaction, and a record already read by the query costs a cache
	/// look. An id the batch didn't answer stays: the index says it is
	/// held, and nothing here knows otherwise.
	fn retain_describable(&self, ids: &mut BTreeSet<MediaId>) {
		let crossing: BTreeSet<MediaId> = self
			.get_many(ids.iter().copied())
			.into_iter()
			.filter_map(|locked| {
				let m = locked.rlock();
				m.still_arriving().then_some(m.id)
			})
			.collect();
		ids.retain(|id| !crossing.contains(id));
	}

	/// The members of a real tree folder, owner-scoped: every file entry
	/// under `path` whose blob is a record `owner` holds
	/// (`docs/kurji.md`: "folders (real tree paths, held whole)"). An
	/// unresolvable path (a typo, a folder since renamed) answers empty,
	/// not an error — a folder reference is a fact about the tree, and a
	/// missing one is honestly nothing, the same way an unknown id is.
	///
	/// The owner's id set is **read, not rebuilt** (wave 0a's
	/// [`DB::owner_ids`]): this used to walk every record the person owns
	/// and take its lock, once per folder path in the question — and
	/// [`DB::subtract_folders_out`] then did the whole thing again.
	fn folder_members(&self, owner: &str, path: &str) -> BTreeSet<MediaId> {
		let Some(owned_ids) = self.owner_ids(owner) else {
			return BTreeSet::new();
		};
		let Some(root) = self.resolve_tree_path(path) else {
			return BTreeSet::new();
		};
		let mut out = BTreeSet::new();
		let mut stack = vec![root];
		while let Some(id) = stack.pop() {
			for (_, entry) in self.tree.readdir(id) {
				match entry.kind {
					tree::EntryKind::Dir => stack.push(entry.id),
					tree::EntryKind::File | tree::EntryKind::Symlink => {
						if let Some(b3) = entry.blob
							&& let Some(tenancy) = self.by_hash.get(&b3)
							&& owned_ids.contains(&tenancy.id)
						{
							out.insert(tenancy.id);
						}
					},
				}
			}
		}
		out
	}

	/// The subtractive half of the folder grammar (`docs/room.md` §5):
	/// every record with a tree path under one of `folders_out` is taken
	/// back out, after the groups and the folder unions have had their
	/// say. Same path semantics and owner-scoping as `folders`
	/// ([`DB::folder_members`]), and an unresolvable path subtracts
	/// nothing — honestly, the same way one includes nothing.
	fn subtract_folders_out(
		&self,
		owner: &str,
		membership: &Membership,
		result: &mut BTreeSet<MediaId>,
	) {
		for path in &membership.folders_out {
			for id in self.folder_members(owner, path) {
				result.remove(&id);
			}
		}
	}

	/// The tree half of the grammar, gathered once per resolve
	/// ([`Local`]): which of `owner`'s records sit under each
	/// `hosts/<machine>/…` the membership named, and — only when a filter
	/// actually asks for the `mtime` clock — what each record's newest
	/// tree entry says its machine last wrote it.
	///
	/// **Nothing here is paid for a membership that doesn't ask.** A
	/// machine is one subtree walk under its own `hosts/<machine>` root,
	/// which is a range scan per directory (the `children` table is keyed
	/// `(parent, name)`), never a scan of every entry the box holds. The
	/// mtime map is the one full pass, because the tree's `blob → entry`
	/// direction has no index; it is one walk for the whole resolve, not
	/// one per record.
	pub fn local_facts(&self, owner: &str, membership: &Membership) -> Local {
		self.local_facts_for(owner, filters_of(membership))
	}

	/// [`DB::local_facts`] over any set of filters — what the counts door
	/// hands its membership *and* its candidates in one go, so a rail of
	/// sixty chips walks each machine's subtree once between them.
	pub fn local_facts_for<'a>(
		&self,
		owner: &str,
		filters: impl Iterator<Item = &'a Filter>,
	) -> Local {
		let mut local = Local::now();
		for f in filters {
			match f {
				Filter::Machine(name) => {
					if !local.machines.contains_key(name) {
						let ids = self.folder_members(owner, &format!("hosts/{name}"));
						local.machines.insert(name.clone(), ids);
					}
				},
				Filter::DateRange {
					clock: Some(Clock::Mtime),
					..
				} if local.mtimes.is_empty() => local.mtimes = self.mtimes_by_record(),
				_ => {},
			}
		}
		local
	}

	/// The `mtime` clock's reading for every record the tree names: the
	/// **newest** entry wins, because the same bytes on three machines
	/// have three answers and "when was this last written anywhere" is the
	/// one a person means. Nanoseconds on the entry, seconds here — every
	/// other clock in the grammar is seconds.
	///
	/// The **whole box**, one walk: what a filter over an unresolved
	/// membership genuinely needs. A caller that already knows which
	/// records it is asking about folds the same clock off the blob index
	/// instead ([`DB::place_facts_of`]) — same reading, no walk.
	pub(super) fn mtimes_by_record(&self) -> HashMap<MediaId, u64> {
		let mut out: HashMap<MediaId, u64> = HashMap::new();
		for entry in self.tree.files() {
			let Some(b3) = entry.blob else { continue };
			let Some(tenancy) = self.by_hash.get(&b3) else {
				continue;
			};
			if entry.mtime == 0 {
				// A hand drop has no machine behind it, and 1970 is not an
				// honest answer to "when did your machine write this?".
				continue;
			}
			let secs = entry.mtime / 1_000_000_000;
			out
				.entry(tenancy.id)
				.and_modify(|cur| *cur = (*cur).max(secs))
				.or_insert(secs);
		}
		out
	}

	/// **Where each of these records lives** — the tree half of
	/// [`Shape::Tree`] (`docs/kurji.md`, item 5), one slash path per
	/// place, one walk for a whole page.
	///
	/// A record can sit in **several** places at once: the same bytes on
	/// three machines is the play's own headline ("three machines'
	/// `Downloads` are one box"), so this is a list per record and never a
	/// scalar. Paths are the tree's own words with the machine told the
	/// way a person knows it — `hosts/<label>/<dirs…>/<name>`, never the
	/// device id the slot is keyed by ([`DB::named_path`]) — the same
	/// keying [`Filter::Machine`] and a folder reference already read —
	/// so a renderer splits one string into the machine, the folders and
	/// the leaf, and a record no tree names is simply absent (a loose
	/// cell).
	///
	/// **Page-priced, never box-priced.** The tree keeps the
	/// `blob → entry` direction itself now ([`tree::Tree::entries_of`]), so
	/// this is one point lookup per record and a path walk per entry that
	/// actually names it — no walk of the box's entries, no path string
	/// built for a record nobody asked about. (It used to invert the whole
	/// tree per call, which was fine for the socket's page of ninety-six
	/// and was what hung a 263k-record box when `facts/places` fed it
	/// everything.)
	///
	/// Scoped twice, like `attic::spots` which it replaces for a page:
	/// only entries **this asker journaled** (`provenance`), so a shared
	/// blob never leaks another person's folder layout, and never a
	/// `.receipts` subtree — an ingest's audit trail is machine matter,
	/// not a place. Smallest paths first, capped at [`MAX_PLACES`] per
	/// record, so a cut is deterministic rather than whichever entry the
	/// walk reached first.
	///
	/// The absence is **this view's** rule, not the function's: a record
	/// no entry of the asker's names still answers the box's own clock in
	/// [`DB::place_facts_of`], and a place listing has nothing to show of
	/// it — so the row goes and the reading stays.
	pub fn places_of(&self, owner: &str, ids: &[MediaId]) -> HashMap<MediaId, Vec<String>> {
		self
			.place_facts_of(owner, ids)
			.into_iter()
			.filter(|(_, (paths, _))| !paths.is_empty())
			.map(|(id, (paths, _))| (id, paths))
			.collect()
	}

	/// [`DB::places_of`] and the `mtime` clock in one pass — the snapshot
	/// door's whole answer (`super::facts_mine`), so `facts/places` reads
	/// the tree exactly once per record instead of walking it twice per
	/// page.
	///
	/// The paths are [`DB::places_of`]'s, scoped and capped identically.
	/// The clock is [`DB::mtimes_by_record`]'s, verbatim: the **newest**
	/// entry naming those bytes **anywhere** — every machine's, not only
	/// this asker's, and receipts included — because that is the reading
	/// the `mtime` filter answers by, and the room's local sweep must
	/// agree with the box's own answer (`docs/room.md` §2, the honesty
	/// rule). A `0` mtime is a hand drop with no machine behind it and 1970
	/// is not an honest answer, so it sits out; nanoseconds on the entry,
	/// seconds here.
	///
	/// **The clock is the box's, the row is the view's.** A record no entry
	/// of the asker's names answers with no paths and its own clock —
	/// never with nothing — so this half can't disagree with
	/// [`DB::mtimes_by_record`]. Dropping the *row* for such a record is a
	/// place view's own rule ([`DB::places_of`],
	/// [`DB::facts_places_page`]), never an erasure here.
	pub(super) fn place_facts_of(
		&self,
		owner: &str,
		ids: &[MediaId],
	) -> HashMap<MediaId, (Vec<String>, Option<u64>)> {
		let mut out: HashMap<MediaId, (Vec<String>, Option<u64>)> = HashMap::new();
		for id in ids {
			if !self.is_owner(*id, owner) {
				continue;
			}
			let Some(b3) = self.get(*id).and_then(|m| m.rlock().meta.b3()) else {
				continue;
			};
			let mut paths: Vec<String> = Vec::new();
			let mut mtime: Option<u64> = None;
			for entry_id in self.tree.entries_of(&b3) {
				let Some(entry) = self.tree.stat(entry_id) else {
					continue;
				};
				if entry.mtime > 0 {
					let secs = entry.mtime / 1_000_000_000;
					mtime = Some(mtime.map_or(secs, |cur: u64| cur.max(secs)));
				}
				if entry.provenance != owner {
					continue;
				}
				let Some(path) = self.tree.path_of(entry_id) else {
					continue;
				};
				if path.split('/').any(|seg| seg == ".receipts") {
					continue;
				}
				paths.push(self.named_path(&path));
			}
			paths.sort_by(|a, b| (a.split('/').count(), a).cmp(&(b.split('/').count(), b)));
			paths.truncate(MAX_PLACES);
			out.insert(*id, (paths, mtime));
		}
		out
	}

	/// A tree path with the machine segment told the way a person knows
	/// it: `hosts/<label>/…`, never the device id the slot is keyed by
	/// (`docs/kurji.md`, "the hostname rides as the label"). Every other
	/// segment is the tree's own word; a path outside `hosts/` — and a
	/// machine with no label, the legacy shape — comes back verbatim.
	fn named_path(&self, path: &str) -> String {
		let Some(rest) = path.strip_prefix("hosts/") else {
			return path.to_string();
		};
		let (slot, tail) = rest.split_once('/').unwrap_or((rest, ""));
		let label = self
			.tree
			.hosts()
			.and_then(|hosts| self.tree.lookup(hosts, slot))
			.and_then(|root| self.tree.machine_label(root));
		match label {
			Some(label) if tail.is_empty() => format!("hosts/{label}"),
			Some(label) => format!("hosts/{label}/{tail}"),
			None => path.to_string(),
		}
	}

	/// Walks `a/b/c` from the tree's root, one [`tree::Tree::lookup`] per
	/// segment — `None` the moment a segment doesn't exist. The segment
	/// right under `hosts/` is the one the tree keys by device id and a
	/// person names by label (`docs/anchor.md`, "The machine is a key"):
	/// a slot miss there reads as a label
	/// ([`tree::Tree::machine_by_label`]), so `hosts/laptop/…` finds the
	/// machine keyed `hosts/babab_dabab`.
	fn resolve_tree_path(&self, path: &str) -> Option<tree::EntryId> {
		let mut cur = tree::Tree::root();
		let mut under_hosts = false;
		for seg in path.split('/').filter(|s| !s.is_empty()) {
			cur = match self.tree.lookup(cur, seg) {
				Some(id) => id,
				None if under_hosts => self.tree.machine_by_label(seg)?,
				None => return None,
			};
			under_hosts = Some(cur) == self.tree.hosts();
		}
		Some(cur)
	}

	/// Whether a `near` seed is something this box can even **ask**
	/// about — the one absence lanli's answer shape has no room for.
	/// `POST /members` answers a scored set and nothing else, so a seed
	/// it never resolved and a seed nothing is close to come back
	/// identical: an empty set. "Nothing is like this" and "I never found
	/// the thing you pointed at" are different answers, and only one of
	/// them is true, so the line is drawn here — off the two namespaces
	/// kurji is authoritative about, its own record ids and its own tree.
	///
	/// `None` means askable, which is the answer for everything this box
	/// can't disprove: a word is embedded rather than looked up, so it
	/// always resolves, and a drop's or a chain's group id is lanli's own
	/// namespace with no copy here — calling those unaskable would be a
	/// guess, and a guess is what this whole rule exists to refuse.
	pub fn near_unaskable(&self, owner: &str, filter: &Filter) -> Option<String> {
		let Filter::Near { seed, .. } = filter else {
			return None;
		};
		match seed {
			// A word has no lookup to miss, and an unknown seed kind is
			// already `unreadable()`'s to say — never this line's, and
			// never a reason to ask lanli ([`meaning_of`] drops it before
			// any ask).
			Seed::Word(_) | Seed::Unknown(_) => None,
			Seed::Item(id) => {
				// The cheap half first: a record nobody holds at all costs
				// one lookup, and that is the case a stale view actually
				// hits. Only a record that *does* exist pays the owner
				// scan.
				let mine = self.is_owner(*id, owner);
				(!mine).then(|| {
					"\"Like this\" points at a file I don't have. Pick another one.".into()
				})
			},
			// Only the tree's own paths: `drop/…` and `chain/…` name
			// piles lanli groups on its own, which this box never sees.
			Seed::Place(path) => (path.starts_with("hosts/")
				&& self.resolve_tree_path(path).is_none())
			.then(|| "\"Like this\" points at a folder I can't find. Pick another one.".into()),
		}
	}

	/// The door every renderer should call — [`DB::resolve_membership`]'s
	/// query, then the one fence part that changes the answer: `out`
	/// subtracts. **The question is the whole rule** — a view holds
	/// exactly what its question answers, minus `fence.out` — so a
	/// `fence.in_` entry never widens it. That entry is the record of a
	/// told: the sentence the person said, the thing they grew, the entry
	/// `unin` takes back. It is not a membership claim exempt from the
	/// filters, and it is not consulted here.
	///
	/// A record a drop wrote a told about is in the view exactly when that
	/// told made the question true, on the same terms as every other
	/// member — which is why a drop's answer must ask the question again
	/// afterwards ([`DB::fence_view`], `crate::views::fence_flow`).
	///
	/// `resolve_membership` alone is the query's own answer; this is the
	/// one every caller (the REST doors, the socket's `views/{id}/paged`,
	/// dacru's mount) should use, so a mount listing and a web listing can
	/// never disagree (`docs/kurji.md`, "The fence"; the phase 7 view
	/// contract).
	pub fn resolve_view(
		&self,
		owner: &str,
		view: &View,
		ask_lanli: &AskLanli,
	) -> Result<BTreeSet<MediaId>, String> {
		let mut ids = self.resolve_membership(owner, &view.membership, ask_lanli)?;
		for id in &view.fence.out {
			ids.remove(id);
		}
		Ok(ids)
	}

	/// `POST /kurji/views/{id}/fence` — the two verbs (`docs/kurji.md`'s
	/// write-semantics table, folded in dated 2026-09-08). A drag-out
	/// always works, for every filter kind, always: it appends to
	/// `fence.out`, view-owned, so it survives a re-sweep by construction
	/// — half the seam's gate. A drop-in tries to make the membership
	/// *true*: [`drop_plan`] decides what a told would have to say, `tell`
	/// says it (as the person — their own token, never kurji's service
	/// identity), and only then does the id join `fence.in_`. Each id gets
	/// its own outcome; one's refusal never blocks another's success.
	///
	/// **`added` is a claim about the view, not about the fence** (the
	/// owner's ruling: the filters interact, and nothing — not even a
	/// drop-in — is exempt from the question). After the commit the
	/// question is asked once more over the committed view, and an id it
	/// still leaves out is answered for in words
	/// ([`ON_RECORD_NOT_HELD`]): its told stays said and its `fence.in_`
	/// entry stays written, because both are the record of what the person
	/// did, and neither is a membership claim. An id the resolve can't
	/// prove anything about — a lanli that doesn't answer — stays `added`:
	/// this door may not report a denial it can't stand behind.
	///
	/// `Err` is reserved for the view itself being unreachable (deleted, or
	/// not `owner`'s) — every per-id refusal lands in the `Ok` answer's
	/// [`FenceInResult`], one sentence each, never a silent no-op.
	///
	/// The two *undoing* verbs (`unin`/`unout`) aren't here: they need no
	/// telling and no plan, so they ride [`DB::fence_commit`] alone —
	/// which is also how `crate::views::views_fence` reaches them.
	pub fn fence_view(
		&mut self,
		owner: &str,
		id: ViewId,
		in_ids: &[MediaId],
		out_ids: &[MediaId],
		tell: &TellLanli,
		ask: &AskLanli,
	) -> Result<(View, FenceInResult), String> {
		let mut result = FenceInResult::default();
		for outcome in self.fence_plan(owner, id, in_ids)?.drops {
			match outcome {
				Err(refusal) => result.refused.push(refusal),
				Ok(drop) => match drop.say(&|b3s, told| tell(b3s, told)) {
					Some(why) => result.refused.push(Refusal { id: drop.id, why }),
					None => result.added.push(drop.id),
				},
			}
		}
		// `None`: plan and commit share one `&mut self` here, so there is no
		// gap for the view to move in — the generation check is the async
		// door's ([`DB::fence_commit`]).
		let (view, refused) =
			self.fence_commit(owner, id, None, &result.added, out_ids, &[], &[])?;
		// The committed view is the one authority on what landed.
		result.added.retain(|id| view.fence.in_.contains(id));
		result.refused.extend(refused);
		// …and the question is the other authority. A `fence.in_` entry is
		// the record of a told, not a membership claim, so `added` may
		// only name ids the committed view actually holds. An id the
		// question still leaves out is answered for in words; its told
		// stays said and its entry stays written — the person did say it,
		// and `unin`, not this door, takes the entry back. An ask that
		// can't answer proves nothing, so those ids stay `added`:
		// honest-absent is not a denial.
		if !result.added.is_empty()
			&& let Ok(held) = self.resolve_view(owner, &view, ask)
		{
			let mut kept: Vec<MediaId> = Vec::new();
			for id in std::mem::take(&mut result.added) {
				if held.contains(&id) {
					kept.push(id);
				} else {
					result.refused.push(Refusal {
						id,
						why: ON_RECORD_NOT_HELD.into(),
					});
				}
			}
			result.added = kept;
		}
		Ok((view, result))
	}

	/// [`DB::fence_view`]'s read half: what each dropped id would need
	/// said, in the order it was asked for, decided under a read lock the
	/// caller can then **drop** — the tolds are said over the network, as
	/// the person, and nothing may hold a lock across that (the blind
	/// hunt's first red). An `Err` is still the view itself being
	/// unreachable; a per-id refusal is an `Err` inside the list.
	///
	/// The answer carries the view's [`edit generation`](View::edits) as
	/// [`FencePlan::at`], and the caller hands it back to
	/// [`DB::fence_commit`]: a plan is about the view as it was, and a
	/// view that moved while the tolds were in flight must refuse rather
	/// than take a plan meant for a different question.
	///
	/// Two things are decided here rather than at the commit, and for the
	/// same reason — a told is a sentence in the person's own voice, and
	/// no id that cannot land may cost them one: an id asked for **twice**
	/// is planned once, and an id that would push `fence.in_` past
	/// [`FENCE_CAP`] is refused before anything is said.
	pub fn fence_plan(
		&self,
		owner: &str,
		id: ViewId,
		in_ids: &[MediaId],
	) -> Result<FencePlan, String> {
		let view = self
			.get_view(id, owner)
			.ok_or_else(|| "No view like that — it may have been deleted.".to_string())?;
		// The owner's ids off the cursor index (wave 0a), never rebuilt:
		// this is a membership question, and the index is the answer to it
		// — `owned()` upgraded every weak ref and took every record's lock
		// to hand back ids it already holds. `None` is someone who owns
		// nothing, which refuses every drop, exactly as an empty set did.
		let owned = self.owner_ids(owner);
		let refuse = |id: MediaId, why: &str| {
			Err(Refusal {
				id,
				why: why.into(),
			})
		};
		// Same context the membership scan builds, for the same reason: a
		// machine or an `mtime` clock is a fact about the tree, and a
		// refusal that guessed at one would be the lie the table exists to
		// prevent.
		let local = self.local_facts(owner, &view.membership);
		// Asking for the same id twice is asking once: it is planned once,
		// told once, and answered once. Anything else says the person's
		// sentence to lanli twice over for one drop.
		let mut seen = BTreeSet::new();
		let asked: Vec<MediaId> = in_ids
			.iter()
			.copied()
			.filter(|id| seen.insert(*id))
			.collect();
		// The ceiling is decided *here*, before a single word is said: an id
		// that can't land must never cost the person a sentence in their own
		// voice (`FENCE_CAP`).
		let mut room = FENCE_CAP.saturating_sub(view.fence.in_.len());
		let drops = asked
			.into_iter()
			.map(|mid| {
				if !owned.is_some_and(|ids| ids.contains(&mid)) {
					return refuse(mid, "That's not yours to add.");
				}
				let Some(media) = self.get(mid) else {
					return refuse(mid, "That one's gone.");
				};
				if !view.fence.in_.contains(&mid) {
					if room == 0 {
						return refuse(
							mid,
							"This view is holding all the hand-picks it can — take one out first.",
						);
					}
					room -= 1;
				}
				let media = media.rlock().clone();
				let tolds = match drop_plan(&view.membership, &media, &local) {
					Err(why) => return Err(Refusal { id: mid, why }),
					Ok(tolds) => tolds,
				};
				let b3 = match (tolds.is_empty(), media.meta.b3()) {
					(true, _) => String::new(),
					(false, None) => {
						return refuse(mid, "This file has no hash yet — try again in a moment.");
					},
					(false, Some(b3)) => b3.hex(),
				};
				Ok(DropIn { id: mid, b3, tolds })
			})
			.collect();
		Ok(FencePlan {
			at: view.edits,
			drops,
		})
	}

	/// [`DB::fence_view`]'s write half, and the whole of the fence's two
	/// *erasing* verbs: the ids whose tolds landed join `fence.in_`, the
	/// drag-outs join `fence.out`, and `unin`/`unout` take an id back off
	/// whichever list it was on. One short write lock, no network under
	/// it.
	///
	/// Erasure is the point of the last two. Before them the only way out
	/// of `fence.out` was a drop-in — which on a meaning view *writes a
	/// told* the person never said, so "never mind" cost them a sentence
	/// in their own voice. `unout` removes the entry and nothing else:
	/// the record goes back to whatever the membership says about it, and
	/// no told is written either way.
	///
	/// `unin` is its mirror — it takes an id back off `fence.in_`. It
	/// does **not** unsay the told a drop-in already wrote: that told is
	/// lanli's, in the person's own voice, and this door has no pen for
	/// it (`docs/lanli.md`). A record whose told still stands may
	/// therefore be a member again on the membership's own terms after an
	/// `unin` — which is honest: the person did say it.
	///
	/// Order within one call: `added` and `out_ids` first (each clearing
	/// the opposite list, as before), then `unin`/`unout`. An id named by
	/// both an adding and an erasing verb ends up erased.
	///
	/// `at` is the [`FencePlan::at`] the plan was decided under, and this
	/// is where the fence's two phases are made honest — **for the adding
	/// half**. A told is a sentence aimed at the question the plan read, so
	/// `Some(gen)` with a view whose [`View::edits`] has moved since refuses
	/// a commit that carries any `added` ids, whole: a rename, a
	/// re-questioning or a membership PATCH landed while the tolds were in
	/// flight, and half-applying a plan decided about the old question
	/// would leave the person's own sentences standing for a membership
	/// that never happened. The caller takes them back ([`lanli_unsay`])
	/// and the person tries again.
	///
	/// **The erasing verbs are never stale.** `out`/`unin`/`unout` take an
	/// entry back off the fence's own record; they say nothing about the
	/// question, so they apply against whatever the view has become and a
	/// moved generation is answered `Ok` — re-planning would ask a question
	/// erasure never asked, and refusing left a person's drag-out silently
	/// unapplied. A call whose ids are all refused at plan time, or whose
	/// tolds all failed, lands here with `added` empty and is erasure-only
	/// for exactly that reason.
	///
	/// `None` is for the synchronous composition ([`DB::fence_view`]), which
	/// holds the lock from plan to commit and so has no gap to be honest
	/// about.
	///
	/// Everything the *adding* verbs write is checked here too, because
	/// nothing else does: an `out` id must be one the asker owns and one
	/// that still exists, and neither side of the fence may grow past
	/// [`FENCE_CAP`]. An `unin`/`unout` id is checked against the list it
	/// erases from instead of against the corpus — a record that is gone,
	/// or no longer the asker's, is exactly the entry a person most needs
	/// to be able to take back, and this is their only door to it.
	///
	/// The ids that don't pass are **dropped from the write and answered
	/// for**, one sentence each, in the returned refusals — never a
	/// silent no-op. `Err` stays what it always was: the view itself is
	/// unreachable, or a call that carried additions was committed against
	/// a view that moved.
	// One argument per set the fence commits: added, out, unin, unout.
	#[allow(
		clippy::too_many_arguments,
		reason = "one argument per set the fence commits: added, out, unin, unout"
	)]
	pub fn fence_commit(
		&mut self,
		owner: &str,
		id: ViewId,
		at: Option<u64>,
		added: &[MediaId],
		out_ids: &[MediaId],
		unin: &[MediaId],
		unout: &[MediaId],
	) -> Result<(View, Vec<Refusal>), String> {
		let mut view = self
			.get_view(id, owner)
			.ok_or_else(|| "No view like that — it may have been deleted.".to_string())?;
		// The plan's generation guards the **adding** half alone: a told is
		// a sentence aimed at the question the plan read, so a call that
		// carries additions and a stale `at` is refused whole — erasures
		// included, because there is no honest half of a plan. Erasure is
		// the other case: `out`/`unin`/`unout` address the fence's own
		// record, assert nothing about the question, and can never be
		// stale, so they apply against whatever the view has become.
		if !added.is_empty() && at.is_some_and(|at| at != view.edits) {
			return Err(VIEW_MOVED.into());
		}
		let mut refused: Vec<Refusal> = Vec::new();
		let mut refuse = |id: MediaId, why: &str| {
			refused.push(Refusal {
				id,
				why: why.into(),
			})
		};
		// A drag-out writes an entry that outlives every re-sweep, so it
		// gets the drop-in's own two checks — an id that is nobody's or
		// nothing's would sit in `fence.out` forever, subtracting a row
		// that was never there.
		let mut out_ok: Vec<MediaId> = Vec::new();
		{
			let owned = self.owner_ids(owner);
			let mut seen = BTreeSet::new();
			for &mid in out_ids {
				if !seen.insert(mid) {
					continue;
				}
				if !owned.is_some_and(|ids| ids.contains(&mid)) {
					refuse(mid, "That's not yours to take out.");
				} else if self.get(mid).is_none() {
					refuse(mid, "That one's gone.");
				} else {
					out_ok.push(mid);
				}
			}
		}
		// The ceiling, both sides, counted off what is already there
		// (`FENCE_CAP`). The drop-ins were capped at plan time, before any
		// of them cost a sentence; this is the same ceiling held again for
		// the callers that never planned.
		let mut room_in = FENCE_CAP.saturating_sub(view.fence.in_.len());
		for &mid in added {
			if view.fence.in_.contains(&mid) {
				view.fence.out.retain(|x| *x != mid);
				continue;
			}
			if room_in == 0 {
				refuse(
					mid,
					"This view is holding all the hand-picks it can — take one out first.",
				);
				continue;
			}
			room_in -= 1;
			view.fence.in_.push(mid);
			view.fence.out.retain(|x| *x != mid);
		}
		let mut room_out = FENCE_CAP.saturating_sub(view.fence.out.len());
		for mid in out_ok {
			if view.fence.out.contains(&mid) {
				view.fence.in_.retain(|x| *x != mid);
				continue;
			}
			if room_out == 0 {
				refuse(
					mid,
					"This view is holding all the taken-outs it can — put one back first.",
				);
				continue;
			}
			room_out -= 1;
			view.fence.out.push(mid);
			view.fence.in_.retain(|x| *x != mid);
		}
		// The erasing half — last, so it wins over an adding verb in the
		// same call, and touching only its own list: an undo takes a word
		// back, it never puts a different one in its place. An id that was
		// on neither list is answered for rather than passed over: "there
		// was nothing there to take back" is a real answer, and a silent
		// one would leave a toast claiming an undo that never happened.
		for (ids, list) in [(unin, &view.fence.in_), (unout, &view.fence.out)] {
			let mut seen = BTreeSet::new();
			for &mid in ids {
				if seen.insert(mid) && !list.contains(&mid) {
					refuse(mid, "Nothing to take back there — it already isn't set.");
				}
			}
		}
		view.fence.in_.retain(|x| !unin.contains(x));
		view.fence.out.retain(|x| !unout.contains(x));
		Ok((self.persist_view(&view), refused))
	}

	/// `GET /kurji/views/{id}/edge` — the honesty line (`docs/kurji.md`,
	/// "Honesty"): how many are in, how many *look close*, one confidence
	/// band out. A pull surface, computed fresh on every call and never
	/// maintained — cheap because a view has few filters, not because
	/// anything here is cached.
	///
	/// "One band out" is defined per filter kind (folded into `docs/
	/// kurji.md` alongside the write-semantics table): a date range's band
	/// is real days past either bound ([`NEAR_DATE_BAND_SECS`]); a
	/// label/event/person's band is a plain text hit on the same word,
	/// through the weaker field lanli's own `Text` filter already reaches
	/// (a caption mentioning a name lanli hasn't tagged yet, a label
	/// nobody's indexed) — one extra `ask_lanli` call, not a new lanli
	/// door. Kind/arrival/batch carry no band: a file either is a photo or
	/// it isn't, and free text is already the loosest match there is.
	pub fn view_edge(
		&self,
		owner: &str,
		view: &View,
		ask_lanli: &AskLanli,
	) -> Result<Edge, String> {
		let in_ids = self.resolve_view(owner, view, ask_lanli)?;
		let mut near: BTreeSet<MediaId> = BTreeSet::new();

		for (i, f) in view.membership.all_of.iter().enumerate() {
			let mut relaxed = view.membership.clone();
			relaxed.all_of.remove(i);
			let base = self.resolve_membership(owner, &relaxed, ask_lanli)?;
			self.near_for(f, &base, &in_ids, ask_lanli, &mut near)?;
		}
		if !view.membership.any_of.is_empty() {
			let mut relaxed = view.membership.clone();
			relaxed.any_of.clear();
			let base = self.resolve_membership(owner, &relaxed, ask_lanli)?;
			for f in &view.membership.any_of {
				self.near_for(f, &base, &in_ids, ask_lanli, &mut near)?;
			}
		}
		near.retain(|id| !view.fence.out.contains(id) && !in_ids.contains(id));

		Ok(Edge {
			in_: Some(in_ids.len()),
			close: Some(near.len()),
			near: near.into_iter().collect(),
			// An answer that came back needs no excuse for itself
			reason: None,
		})
	}

	/// One filter's near-miss contribution to [`DB::view_edge`]: `base` is
	/// everyone who satisfies the rest of the membership already (`f`
	/// relaxed out), so `base \ in_ids` is exactly who fails `f` alone —
	/// this narrows that down to who fails it by one band, per `f`'s own
	/// kind.
	fn near_for(
		&self,
		f: &Filter,
		base: &BTreeSet<MediaId>,
		in_ids: &BTreeSet<MediaId>,
		ask_lanli: &AskLanli,
		near: &mut BTreeSet<MediaId>,
	) -> Result<(), String> {
		let candidates: BTreeSet<MediaId> = base.difference(in_ids).cloned().collect();
		if candidates.is_empty() {
			return Ok(());
		}
		match f {
			Filter::DateRange {
				from,
				to,
				within,
				clock,
			} => {
				let local = Local::now();
				let (from, to) = Window::bounds(*from, *to, within.clone(), local.now);
				let clock = clock.clone().unwrap_or_default();
				// The mtime clock's band needs the tree, and only then.
				let local = if clock == Clock::Mtime {
					Local {
						mtimes: self.mtimes_by_record(),
						..local
					}
				} else {
					local
				};
				for id in &candidates {
					let Some(media) = self.get(*id) else { continue };
					let m = media.rlock();
					let Some(ts) = clock.of(&m, &local) else {
						continue;
					};
					let near_from = from.is_none_or(|bound| ts + NEAR_DATE_BAND_SECS >= bound);
					let near_to = to.is_none_or(|bound| ts <= bound + NEAR_DATE_BAND_SECS);
					if near_from && near_to {
						near.insert(*id);
					}
				}
			},
			Filter::Label(s) | Filter::Event(s) | Filter::Person(s) => {
				let text = Filter::Text(Scored::from(s.name.clone()));
				let text_ids = ask_lanli(std::slice::from_ref(&text))?;
				near.extend(text_ids.intersection(&candidates));
			},
			// A shelf's band is the shelf one step looser — but a shelf is
			// three words with no ordering a *band* could walk, so there
			// isn't one. Crisp facts (kind, arrival, batch, machine,
			// counted) have no "almost" either, and free text is already
			// the loosest match lanli offers. `Near`'s own band is its
			// threshold, which is the filter, not a band around it.
			Filter::Kind(_)
			| Filter::Arrival(_)
			| Filter::Batch(_)
			| Filter::Machine(_)
			| Filter::Counted(_)
			| Filter::Shelf(_)
			| Filter::Text(_)
			| Filter::Near { .. }
			| Filter::Unknown(_) => {},
		}
		Ok(())
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::db::{
		Arrival,
		meta::FileMeta,
		tree::{EntryKind, MachineSpec, Stat},
	};

	fn test_db() -> DB { DB::default() }

	fn media(id: u64, arrival: Option<Arrival>, taken_ts: Option<i64>) -> Media {
		Media {
			id: id.into(),
			meta: FileMeta::from(&vec![id as u8]),
			arrival: arrival.map(Box::new),
			taken: taken_ts.map(|ts| crate::db::taken::Taken {
				ts,
				confidence: crate::db::taken::Confidence::Told,
			}),
			..Default::default()
		}
	}

	/// A view nobody has touched yet is the blank question's whole point:
	/// no filters, no folders, everything.
	#[test]
	fn a_totally_empty_membership_matches_everything() {
		let mut db = test_db();
		db.add(media(1, None, None), "john".into());
		db.add(media(2, Some(Arrival::dropped("b")), None), "john".into());
		let ask = |_: &[Filter]| -> Result<BTreeSet<MediaId>, String> { Ok(BTreeSet::new()) };
		let ids = db
			.resolve_membership("john", &Membership::default(), &ask)
			.unwrap();
		assert_eq!(
			ids.len(),
			2,
			"everything, per the blank question's contract"
		);
	}

	/// **A record the box can't describe is not a member yet** (2026-09-26).
	/// An ingest sends its content first and its paths last, so in between
	/// a record is bytes with no name and no place — a record still
	/// crossing. It counts in `facts/mine`'s `arriving` and the run rows'
	/// `crossing`; no question holds it, so no view's count, page or edge
	/// includes it, and it joins — count plus one, nothing else moving —
	/// the moment a tree leg names it. A drop carries its filename at the
	/// door and is never this; a nameless record that never arrived is not
	/// waiting on a leg either.
	#[test]
	fn a_nameless_ingest_is_crossing_and_joins_the_moment_it_is_named() {
		let mut db = test_db();
		let named = |id: u64, name: &str, arrival: Option<Arrival>| {
			let mut m = media(id, arrival, None);
			m.name = name.into();
			m
		};
		let drop = db
			.add(
				named(1, "photo.jpg", Some(Arrival::dropped("d1"))),
				"john".into(),
			)
			.rlock()
			.id;
		let landed = db
			.add(
				named(2, "run.mp4", Some(Arrival::ingested("r1"))),
				"john".into(),
			)
			.rlock()
			.id;
		let crossing = db
			.add(media(3, Some(Arrival::ingested("r1")), None), "john".into())
			.rlock()
			.id;
		let nameless_drop = db
			.add(media(4, Some(Arrival::dropped("d2")), None), "john".into())
			.rlock()
			.id;
		let old = db.add(media(5, None, None), "john".into()).rlock().id;

		let view = flat(Membership::default());
		let held = |db: &DB| db.resolve_view("john", &view, &no_ask()).unwrap();
		assert_eq!(
			held(&db),
			[drop, landed, nameless_drop, old].into(),
			"the crossing record is not a member: bytes are not a description"
		);
		assert_eq!(
			db.resolve_membership("john", &Membership::default(), &no_ask())
				.unwrap()
				.len(),
			4,
			"…and the count never includes one"
		);

		// The tree leg lands and names it: the same view, count plus one,
		// no other change.
		db.patch_with(
			crossing,
			Some("landed.txt".into()),
			None,
			None,
			false,
			"john",
		)
		.unwrap();
		assert_eq!(
			held(&db),
			[drop, landed, crossing, nameless_drop, old].into(),
			"the moment its leg names it, it joins"
		);
	}

	/// `all_of: [Arrival(Drop)]` is the arrival half of `added` — the
	/// tier's old meaning job, done as a filter over a provenance fact
	/// (the other half is `Counted(true)`, the hand's own verb).
	#[test]
	fn arrival_drop_matches_only_hand_drops() {
		let mut db = test_db();
		let dropped = db
			.add(media(1, Some(Arrival::dropped("b1")), None), "john".into())
			.rlock()
			.id;
		db.add(
			media(2, Some(Arrival::ingested("run1")), None),
			"john".into(),
		);
		db.add(media(3, None, None), "john".into());
		let membership = Membership {
			all_of: vec![Filter::Arrival(Arrived::Drop)],
			..Default::default()
		};
		let ask = |_: &[Filter]| -> Result<BTreeSet<MediaId>, String> { Ok(BTreeSet::new()) };
		let ids = db.resolve_membership("john", &membership, &ask).unwrap();
		assert_eq!(ids, [dropped].into());
	}

	/// A date range with only a floor is open-ended upward — "recent
	/// arrivals"'s own shape.
	#[test]
	fn date_range_is_inclusive_and_open_ended() {
		let mut db = test_db();
		let recent = db
			.add(media(1, None, Some(2_000)), "john".into())
			.rlock()
			.id;
		db.add(media(2, None, Some(500)), "john".into());
		db.add(media(3, None, None), "john".into()); // undated never matches a date range
		let membership = Membership {
			all_of: vec![Filter::DateRange {
				from: Some(1_000),
				to: None,
				within: None,
				clock: None,
			}],
			..Default::default()
		};
		let ask = |_: &[Filter]| -> Result<BTreeSet<MediaId>, String> { Ok(BTreeSet::new()) };
		let ids = db.resolve_membership("john", &membership, &ask).unwrap();
		assert_eq!(ids, [recent].into());
	}

	/// `none_of` is the fence's drag-out, built in: a label a person
	/// excludes never comes back even though it's a meaning filter lanli
	/// has to answer.
	#[test]
	fn none_of_excludes_a_meaning_match() {
		let mut db = test_db();
		let a = db.add(media(1, None, None), "john".into()).rlock().id;
		let b = db.add(media(2, None, None), "john".into()).rlock().id;
		let membership = Membership {
			none_of: vec![Filter::Label("spam".into())],
			..Default::default()
		};
		// lanli says `b` wears the "spam" label
		let ask = move |filters: &[Filter]| -> Result<BTreeSet<MediaId>, String> {
			assert_eq!(filters, [Filter::Label("spam".into())]);
			Ok([b].into())
		};
		let ids = db.resolve_membership("john", &membership, &ask).unwrap();
		assert_eq!(ids, [a].into());
	}

	/// The honesty line: a lanli that can't answer never degrades to the
	/// local-only match — the whole membership answers `Err`, not a
	/// plausible subset (`docs/kurji.md`, "What must not happen").
	#[test]
	fn a_down_lanli_is_honestly_absent_not_a_silent_subset() {
		let mut db = test_db();
		db.add(media(1, Some(Arrival::dropped("b")), None), "john".into());
		let membership = Membership {
			all_of: vec![
				Filter::Arrival(Arrived::Drop),
				Filter::Label("wedding".into()),
			],
			..Default::default()
		};
		let ask = |_: &[Filter]| -> Result<BTreeSet<MediaId>, String> {
			Err("lanli didn't answer".into())
		};
		let err = db
			.resolve_membership("john", &membership, &ask)
			.unwrap_err();
		assert!(err.contains("lanli"), "{err}");
	}

	/// A membership naming a folder and nothing else answers exactly the
	/// folder's members — not "everything", which the totally-empty rule
	/// would otherwise give it (`docs/kurji.md`'s `research/` example).
	#[test]
	fn folders_alone_answer_only_the_folder_not_everything() {
		let mut db = test_db();
		let a = db.add(media(1, None, None), "john".into()).rlock().id;
		db.add(media(2, None, None), "john".into()); // not in the folder
		let a_hash = db.get(a).unwrap().rlock().meta.b3().unwrap();
		let dir = db
			.tree_mut()
			.ensure_path(tree::Tree::root(), ["hosts", "laptop", "research"], "john")
			.unwrap();
		db.tree_mut()
			.upsert(
				dir,
				"paper.pdf",
				Stat {
					kind: EntryKind::File,
					blob: Some(a_hash),
					size: 1,
					mtime: 1,
					pool: None,
				},
				"john",
			)
			.unwrap();
		let membership = Membership {
			folders: vec!["hosts/laptop/research".into()],
			..Default::default()
		};
		let ask = |_: &[Filter]| -> Result<BTreeSet<MediaId>, String> { Ok(BTreeSet::new()) };
		let ids = db.resolve_membership("john", &membership, &ask).unwrap();
		assert_eq!(
			ids,
			[a].into(),
			"only what the folder holds, never the sibling"
		);
	}

	/// A folder path nobody has (a typo, a renamed dir) answers empty —
	/// never an error: a missing reference is a fact, not a failure.
	#[test]
	fn an_unknown_folder_answers_empty_not_an_error() {
		let db = test_db();
		let membership = Membership {
			folders: vec!["nope/nothing/here".into()],
			..Default::default()
		};
		let ask = |_: &[Filter]| -> Result<BTreeSet<MediaId>, String> { Ok(BTreeSet::new()) };
		let ids = db.resolve_membership("john", &membership, &ask).unwrap();
		assert!(ids.is_empty());
	}

	/// `folders_out` is `folders`' subtractive twin (`docs/room.md` §5):
	/// a record with a tree path under it sits outside the view entirely
	/// — off a blank question, off the groups' say-so, and even when
	/// `folders` let it in. The blank shortcut must not skip it.
	#[test]
	fn folders_out_subtracts_from_every_shape_of_the_question() {
		let mut db = test_db();
		let loose = db.add(media(1, None, None), "john".into()).rlock().id;
		let kept = db.add(media(2, None, None), "john".into()).rlock().id;
		let shut = db.add(media(3, None, None), "john".into()).rlock().id;
		let mut place = |dirs: [&str; 3], name: &str, id: MediaId| {
			let b3 = db.get(id).unwrap().rlock().meta.b3().unwrap();
			let dir = db
				.tree_mut()
				.ensure_path(tree::Tree::root(), dirs, "john")
				.unwrap();
			db.tree_mut()
				.upsert(
					dir,
					name,
					Stat {
						kind: EntryKind::File,
						blob: Some(b3),
						size: 1,
						mtime: 1,
						pool: None,
					},
					"john",
				)
				.unwrap();
		};
		place(["hosts", "laptop", "research"], "paper.pdf", kept);
		place(["hosts", "laptop", "builds"], "out.bin", shut);

		let resolve = |membership: &Membership| {
			db.resolve_membership("john", membership, &no_ask())
				.unwrap()
		};
		// A blank question: everything — minus the shut-out folder.
		let ids = resolve(&Membership {
			folders_out: vec!["hosts/laptop/builds".into()],
			..Default::default()
		});
		assert_eq!(ids, [loose, kept].into(), "everything but the folder");

		// Groups + folders_out: matched by the group, shut out by folder.
		let ids = resolve(&Membership {
			all_of: vec![Filter::Kind(KindFacet::Other)],
			folders_out: vec!["hosts/laptop/builds".into()],
			..Default::default()
		});
		assert_eq!(
			ids,
			[loose, kept].into(),
			"the subtraction has the last word"
		);

		// folders ∪ … minus folders_out: the union lets it in, the
		// subtraction still wins.
		let ids = resolve(&Membership {
			folders: vec!["hosts/laptop".into()],
			folders_out: vec!["hosts/laptop/builds".into()],
			..Default::default()
		});
		assert_eq!(ids, [kept].into(), "in by folder, out by folder — out");

		// …and an empty `folders_out` is exactly the old behaviour.
		let ids = resolve(&Membership {
			folders: vec!["hosts/laptop".into()],
			..Default::default()
		});
		assert_eq!(ids, [kept, shut].into());
	}

	/// An old membership blob has no `folders_out` key at all — it loads,
	/// means what it meant, and the field defaults empty.
	#[test]
	fn an_old_membership_without_folders_out_loads_unchanged() {
		let m: Membership = serde_json::from_value(serde_json::json!({
			"all_of": [{"type": "arrival", "value": "drop"}],
			"folders": ["hosts/laptop/research"],
		}))
		.unwrap();
		assert_eq!(m.all_of, vec![Filter::Arrival(Arrived::Drop)]);
		assert!(m.folders_out.is_empty());
	}

	/// A folder path that names no folder is refused at the door — never
	/// walked as the tree's own root (every record the tree names), and
	/// never read as "no list". The same rule `docs/room.md` §5's machine
	/// name that names no machine follows one level up, and each spelling
	/// is a corpus case (`config/view_membership_vectors.json`).
	#[test]
	fn a_folder_path_that_names_no_folder_is_refused_at_the_door() {
		for paths in [
			serde_json::json!([""]),
			serde_json::json!(["///"]),
			serde_json::json!(["hosts/laptop", ""]),
		] {
			for raw in [
				serde_json::json!({"folders": paths.clone()}),
				serde_json::json!({"folders_out": paths.clone()}),
			] {
				assert!(
					serde_json::from_value::<Membership>(raw.clone()).is_err(),
					"{raw} must not decode — it names the whole tree, never none"
				);
			}
		}
		// A trailing slash on a real path still decodes: the empty segments
		// the tree walk drops are its own tolerance, and only a path with
		// **nothing but** them is the root.
		let m: Membership = serde_json::from_value(serde_json::json!({
			"folders": ["hosts/laptop/research/"],
			"folders_out": ["hosts/laptop/cache/"],
		}))
		.unwrap();
		assert_eq!(m.folders, vec!["hosts/laptop/research/"]);
		assert_eq!(m.folders_out, vec!["hosts/laptop/cache/"]);
		// …and a missing list is still no list.
		let m: Membership = serde_json::from_value(serde_json::json!({})).unwrap();
		assert!(m.folders.is_empty() && m.folders_out.is_empty());
	}

	/// The starter set mints once, is a worked example (no code assumes it
	/// exists), and each starter reproduces its own doc'd definition.
	#[test]
	fn starters_mint_once_and_match_their_own_docs() {
		let mut db = test_db();
		let dropped = db
			.add(media(1, Some(Arrival::dropped("b1")), None), "john".into())
			.rlock()
			.id;
		db.add(
			Media {
				name: "stowed.bin".into(),
				counted: false,
				..media(2, Some(Arrival::ingested("run")), None)
			},
			"john".into(),
		);
		// A hand promotion: on the counter, which is the starter
		// question's other half.
		let promoted = db
			.add(
				Media {
					name: "promoted.jpg".into(),
					counted: true,
					..media(3, Some(Arrival::ingested("run")), None)
				},
				"john".into(),
			)
			.rlock()
			.id;

		// The home view is minted too — first, by `views_of`'s own order
		// — so the worked examples are the two starters, not the three
		// views a first ask answers with.
		let first = db.views_of("john");
		assert_eq!(first.len(), 3, "the library and the two worked examples");
		let names: Vec<&str> = first.iter().map(|v| v.name.as_str()).collect();
		assert!(names.contains(&"added"));
		assert!(names.contains(&"recent"));
		assert!(!names.contains(&"timeline"));
		let starters: Vec<&View> = first.iter().filter(|v| v.starter).collect();
		assert_eq!(starters.len(), 2, "the curated wings are the starters");
		assert!(starters.iter().all(|v| !v.root));

		// Asking again mints nothing new
		let second = db.views_of("john");
		assert_eq!(
			first.iter().map(|v| v.id).collect::<Vec<_>>(),
			second.iter().map(|v| v.id).collect::<Vec<_>>()
		);

		// `added` is drop-arrived **or** on the counter — the question the
		// starter always meant.
		let added = first.iter().find(|v| v.name == "added").unwrap();
		assert_eq!(added.membership, Membership {
			any_of: vec![Filter::Arrival(Arrived::Drop), Filter::Counted(true),],
			..Default::default()
		});
		let ask = |_: &[Filter]| -> Result<BTreeSet<MediaId>, String> { Ok(BTreeSet::new()) };
		let ids = db
			.resolve_membership("john", &added.membership, &ask)
			.unwrap();
		assert_eq!(
			ids,
			[dropped, promoted].into(),
			"the drop and the hand promotion, and nothing merely ingested"
		);

		// `recent` is the rolling thirty-day window, by date.
		let recent = first.iter().find(|v| v.name == "recent").unwrap();
		assert_eq!(recent.layout, Layout {
			shape: Shape::ByDate,
			name: NameScheme::Given,
		});
		assert_eq!(recent.membership, Membership {
			all_of: vec![Filter::DateRange {
				from: None,
				to: None,
				within: Some(Window::D30),
				clock: None,
			}],
			..Default::default()
		});

		// A starter deletes like any other, and nothing breaks
		db.delete_view(added.id, "john").unwrap();
		assert_eq!(db.views_of("john").len(), 2);
	}

	/// A stored starter as an older mint left it: `starter: true`, the name
	/// that mint carried, and a question of its own. Written straight to the
	/// record the way the mint itself writes one — no door mints an old name.
	fn stored_starter(
		db: &mut DB,
		owner: &str,
		name: &str,
		membership: Membership,
		layout: Layout,
	) -> View {
		let view = View {
			id: db.new_view_id(),
			name: name.into(),
			owner: owner.into(),
			membership,
			layout,
			order: Order::default(),
			clock: Clock::default(),
			fence: Fence::default(),
			edits: 0,
			created: get_secs(),
			starter: true,
			root: false,
		};
		db.persist_view(&view)
	}

	/// **The landed shape**: one mint, one list — `library`, `added`,
	/// `recent` — and a view is a view. Nothing marks a worked example
	/// beyond the home view's `root`, and nothing reads a stored view's
	/// past names: a blob that once carried the retired `starter` marker
	/// is an ordinary view under whatever name it was stored with.
	#[test]
	fn a_view_is_a_view_and_the_mint_is_three() {
		let mut db = test_db();
		let first = db.views_of("john");
		assert_eq!(
			first.len(),
			3,
			"the library and two worked examples: {first:?}"
		);
		let names: Vec<&str> = first.iter().map(|v| v.name.as_str()).collect();
		for expected in ["library", "added", "recent"] {
			assert!(
				names.contains(&expected),
				"{expected} missing from {names:?}"
			);
		}
		assert_eq!(first.iter().filter(|v| v.root).count(), 1, "one home view");
		for view in &first {
			let wire = serde_json::to_value(view).unwrap();
			assert!(
				wire.get("starter").is_none(),
				"a view is a view \u{2014} `root` is the only mark: {wire}"
			);
		}

		// A second ask mints nothing new.
		let again = db.views_of("john");
		assert_eq!(
			first.iter().map(|v| v.id).collect::<Vec<_>>(),
			again.iter().map(|v| v.id).collect::<Vec<_>>()
		);

		// An old box's data is simply not read: a blob that once carried
		// the starter marker is a view like any other, under its own name.
		let old: View = serde_json::from_value(serde_json::json!({
			"id": "babab_dabab_babab_dabab",
			"name": "added by hand",
			"owner": "john",
			"membership": {},
			"layout": {"shape": "flat", "name": "given"},
			"created": 7,
			"edits": 0,
			"starter": true,
		}))
		.expect("a blob with a word this build no longer has still loads");
		assert_eq!(old.name, "added by hand", "its name is its own");
		assert!(!old.root, "no blob gains a home view");
	}

	/// The ruling, fresh: the views a box mints for a person are exactly
	/// three — the room's own `library`, and the two worked examples, `added`
	/// and `recent`. `timeline` is not among them: the `by-date` layout stays
	/// a first-class capability, but the starter was only a worked example of
	/// it, and the set is three.
	#[test]
	fn a_fresh_box_mints_the_library_added_and_recent() {
		let mut db = test_db();
		let views = db.views_of("john");
		let names: Vec<&str> = views.iter().map(|v| v.name.as_str()).collect();
		assert_eq!(
			views.len(),
			3,
			"the library and two worked examples: {views:?}"
		);
		for expected in ["library", "added", "recent"] {
			assert!(
				names.contains(&expected),
				"{expected} missing from {names:?}"
			);
		}
		assert!(
			!names.contains(&"timeline"),
			"the set no longer mints the by-date starter: {names:?}"
		);
		assert_eq!(views.iter().filter(|v| v.starter).count(), 2);
		assert_eq!(views.iter().filter(|v| v.root).count(), 1);
	}

	/// The migration is a **rename in place**. A stored starter still
	/// carrying an old name — `added by hand`, `recent arrivals` — takes
	/// today's name and today's question at boot, keeping its id, its layout,
	/// its order, its clock and its fence. Delete-and-re-mint would never
	/// reach an existing box ([`DB::ensure_starters`] mints nothing once a
	/// person holds any view), and a re-mint would lose everything a person
	/// did to the view.
	#[test]
	fn an_old_boxs_starters_are_renamed_in_place() {
		let mut db = test_db();
		// The mints a box from before the rolling window / the counted
		// bridge can hold: `Arrival(Drop)` alone, and a frozen range.
		let added = stored_starter(
			&mut db,
			"john",
			"added by hand",
			Membership {
				all_of: vec![Filter::Arrival(Arrived::Drop)],
				..Default::default()
			},
			Layout {
				shape: Shape::Flat,
				name: NameScheme::Given,
			},
		);
		let recent = stored_starter(
			&mut db,
			"john",
			"recent arrivals",
			Membership {
				all_of: vec![Filter::DateRange {
					from: Some(1_000),
					to: None,
					within: None,
					clock: None,
				}],
				..Default::default()
			},
			Layout {
				shape: Shape::ByDate,
				name: NameScheme::Datetime,
			},
		);
		// A person's own touches on one of them.
		let mut touched = db.get_view(added.id, "john").unwrap();
		touched.order = Order::Closest;
		touched.clock = Clock::Mtime;
		touched.fence.in_ = vec![7u64.into()];
		let touched = db.persist_view(&touched);

		db.reconcile_starters();

		let kept = db.get_view(added.id, "john").unwrap();
		assert_eq!(kept.name, "added", "the old name is renamed, not left");
		assert_eq!(kept.id, added.id, "in place — the id survives");
		assert_eq!(kept.layout, touched.layout, "layout kept");
		assert_eq!(kept.order, touched.order, "order kept");
		assert_eq!(kept.clock, touched.clock, "clock kept");
		assert_eq!(kept.fence, touched.fence, "fence kept");
		assert_eq!(
			kept.membership,
			Membership {
				any_of: vec![Filter::Arrival(Arrived::Drop), Filter::Counted(true)],
				..Default::default()
			},
			"today's question, reconciled as the existing rule does"
		);
		assert_eq!(
			kept.edits,
			touched.edits + 1,
			"the rename and the reconcile are one write; everything a person did \
			 to the view is kept, and the generation moves like any other write"
		);
		assert!(kept.starter, "still a worked example");

		let kept = db.get_view(recent.id, "john").unwrap();
		assert_eq!(kept.name, "recent");
		assert_eq!(kept.id, recent.id);
		assert_eq!(kept.layout, recent.layout, "layout kept");
		assert_eq!(
			kept.membership,
			Membership {
				all_of: vec![Filter::DateRange {
					from: None,
					to: None,
					within: Some(Window::D30),
					clock: None,
				}],
				..Default::default()
			},
			"today's rolling window"
		);

		// The box held views, so nothing was minted beside them — only the
		// library the ask owes, and the two renamed starters.
		let views = db.views_of("john");
		assert_eq!(views.len(), 3, "{views:?}");
		assert!(
			views
				.iter()
				.all(|v| v.name != "added by hand" && v.name != "recent arrivals"),
			"no old name is left: {views:?}"
		);

		// A second pass finds nothing to do.
		db.reconcile_starters();
		db.reconcile_starters();
		assert_eq!(db.views_of("john"), views, "idempotent");
	}

	/// A starter the set no longer mints is **unmarked, never deleted**:
	/// `timeline` keeps its id, its name, its question and every touch a
	/// person gave it, loses only `starter: true`, and becomes an ordinary
	/// view — keepable, editable, deletable in one tap — that no later pass
	/// touches again. A fresh box never meets it.
	#[test]
	fn a_retired_starter_survives_unmarked_and_untouched() {
		let mut db = test_db();
		let question = Membership {
			all_of: vec![Filter::Kind(KindFacet::Image)],
			..Default::default()
		};
		let timeline =
			stored_starter(&mut db, "john", "timeline", question.clone(), Layout {
				shape: Shape::ByDate,
				name: NameScheme::Datetime,
			});
		let mut touched = db.get_view(timeline.id, "john").unwrap();
		touched.order = Order::Closest;
		touched.fence.out = vec![7u64.into()];
		let touched = db.persist_view(&touched);

		db.reconcile_starters();

		let kept = db.get_view(timeline.id, "john").unwrap();
		assert!(!kept.starter, "unmarked, not deleted");
		assert_eq!(kept.id, timeline.id, "kept whole");
		assert_eq!(kept.name, "timeline", "same name");
		assert_eq!(
			kept.membership, question,
			"same contents — nobody rewrote it"
		);
		assert_eq!(kept.layout, touched.layout);
		assert_eq!(kept.order, touched.order);
		assert_eq!(kept.fence, touched.fence);
		assert!(!kept.root);

		// The ask mints only the library: the owner already held a view, so
		// no starter comes back, retired or otherwise.
		let views = db.views_of("john");
		assert_eq!(
			views.len(),
			2,
			"the unmarked view and the library: {views:?}"
		);
		assert_eq!(views.iter().filter(|v| v.starter).count(), 0);

		// …and no later pass touches it again.
		db.reconcile_starters();
		db.reconcile_starters();
		assert_eq!(db.views_of("john"), views, "idempotent");
	}

	/// The boot pass is idempotent and scoped: after it has renamed,
	/// upgraded and unmarked, a second run — a restart, a racing caller —
	/// finds nothing to write; and a person's own views are outside it
	/// whether they share a starter's old name (`added by hand`), its new one
	/// (`added`) or the retired one (`timeline`).
	#[test]
	fn the_starters_boot_pass_is_idempotent_and_minds_only_starters() {
		let mut db = test_db();
		stored_starter(
			&mut db,
			"john",
			"added by hand",
			Membership::default(),
			Layout {
				shape: Shape::Flat,
				name: NameScheme::Given,
			},
		);
		stored_starter(&mut db, "john", "timeline", Membership::default(), Layout {
			shape: Shape::ByDate,
			name: NameScheme::Given,
		});
		let mine = db.create_view(
			"john".into(),
			"added by hand".into(),
			Membership {
				all_of: vec![Filter::Kind(KindFacet::Image)],
				..Default::default()
			},
			Layout {
				shape: Shape::Flat,
				name: NameScheme::Given,
			},
			Order::default(),
		);

		db.reconcile_starters();
		let settled = db.views_of("john");
		db.reconcile_starters();
		db.reconcile_starters();
		assert_eq!(db.views_of("john"), settled, "nothing left to do");

		let theirs = db.get_view(mine.id, "john").unwrap();
		assert_eq!(theirs, mine, "a person's own view is never migrated");
	}

	/// The home view (`docs/kurji.md`, "Where views are born, and live"):
	/// minted for every owner on their first ask, and exactly what its docs
	/// say it is — the blank question, flat, given names, newest first, no
	/// fence, no `starter` marker. Minted **before** the starter set, so on
	/// a fresh owner it is the oldest view (`created` carries whole
	/// seconds; a tie inside one second is real, and this test pins only
	/// the order of the mints, never a sort).
	#[test]
	fn the_home_view_is_minted_first_and_is_the_blank_question() {
		let mut db = test_db();
		let a = db.add(media(1, None, None), "john".into()).rlock().id;
		let b = db.add(media(2, None, None), "john".into()).rlock().id;

		let views = db.views_of("john");
		let home: Vec<&View> = views.iter().filter(|v| v.root).collect();
		assert_eq!(home.len(), 1, "exactly one home view: {views:?}");
		let home = home[0];
		assert_eq!(home.name, "library");
		assert_eq!(home.owner, "john");
		assert_eq!(home.membership, Membership::default(), "the blank question");
		assert_eq!(home.layout, Layout {
			shape: Shape::Flat,
			name: NameScheme::Given,
		});
		assert_eq!(home.order, Order::Newest);
		assert_eq!(home.fence, Fence::default());
		assert!(
			!home.starter,
			"no worked example \u{2014} no migration may rewrite it as one"
		);
		assert!(
			home.created
				<= views
					.iter()
					.filter(|v| v.starter)
					.map(|v| v.created)
					.min()
					.unwrap(),
			"minted before the starters, so it is the oldest view"
		);

		// The blank question means everything: both records, no filter.
		let ask = |_: &[Filter]| -> Result<BTreeSet<MediaId>, String> { Ok(BTreeSet::new()) };
		let ids = db
			.resolve_membership("john", &home.membership, &ask)
			.unwrap();
		assert_eq!(ids, [a, b].into(), "the library is the whole corpus");
	}

	/// The migration **is** the ordinary path: an existing box holds views
	/// and no home view, so the next ask mints exactly one and touches
	/// nothing else — no starter comes back, no existing view is promoted,
	/// and another owner's ask is their own.
	#[test]
	fn an_existing_box_gets_its_library_on_the_next_ask_and_nothing_else() {
		let mut db = test_db();
		let mine = db.create_view(
			"john".into(),
			"mine".into(),
			Membership {
				all_of: vec![Filter::Kind(KindFacet::Image)],
				..Default::default()
			},
			Layout {
				shape: Shape::ByDate,
				name: NameScheme::Datetime,
			},
			Order::Closest,
		);
		let theirs = db.create_view(
			"nina".into(),
			"hers".into(),
			Membership::default(),
			Layout {
				shape: Shape::Flat,
				name: NameScheme::Given,
			},
			Order::default(),
		);

		// The views are there and the home view is not: the one state the
		// read door must report as needing the write lock.
		assert!(
			db.views_of_read("john").is_none(),
			"views, but no library \u{2014} a mint is owed"
		);

		let views = db.views_of("john");
		assert_eq!(views.len(), 2, "mine and the library: {views:?}");
		assert_eq!(views.iter().filter(|v| v.root).count(), 1);
		assert_eq!(
			views.iter().filter(|v| v.starter).count(),
			0,
			"a box that already has views gets no worked examples back"
		);
		let kept = db.get_view(mine.id, "john").expect("the existing view");
		assert_eq!(kept.name, "mine");
		assert_eq!(kept.order, Order::Closest, "untouched, marker or no marker");
		assert_eq!(kept.membership, mine.membership);
		assert!(!kept.root, "an existing view is never promoted");

		// A second ask changes nothing.
		assert_eq!(db.views_of("john").len(), 2);
		assert_eq!(db.views_of_read("john").unwrap().len(), 2);

		// The other owner's ask is her own: her library, and her view only.
		let hers = db.views_of("nina");
		assert_eq!(hers.len(), 2, "hers and nina's library");
		assert!(hers.iter().any(|v| v.id == theirs.id));
		assert!(
			!views.iter().any(|v| v.owner == "nina"),
			"one owner's mint never reaches another's list"
		);
	}

	/// A person's own view may be named "library" — names are only
	/// trimmed, never unique (`views::clean_name`) — and that is theirs:
	/// the flag, never the name, is what makes a home view, so the room
	/// mints its own `library` beside it and leaves theirs alone. The two
	/// are distinguishable on the wire and theirs stays deletable.
	#[test]
	fn a_person_view_named_library_is_not_the_home_view() {
		let mut db = test_db();
		let membership = Membership {
			all_of: vec![Filter::Kind(KindFacet::Image)],
			..Default::default()
		};
		let theirs = db.create_view(
			"john".into(),
			"library".into(),
			membership.clone(),
			Layout {
				shape: Shape::Flat,
				name: NameScheme::Given,
			},
			Order::default(),
		);

		let views = db.views_of("john");
		assert_eq!(
			views.len(),
			2,
			"the room's library, and theirs — a person who already holds a view \
			 meets no worked examples: {views:?}"
		);
		let named: Vec<&View> = views.iter().filter(|v| v.name == "library").collect();
		assert_eq!(named.len(), 2, "duplicate names are allowed, and stay");
		let home = views.iter().find(|v| v.root).expect("the room's home view");
		assert_ne!(home.id, theirs.id, "theirs is not promoted");
		assert_eq!(home.membership, Membership::default());
		assert_eq!(
			db.get_view(theirs.id, "john").unwrap().membership,
			membership,
			"their view keeps its own question"
		);

		// The guard reads the flag, not the name: theirs deletes.
		db.delete_view(theirs.id, "john").unwrap();
		assert!(db.get_view(theirs.id, "john").is_none());
		assert!(db.get_view(home.id, "john").is_some());
	}

	/// The delete guard: the home view refuses with one sentence and
	/// nothing moves; a starter still deletes like any other; and a
	/// household that deleted everything else still has its library — the
	/// ask does not mint the starters back.
	#[test]
	fn the_home_view_refuses_delete_and_a_starter_still_goes() {
		let mut db = test_db();
		let views = db.views_of("john");
		let home = views
			.iter()
			.find(|v| v.root)
			.cloned()
			.expect("the home view");
		let starter = views.iter().find(|v| v.starter).cloned().unwrap();

		assert_eq!(
			db.delete_view(home.id, "john"),
			Err(HOME_VIEW_STAYS.into()),
			"the refusal is a sentence, not a no-op"
		);
		assert!(
			db.get_view(home.id, "john").is_some(),
			"a refused delete changes nothing"
		);
		assert_eq!(db.views_of("john").len(), 3);

		db.delete_view(starter.id, "john").unwrap();
		assert!(db.get_view(starter.id, "john").is_none());

		// Everything but the floor deleted: the library is the view set,
		// and it is still the one that cannot go.
		for v in db.views_of("john") {
			if !v.root {
				db.delete_view(v.id, "john").unwrap();
			}
		}
		let left = db.views_of("john");
		assert_eq!(left.len(), 1, "the library, alone: {left:?}");
		assert!(left[0].root && left[0].name == "library");
		assert_eq!(
			db.delete_view(left[0].id, "john"),
			Err(HOME_VIEW_STAYS.into())
		);
		assert_eq!(
			db.views_of("john").len(),
			1,
			"asking again mints no starters back"
		);
	}

	/// [`DB::views_of_read`]'s contract, exactly: `None` — never an empty
	/// `Vec` — when a mint is owed (nothing at all, **or** views with no
	/// home view), and a read that mints nothing. The second case is the
	/// migration's trigger, so it is pinned here rather than left to the
	/// door tests.
	#[test]
	fn views_of_read_says_none_only_when_a_mint_is_owed() {
		let mut db = test_db();
		assert!(
			db.views_of_read("john").is_none(),
			"nothing at all: a mint is owed"
		);
		let mine = db.create_view(
			"john".into(),
			"mine".into(),
			Membership::default(),
			Layout {
				shape: Shape::Flat,
				name: NameScheme::Given,
			},
			Order::default(),
		);
		assert!(
			db.views_of_read("john").is_none(),
			"views, no home view: still a mint owed"
		);
		assert!(
			db.get_view(mine.id, "john").is_some(),
			"reading minted nothing"
		);

		db.views_of("john");
		let read = db.views_of_read("john").expect("the mint is done");
		assert_eq!(read.len(), 2, "mine and the library");
		for _ in 0..4 {
			assert!(db.views_of_read("john").is_some());
		}
		assert_eq!(db.views_of("john").len(), 2, "no third view, ever");
	}

	/// Two callers asking at once, over the real lock pair the doors use
	/// (`views_of_read` under the read lock, `views_of` under the write
	/// one): eight threads race the same read-then-mint, and the write
	/// lock makes every loser find the library already minted. Idempotence
	/// is the check-is-the-mint shape, with no state between them.
	#[test]
	fn two_callers_asking_at_once_mint_one_library() {
		use std::sync::{Arc, RwLock};

		let db: Arc<RwLock<DB>> = Arc::new(RwLock::new(DB::default()));
		let mut callers = Vec::new();
		for _ in 0..8 {
			let db = db.clone();
			callers.push(std::thread::spawn(move || {
				// `views_list`'s own two lines, and the socket's — the read
				// guard dropped before the write one is asked for.
				let listed = db.rlock().views_of_read("john");
				match listed {
					Some(views) => views,
					None => db.wlock().views_of("john"),
				}
			}));
		}
		for caller in callers {
			caller.join().expect("no caller panics");
		}

		let views = db.rlock().views_of_read("john").expect("minted");
		assert_eq!(
			views.len(),
			3,
			"one library, two worked examples: {views:?}"
		);
		assert_eq!(
			views.iter().filter(|v| v.root).count(),
			1,
			"never two home views"
		);
		assert_eq!(views.iter().filter(|v| v.starter).count(), 2);
	}

	/// The marker's wire shape, both directions: a blob written before the
	/// field existed loads as no home view, and a home view serializes the
	/// flag out — which is exactly what `GET /kurji/views`, the socket's
	/// `views` sub and every spine blob carry (`View` derives serde
	/// plainly; the custom impls in this file are [`Filter`]'s and
	/// [`Scored`]'s).
	#[test]
	fn the_root_marker_rides_the_wire_and_an_old_blob_loads_without_it() {
		let old = serde_json::json!({
			"id": "babab_dabab_babab_dabab",
			"name": "mine",
			"owner": "john",
			"membership": {},
			"layout": {"shape": "flat", "name": "given"},
			"created": 7,
			"edits": 0,
			"starter": false,
		});
		let view: View = serde_json::from_value(old).expect("an old view blob loads");
		assert!(!view.root, "absent means false: no blob gains a home view");
		assert_eq!(
			view.clock,
			Clock::Taken,
			"absent clock means taken, what every view meant before the field"
		);
		// …and a blob that names one keeps it.
		let named = serde_json::json!({
			"id": "babab_dabab_babab_dabab",
			"name": "mine",
			"owner": "john",
			"membership": {},
			"layout": {"shape": "flat", "name": "given"},
			"created": 7,
			"clock": "mtime",
		});
		let named: View = serde_json::from_value(named).expect("a clocked view blob loads");
		assert_eq!(named.clock, Clock::Mtime);

		let mut db = test_db();
		let home = db
			.views_of("john")
			.into_iter()
			.find(|v| v.root)
			.expect("the minted home view");
		let wire = serde_json::to_value(&home).unwrap();
		assert_eq!(wire["root"], serde_json::json!(true));
		assert_eq!(wire["name"], serde_json::json!("library"));
		// …and it round-trips: the flag survives the blob it rides in.
		let back: View = serde_json::from_value(wire).unwrap();
		assert!(back.root);
	}

	/// Ownership is checked on every door: a stranger can't read, edit or
	/// delete someone else's view by guessing its id.
	#[test]
	fn a_views_doors_are_owner_scoped() {
		let mut db = test_db();
		let view = db.create_view(
			"john".into(),
			"mine".into(),
			Membership::default(),
			Layout {
				shape: Shape::Flat,
				name: NameScheme::Given,
			},
			Order::default(),
		);
		assert!(db.get_view(view.id, "mallory").is_none());
		assert!(
			db.edit_view(view.id, "mallory", Edit {
				name: Some("stolen".into()),
				..Default::default()
			})
			.is_err()
		);
		assert!(db.delete_view(view.id, "mallory").is_err());
		assert!(
			db.get_view(view.id, "john").is_some(),
			"untouched by the refused attempts"
		);
	}

	/// Create/edit/delete round-trip through the DB's own storage, no
	/// spine attached (the savefile-era shape every unit test uses).
	#[test]
	fn create_edit_delete_round_trip() {
		let mut db = test_db();
		let view = db.create_view(
			"john".into(),
			"quick".into(),
			Membership::default(),
			Layout {
				shape: Shape::Flat,
				name: NameScheme::Given,
			},
			Order::default(),
		);
		assert!(!view.starter);
		let (edited, wrote) = db
			.edit_view(view.id, "john", Edit {
				name: Some("quicker".into()),
				membership: Some(Membership {
					all_of: vec![Filter::Kind(KindFacet::Image)],
					..Default::default()
				}),
				..Default::default()
			})
			.unwrap();
		assert!(wrote, "a rename is a real edit");
		assert_eq!(edited.name, "quicker");
		assert_eq!(edited.layout.shape, Shape::Flat, "untouched field stays");
		db.delete_view(view.id, "john").unwrap();
		assert!(db.get_view(view.id, "john").is_none());
	}

	/// The audit's first loss, at the store: two clones of one view, one
	/// `PATCH`; the other sends the `edits` it still holds → refused with
	/// [`VIEW_MOVED`], and the newer membership is intact. The membership
	/// door never looked at the version before this — it assigned
	/// `membership` wholesale, and the stale write replaced the newer
	/// question silently.
	#[test]
	fn a_stale_patch_refuses_instead_of_replacing_a_newer_question() {
		let mut db = test_db();
		let view = db.create_view(
			"john".into(),
			"mine".into(),
			Membership::default(),
			Layout {
				shape: Shape::Flat,
				name: NameScheme::Given,
			},
			Order::default(),
		);
		let held = view.edits; // the generation both tabs hold

		// One tab re-asks the question…
		let (newer, wrote) = db
			.edit_view(view.id, "john", Edit {
				at: Some(held),
				membership: Some(Membership {
					all_of: vec![Filter::Kind(KindFacet::Image)],
					..Default::default()
				}),
				..Default::default()
			})
			.unwrap();
		assert!(wrote, "a re-asked question is a real edit");
		assert_eq!(newer.edits, held + 1);

		// …the other, still holding the old generation, sends its own.
		let why = db
			.edit_view(view.id, "john", Edit {
				at: Some(held),
				membership: Some(Membership {
					all_of: vec![Filter::Kind(KindFacet::Video)],
					..Default::default()
				}),
				..Default::default()
			})
			.unwrap_err();
		assert_eq!(why, VIEW_MOVED);
		let stored = db.get_view(view.id, "john").unwrap();
		assert_eq!(
			stored.membership.all_of,
			vec![Filter::Kind(KindFacet::Image)],
			"the newer question is intact"
		);
		assert_eq!(stored.edits, held + 1, "a refused write writes nothing");

		// Asking again from the generation now held lands.
		let (landed, wrote) = db
			.edit_view(view.id, "john", Edit {
				at: Some(stored.edits),
				membership: Some(Membership {
					all_of: vec![Filter::Kind(KindFacet::Video)],
					..Default::default()
				}),
				..Default::default()
			})
			.unwrap();
		assert!(wrote, "a changed question is a real edit");
		assert_eq!(
			landed.membership.all_of,
			vec![Filter::Kind(KindFacet::Video)],
			"a write from the question it now holds is not stale"
		);
	}

	/// An older client knows nothing of `at`, and its `PATCH` still lands —
	/// it means exactly what every `PATCH` meant before the field existed:
	/// last-writer-wins, making no claim about what the writer holds. (The
	/// version guard is a claim; a writer that holds nothing can't be
	/// refused.)
	#[test]
	fn a_patch_without_at_still_lands_like_it_always_did() {
		let mut db = test_db();
		let view = db.create_view(
			"john".into(),
			"mine".into(),
			Membership::default(),
			Layout {
				shape: Shape::Flat,
				name: NameScheme::Given,
			},
			Order::default(),
		);
		let (landed, wrote) = db
			.edit_view(view.id, "john", Edit {
				membership: Some(Membership {
					all_of: vec![Filter::Kind(KindFacet::Image)],
					..Default::default()
				}),
				..Default::default()
			})
			.unwrap();
		assert!(wrote, "a changed question is a real edit");
		assert_eq!(landed.membership.all_of, vec![Filter::Kind(
			KindFacet::Image
		)]);
		assert_eq!(
			landed.edits, 2,
			"`create_view` landed at 1, this PATCH at 2"
		);
	}

	/// A save that asks for exactly what the record already holds is **no
	/// write**: nothing is persisted, the generation stays where it is, and
	/// a second tab's `at` stays valid — the spurious `VIEW_MOVED` an
	/// unchanged autosave used to hand a concurrent tab for a question
	/// nobody had changed. The comparison is structural, on the decoded
	/// values; a body that names no field at all asks for nothing too.
	#[test]
	fn an_unchanged_patch_writes_nothing_and_leaves_the_generation() {
		let mut db = test_db();
		let view = db.create_view(
			"john".into(),
			"mine".into(),
			Membership::default(),
			flat(Membership::default()).layout,
			Order::default(),
		);
		let held = view.edits;

		let (same, wrote) = db
			.edit_view(view.id, "john", Edit {
				at: Some(held),
				name: Some("mine".into()),
				membership: Some(Membership::default()),
				layout: Some(flat(Membership::default()).layout),
				order: Some(Order::default()),
				clock: Some(Clock::default()),
			})
			.unwrap();
		assert!(!wrote, "an unchanged save is not a write");
		assert_eq!(same.edits, held, "an unchanged save moves nothing");
		assert_eq!(db.get_view(view.id, "john").unwrap().edits, held);

		// A body with no fields at all asks for nothing either.
		let (empty, wrote) = db
			.edit_view(view.id, "john", Edit {
				at: Some(held),
				..Default::default()
			})
			.unwrap();
		assert!(!wrote, "no fields, no write");
		assert_eq!(empty.edits, held, "no fields, no write");
	}

	/// …and the tab that was asking all along is not refused for that
	/// untouched save: an unchanged `PATCH` from a second tab does not move
	/// the generation, so the first tab's next real write — from the
	/// generation it still holds — lands.
	#[test]
	fn an_unchanged_save_does_not_refuse_the_other_tabs_next_write() {
		let mut db = test_db();
		let view = db.create_view(
			"john".into(),
			"mine".into(),
			Membership::default(),
			flat(Membership::default()).layout,
			Order::default(),
		);
		let held = view.edits;

		// Tab B's 800 ms autosave: the question it holds, unchanged.
		let (_, wrote) = db
			.edit_view(view.id, "john", Edit {
				at: Some(held),
				membership: Some(Membership::default()),
				..Default::default()
			})
			.unwrap();
		assert!(!wrote, "the untouched autosave is not a write");

		// Tab A's real write, from the generation both tabs were shown.
		let (landed, wrote) = db
			.edit_view(view.id, "john", Edit {
				at: Some(held),
				membership: Some(Membership {
					all_of: vec![Filter::Kind(KindFacet::Image)],
					..Default::default()
				}),
				..Default::default()
			})
			.unwrap();
		assert!(wrote, "a changed question is a real edit");
		assert_eq!(landed.membership.all_of, vec![Filter::Kind(
			KindFacet::Image
		)]);
		assert_eq!(landed.edits, held + 1, "tab A was not refused");
	}

	// ── the fence (seam 3) ──────────────────────────────────────────────

	fn flat(membership: Membership) -> View {
		View {
			id: Default::default(),
			name: "test".into(),
			owner: "john".into(),
			membership,
			order: Order::default(),
			clock: Clock::default(),
			layout: Layout {
				shape: Shape::Flat,
				name: NameScheme::Given,
			},
			fence: Fence::default(),
			edits: 0,
			created: 0,
			starter: false,
			root: false,
		}
	}

	fn no_ask() -> impl Fn(&[Filter]) -> Result<BTreeSet<MediaId>, String> {
		|_: &[Filter]| Ok(BTreeSet::new())
	}
	fn no_tell() -> impl Fn(&[String], &Told) -> Result<(), String> {
		|_: &[String], _: &Told| Ok(())
	}

	/// **The question is the whole rule** — the owner's ruling, at its
	/// sharpest. A `fence.in_` entry is the record of a told (the undo
	/// takes the entry back; the person's sentence stands as its own
	/// record); it is not a membership claim exempt from the filters. A
	/// view whose question matches nothing answers nothing, whatever the
	/// fence remembers.
	#[test]
	fn a_fence_in_entry_never_widens_a_question_that_matches_nothing() {
		let mut db = test_db();
		let id = db.add(media(1, None, None), "john".into()).rlock().id;
		let view = db.create_view(
			"john".into(),
			"dogs".into(),
			Membership {
				all_of: vec![Filter::Label("dog".into())],
				..Default::default()
			},
			flat(Membership::default()).layout,
			Order::default(),
		);
		// A drop whose told is on record — the fence holds it, the way it
		// holds every drop-in.
		let (view, refused) = db
			.fence_commit("john", view.id, None, &[id], &[], &[], &[])
			.unwrap();
		assert!(refused.is_empty());
		assert_eq!(view.fence.in_, vec![id]);
		// The question still answers nothing (no lanli here says "dog"),
		// so the view holds nothing: the fence entry is a record, never a
		// way around the filters.
		assert!(
			db.resolve_view("john", &view, &no_ask())
				.unwrap()
				.is_empty(),
			"a fence entry must not put a record in a view its question denies"
		);
	}

	/// The same rule with a partial match in play: two records fenced in,
	/// a question that answers one — the view holds the answered one, and
	/// only that one.
	#[test]
	fn a_fence_in_entry_cannot_add_what_the_question_doesnt_match() {
		let mut db = test_db();
		let matched = db
			.add(media(1, Some(Arrival::dropped("b1")), None), "john".into())
			.rlock()
			.id;
		let other = db
			.add(media(2, Some(Arrival::ingested("r1")), None), "john".into())
			.rlock()
			.id;
		let view = db.create_view(
			"john".into(),
			"hand".into(),
			Membership {
				all_of: vec![Filter::Arrival(Arrived::Drop)],
				..Default::default()
			},
			flat(Membership::default()).layout,
			Order::default(),
		);
		let (view, _) = db
			.fence_commit("john", view.id, None, &[matched, other], &[], &[], &[])
			.unwrap();
		assert_eq!(view.fence.in_, vec![matched, other], "both are recorded");
		assert_eq!(
			db.resolve_view("john", &view, &no_ask()).unwrap(),
			[matched].into(),
			"and only the one the question answers is in"
		);
	}

	/// …and the ruling takes nothing away from the drops that were always
	/// true: a record the question already satisfies lands, is `added`,
	/// and is in the view.
	#[test]
	fn a_drop_the_question_already_answers_still_lands() {
		let mut db = test_db();
		let id = db
			.add(media(1, Some(Arrival::dropped("b1")), None), "john".into())
			.rlock()
			.id;
		let view = db.create_view(
			"john".into(),
			"hand".into(),
			Membership {
				all_of: vec![Filter::Arrival(Arrived::Drop)],
				..Default::default()
			},
			flat(Membership::default()).layout,
			Order::default(),
		);
		let (view, result) = db
			.fence_view("john", view.id, &[id], &[], &no_tell(), &no_ask())
			.unwrap();
		assert_eq!(result.added, vec![id], "{:?}", result.refused);
		assert_eq!(view.fence.in_, vec![id]);
		assert!(
			db.resolve_view("john", &view, &no_ask())
				.unwrap()
				.contains(&id),
			"the question was already true; the drop is in"
		);
	}

	/// `added` is a claim about the *view*, not about the fence: a drop
	/// whose told is said and whose fence entry is written is still
	/// refused in words when the question leaves it out — and the told is
	/// **not** unsaid. The fence entry is the record of what the person
	/// did; `unin` is the verb that takes it back, and this door is not a
	/// second one.
	#[test]
	fn an_added_id_the_question_leaves_out_is_refused_honestly() {
		let mut db = test_db();
		let id = db.add(media(1, None, None), "john".into()).rlock().id;

		// Case one: the question denies on a meaning `none_of` — there is
		// nothing to tell, and the fence entry is the only record.
		let view = db.create_view(
			"john".into(),
			"no dogs".into(),
			Membership {
				none_of: vec![Filter::Label("dog".into())],
				..Default::default()
			},
			flat(Membership::default()).layout,
			Order::default(),
		);
		let dog = |f: &[Filter]| -> Result<BTreeSet<MediaId>, String> {
			assert_eq!(f, [Filter::Label("dog".into())]);
			Ok([id].into())
		};
		let (view, result) = db
			.fence_view("john", view.id, &[id], &[], &no_tell(), &dog)
			.unwrap();
		assert!(
			result.added.is_empty(),
			"the question denies it: {:?}",
			result.added
		);
		assert_eq!(view.fence.in_, vec![id], "the fence entry is written");
		assert_eq!(result.refused.len(), 1);
		assert_eq!(result.refused[0].id, id);
		assert_eq!(result.refused[0].why, ON_RECORD_NOT_HELD);

		// Case two: a told *is* said (the `all_of` half) while the
		// `none_of` half still denies — the sentence stays said, the
		// entry stays written, and the membership claim is refused.
		let view = db.create_view(
			"john".into(),
			"wedding, no dogs".into(),
			Membership {
				all_of: vec![Filter::Label("wedding".into())],
				none_of: vec![Filter::Label("dog".into())],
				..Default::default()
			},
			flat(Membership::default()).layout,
			Order::default(),
		);
		let calls: std::cell::RefCell<Vec<Told>> = Default::default();
		let tell = |_: &[String], told: &Told| -> Result<(), String> {
			calls.borrow_mut().push(told.clone());
			Ok(())
		};
		let denied = |f: &[Filter]| -> Result<BTreeSet<MediaId>, String> {
			if f == [Filter::Label("dog".into())] {
				Ok([id].into())
			} else {
				Ok(BTreeSet::new())
			}
		};
		let (view, result) = db
			.fence_view("john", view.id, &[id], &[], &tell, &denied)
			.unwrap();
		assert_eq!(calls.borrow().len(), 1, "the wedding told is said");
		assert_eq!(view.fence.in_, vec![id], "and its entry is written");
		assert!(result.added.is_empty(), "{:?}", result.added);
		assert_eq!(result.refused[0].why, ON_RECORD_NOT_HELD);
		assert_eq!(
			db.get_view(view.id, "john").unwrap().fence.in_,
			vec![id],
			"nothing here unsays the told or erases the entry"
		);

		// …and this door may not report a denial it can't prove: an ask
		// that won't answer leaves the id `added`.
		let view = db.create_view(
			"john".into(),
			"no dogs either".into(),
			Membership {
				none_of: vec![Filter::Label("dog".into())],
				..Default::default()
			},
			flat(Membership::default()).layout,
			Order::default(),
		);
		let deaf = |_: &[Filter]| -> Result<BTreeSet<MediaId>, String> {
			Err("lanli didn't answer.".into())
		};
		let (_, result) = db
			.fence_view("john", view.id, &[id], &[], &no_tell(), &deaf)
			.unwrap();
		assert_eq!(result.added, vec![id], "no proof, no refusal");
	}

	/// The seam's gate, half one: a drag-out always works, for a filter
	/// kind that isn't even in the membership, and the view's next fresh
	/// resolution (a "re-sweep") still leaves it out — `fence.out` is
	/// view-owned, not a one-time patch to the current page.
	#[test]
	fn a_drag_out_always_works_and_survives_a_resweep() {
		let mut db = test_db();
		let id = db
			.add(media(1, Some(Arrival::dropped("b1")), None), "john".into())
			.rlock()
			.id;
		let view = db.create_view(
			"john".into(),
			"hand".into(),
			Membership {
				all_of: vec![Filter::Arrival(Arrived::Drop)],
				..Default::default()
			},
			flat(Membership::default()).layout,
			Order::default(),
		);
		let ask = no_ask();
		assert!(
			db.resolve_view("john", &view, &ask).unwrap().contains(&id),
			"in before the drag-out"
		);
		let (view, result) = db
			.fence_view("john", view.id, &[], &[id], &no_tell(), &no_ask())
			.unwrap();
		assert!(result.added.is_empty());
		assert!(result.refused.is_empty());
		assert_eq!(view.fence.out, vec![id]);
		// A fresh resolution — the "re-sweep" — still leaves it out
		let view = db.get_view(view.id, "john").unwrap();
		assert!(!db.resolve_view("john", &view, &ask).unwrap().contains(&id));
	}

	/// …and it can be taken back. A drag-out's undo is **erasure**: the
	/// `fence.out` entry goes and the record returns on the membership's
	/// own terms. It is emphatically not "drop it back in", which on a
	/// meaning view writes a told the person never said — so `unout`
	/// leaves no told behind, and `unin` mirrors it on the other list.
	#[test]
	fn unout_and_unin_erase_the_fence_instead_of_asserting_a_told() {
		let mut db = test_db();
		let id = db
			.add(media(1, Some(Arrival::dropped("b1")), None), "john".into())
			.rlock()
			.id;
		let view = db.create_view(
			"john".into(),
			"hand".into(),
			Membership {
				all_of: vec![Filter::Arrival(Arrived::Drop)],
				..Default::default()
			},
			flat(Membership::default()).layout,
			Order::default(),
		);
		let ask = no_ask();

		let (view, refused) = db
			.fence_commit("john", view.id, None, &[], &[id], &[], &[])
			.unwrap();
		assert!(refused.is_empty());
		assert_eq!(view.fence.out, vec![id]);
		assert!(!db.resolve_view("john", &view, &ask).unwrap().contains(&id));

		// Never mind.
		let (view, refused) = db
			.fence_commit("john", view.id, None, &[], &[], &[], &[id])
			.unwrap();
		assert!(refused.is_empty());
		assert!(view.fence.out.is_empty(), "the drag-out is erased");
		assert!(
			view.fence.in_.is_empty(),
			"and not swapped for an assertion the person never made"
		);
		assert!(
			db.resolve_view("john", &view, &ask).unwrap().contains(&id),
			"back on the membership's own terms"
		);

		// The mirror: `unin` takes a drop-in's entry back off `fence.in_`.
		let (view, refused) = db
			.fence_commit("john", view.id, None, &[id], &[], &[], &[])
			.unwrap();
		assert!(refused.is_empty());
		assert_eq!(view.fence.in_, vec![id]);
		let (view, refused) = db
			.fence_commit("john", view.id, None, &[], &[], &[id], &[])
			.unwrap();
		assert!(refused.is_empty());
		assert!(view.fence.in_.is_empty(), "the drop-in entry is erased");
		assert!(view.fence.out.is_empty(), "and it is not a drag-out either");

		// An erasure survives the round trip — it is the stored view that
		// changed, not one caller's copy.
		let stored = db.get_view(view.id, "john").unwrap();
		assert!(stored.fence.in_.is_empty() && stored.fence.out.is_empty());
	}

	/// The seam's gate, half two, verbatim: an undated drop into a
	/// date-range view refuses politely — one sentence, the field it
	/// needs, never a silent no-op.
	#[test]
	fn an_undated_drop_into_a_date_range_view_refuses_politely() {
		let mut db = test_db();
		let id = db.add(media(1, None, None), "john".into()).rlock().id;
		let view = db.create_view(
			"john".into(),
			"recent".into(),
			Membership {
				all_of: vec![Filter::DateRange {
					from: Some(1_000),
					to: None,
					within: None,
					clock: None,
				}],
				..Default::default()
			},
			flat(Membership::default()).layout,
			Order::default(),
		);
		let (view, result) = db
			.fence_view("john", view.id, &[id], &[], &no_tell(), &no_ask())
			.unwrap();
		assert!(result.added.is_empty());
		assert_eq!(result.refused.len(), 1);
		assert_eq!(
			result.refused[0].why,
			"I don't know when this is from. Give it a date and it lands."
		);
		assert!(view.fence.in_.is_empty(), "never a silent no-op write");
	}

	/// The fence's two phases, made honest (S2). A plan is decided about
	/// the view **as it was** — under a read lock the caller then drops,
	/// because the tolds go over the wire with none held — so a view that
	/// moved in the gap refuses the commit instead of applying a plan that
	/// was about a different question. Nothing is written, the sentence
	/// says what to do, and asking again works.
	#[test]
	fn a_stale_fence_plan_refuses_instead_of_applying() {
		let mut db = test_db();
		let id = db
			.add(media(1, Some(Arrival::dropped("b1")), None), "john".into())
			.rlock()
			.id;
		let view = db.create_view(
			"john".into(),
			"hand".into(),
			Membership {
				all_of: vec![Filter::Arrival(Arrived::Drop)],
				..Default::default()
			},
			flat(Membership::default()).layout,
			Order::default(),
		);
		let plan = db.fence_plan("john", view.id, &[id]).unwrap();
		assert_eq!(plan.drops.len(), 1);

		// …and while the tolds were in flight, the person re-asked the
		// question from another tab.
		db.edit_view(view.id, "john", Edit {
			membership: Some(Membership {
				all_of: vec![Filter::Kind(KindFacet::Image)],
				..Default::default()
			}),
			..Default::default()
		})
		.unwrap();

		let why = db
			.fence_commit("john", view.id, Some(plan.at), &[id], &[id], &[], &[])
			.unwrap_err();
		assert_eq!(why, "The view moved while we were asking — try again.");
		let stored = db.get_view(view.id, "john").unwrap();
		assert!(
			stored.fence.in_.is_empty() && stored.fence.out.is_empty(),
			"a refused commit writes nothing at all"
		);

		// Asking again, against the view as it now is, lands.
		let plan = db.fence_plan("john", view.id, &[id]).unwrap();
		let (view, refused) = db
			.fence_commit("john", view.id, Some(plan.at), &[id], &[], &[], &[])
			.unwrap();
		assert!(refused.is_empty());
		assert_eq!(view.fence.in_, vec![id]);
	}

	/// Taking something back is never stale. A drag-out planned against a
	/// view that has since moved still lands: `at` guards the *adding*
	/// half — a told is aimed at the question the plan read — while
	/// `fence.out` is the view's own record, and refusing it left the
	/// person's drag-out silently unapplied.
	#[test]
	fn a_stale_drag_out_still_lands() {
		let mut db = test_db();
		let id = db.add(media(1, None, None), "john".into()).rlock().id;
		let view = db.create_view(
			"john".into(),
			"mine".into(),
			Membership::default(),
			flat(Membership::default()).layout,
			Order::default(),
		);
		let at = view.edits;

		// While the drag was in flight, another tab renamed the view.
		db.edit_view(view.id, "john", Edit {
			at: Some(at),
			name: Some("renamed".into()),
			..Default::default()
		})
		.unwrap();

		let (view, refused) = db
			.fence_commit("john", view.id, Some(at), &[], &[id], &[], &[])
			.unwrap();
		assert!(refused.is_empty(), "{refused:?}");
		assert_eq!(view.fence.out, vec![id], "the drag-out lands anyway");
		assert_eq!(db.get_view(view.id, "john").unwrap().fence.out, vec![id]);
	}

	/// …and `unin` takes a drop-in's entry back off `fence.in_` whatever the
	/// view's generation has become: a question another tab moved on is no
	/// reason to make a person keep a fence entry they took back.
	#[test]
	fn a_stale_undo_of_a_drop_in_still_lands() {
		let mut db = test_db();
		let id = db.add(media(1, None, None), "john".into()).rlock().id;
		let view = db.create_view(
			"john".into(),
			"mine".into(),
			Membership::default(),
			flat(Membership::default()).layout,
			Order::default(),
		);
		// A drop-in on record.
		let (view, refused) = db
			.fence_commit("john", view.id, None, &[id], &[], &[], &[])
			.unwrap();
		assert!(refused.is_empty());
		let at = view.edits;

		db.edit_view(view.id, "john", Edit {
			at: Some(at),
			name: Some("renamed".into()),
			..Default::default()
		})
		.unwrap();

		let (view, refused) = db
			.fence_commit("john", view.id, Some(at), &[], &[], &[id], &[])
			.unwrap();
		assert!(refused.is_empty(), "{refused:?}");
		assert!(view.fence.in_.is_empty(), "the undo lands anyway");
	}

	/// …and `unout` erases a drag-out the same way: an erasure addresses the
	/// fence's own record, not the question, so the moved generation passes
	/// it through.
	#[test]
	fn a_stale_undo_of_a_drag_out_still_lands() {
		let mut db = test_db();
		let id = db.add(media(1, None, None), "john".into()).rlock().id;
		let view = db.create_view(
			"john".into(),
			"mine".into(),
			Membership::default(),
			flat(Membership::default()).layout,
			Order::default(),
		);
		let (view, refused) = db
			.fence_commit("john", view.id, None, &[], &[id], &[], &[])
			.unwrap();
		assert!(refused.is_empty());
		let at = view.edits;

		db.edit_view(view.id, "john", Edit {
			at: Some(at),
			name: Some("renamed".into()),
			..Default::default()
		})
		.unwrap();

		let (view, refused) = db
			.fence_commit("john", view.id, Some(at), &[], &[], &[], &[id])
			.unwrap();
		assert!(refused.is_empty(), "{refused:?}");
		assert!(view.fence.out.is_empty(), "the undo lands anyway");
	}

	/// The guard still owns the **adding** half, and a call that adds is
	/// refused whole — its erasing ids included: the tolds were aimed at the
	/// question the plan read, and half-applying a plan decided about the
	/// old question is the silent lie the guard exists to prevent.
	#[test]
	fn a_stale_commit_that_adds_is_refused_whole() {
		let mut db = test_db();
		let mine = db.add(media(1, None, None), "john".into()).rlock().id;
		let other = db.add(media(2, None, None), "john".into()).rlock().id;
		let view = db.create_view(
			"john".into(),
			"mine".into(),
			Membership::default(),
			flat(Membership::default()).layout,
			Order::default(),
		);
		let at = view.edits;
		db.edit_view(view.id, "john", Edit {
			at: Some(at),
			name: Some("renamed".into()),
			..Default::default()
		})
		.unwrap();

		// Added ids alone…
		let why = db
			.fence_commit("john", view.id, Some(at), &[mine], &[], &[], &[])
			.unwrap_err();
		assert_eq!(why, VIEW_MOVED);
		assert!(
			db.get_view(view.id, "john").unwrap().fence.in_.is_empty(),
			"nothing written"
		);

		// …and mixed with an erasure: the whole call refuses.
		let why = db
			.fence_commit("john", view.id, Some(at), &[mine], &[other], &[], &[])
			.unwrap_err();
		assert_eq!(why, VIEW_MOVED);
		let stored = db.get_view(view.id, "john").unwrap();
		assert!(
			stored.fence.in_.is_empty() && stored.fence.out.is_empty(),
			"a refused call writes neither half"
		);
	}

	/// A drag-out writes an entry that outlives every re-sweep, so it is
	/// checked the way a drop-in always was: an id that isn't the asker's
	/// never lands, because an entry for a row they never had would sit
	/// there subtracting nothing forever. The undoing verbs answer for
	/// themselves too — "there was nothing to take back" is a real
	/// answer, and a silent one would leave a toast claiming an undo that
	/// never happened.
	#[test]
	fn fence_ids_that_arent_yours_dont_land() {
		let mut db = test_db();
		let mine = db.add(media(1, None, None), "john".into()).rlock().id;
		let theirs = db.add(media(2, None, None), "mallory".into()).rlock().id;
		let nobodys: MediaId = 99u64.into();
		let view = db.create_view(
			"john".into(),
			"mine".into(),
			Membership::default(),
			flat(Membership::default()).layout,
			Order::default(),
		);

		let (stored, refused) = db
			.fence_commit(
				"john",
				view.id,
				None,
				&[],
				&[mine, theirs, nobodys],
				&[],
				&[],
			)
			.unwrap();
		assert_eq!(stored.fence.out, vec![mine], "only the one that is his");
		let why = |id: MediaId| {
			refused
				.iter()
				.find(|r| r.id == id)
				.map(|r| r.why.as_str())
				.unwrap_or("")
		};
		assert_eq!(why(theirs), "That's not yours to take out.");
		assert_eq!(why(nobodys), "That's not yours to take out.");
		assert_eq!(refused.len(), 2, "and the one that landed says nothing");

		// The undoing verbs, against the list they actually erase from.
		let (stored, refused) = db
			.fence_commit("john", view.id, None, &[], &[], &[mine], &[theirs])
			.unwrap();
		assert_eq!(stored.fence.out, vec![mine], "neither undo touched it");
		assert_eq!(refused.len(), 2);
		assert!(
			refused
				.iter()
				.all(|r| r.why == "Nothing to take back there — it already isn't set."),
			"{refused:?}"
		);

		// …and the drop-in half was owner-checked all along.
		let plan = db.fence_plan("john", view.id, &[theirs]).unwrap();
		assert_eq!(
			plan.drops[0].as_ref().unwrap_err().why,
			"That's not yours to add."
		);
	}

	/// Neither side of a fence grows forever ([`FENCE_CAP`]). A view
	/// holding all it can says so, one sentence naming the way out,
	/// instead of appending to a vector nothing ever trims — and the
	/// drop-in half decides it at *plan* time, so an id that can't land
	/// never costs the person a sentence in their own voice.
	#[test]
	fn a_full_fence_says_so_instead_of_growing() {
		let mut db = test_db();
		let id = db.add(media(1, None, None), "john".into()).rlock().id;
		let mut view = flat(Membership {
			all_of: vec![Filter::Label("wedding".into())],
			..Default::default()
		});
		view.fence.in_ = (0..FENCE_CAP as u64).map(|i| (i + 1_000).into()).collect();
		view.fence.out = (0..FENCE_CAP as u64)
			.map(|i| (i + 100_000).into())
			.collect();
		let view = db.persist_view(&view);

		let plan = db.fence_plan("john", view.id, &[id]).unwrap();
		assert_eq!(
			plan.drops[0].as_ref().unwrap_err().why,
			"This view is holding all the hand-picks it can — take one out first."
		);

		let (stored, refused) = db
			.fence_commit("john", view.id, Some(plan.at), &[], &[id], &[], &[])
			.unwrap();
		assert_eq!(refused.len(), 1);
		assert_eq!(
			refused[0].why,
			"This view is holding all the taken-outs it can — put one back first."
		);
		assert_eq!(stored.fence.out.len(), FENCE_CAP, "not one past it");
	}

	/// Asking for the same drop twice is asking once: it is planned once,
	/// so it costs one sentence and not two, and the fence holds one
	/// entry either way.
	#[test]
	fn a_fence_verb_asked_twice_lands_once() {
		let mut db = test_db();
		let id = db
			.add(media(1, Some(Arrival::dropped("b1")), None), "john".into())
			.rlock()
			.id;
		let view = db.create_view(
			"john".into(),
			"hand".into(),
			Membership {
				all_of: vec![Filter::Arrival(Arrived::Drop)],
				..Default::default()
			},
			flat(Membership::default()).layout,
			Order::default(),
		);
		let plan = db.fence_plan("john", view.id, &[id, id]).unwrap();
		assert_eq!(plan.drops.len(), 1, "planned once, so told once");

		let (view, refused) = db
			.fence_commit("john", view.id, Some(plan.at), &[id, id], &[], &[], &[])
			.unwrap();
		assert!(refused.is_empty());
		assert_eq!(view.fence.in_, vec![id], "and one entry, not two");

		let plan = db.fence_plan("john", view.id, &[]).unwrap();
		let (view, refused) = db
			.fence_commit("john", view.id, Some(plan.at), &[], &[id, id], &[], &[])
			.unwrap();
		assert!(refused.is_empty(), "{refused:?}");
		assert_eq!(view.fence.out, vec![id]);
		assert!(view.fence.in_.is_empty(), "the other list gave it up");
	}

	/// A `kind` filter is provenance-adjacent: a told can't change what a
	/// file *is*, so a drop refuses, naming both sides.
	#[test]
	fn a_kind_mismatch_refuses_naming_what_it_is_and_what_the_view_wants() {
		let mut db = test_db();
		let mut doc = media(1, Some(Arrival::dropped("b1")), None);
		doc.meta._type = "application/pdf".into();
		let id = db.add(doc, "john".into()).rlock().id;
		let view = db.create_view(
			"john".into(),
			"photos".into(),
			Membership {
				all_of: vec![Filter::Kind(KindFacet::Image)],
				..Default::default()
			},
			flat(Membership::default()).layout,
			Order::default(),
		);
		let (_, result) = db
			.fence_view("john", view.id, &[id], &[], &no_tell(), &no_ask())
			.unwrap();
		assert_eq!(result.added.len(), 0);
		let why = &result.refused[0].why;
		assert!(why.contains("document"), "{why}");
		assert!(why.contains("photos"), "{why}");
	}

	/// `arrival` is a fact kurji keeps, never a told's to rewrite.
	#[test]
	fn an_arrival_mismatch_refuses_plainly() {
		let mut db = test_db();
		let id = db
			.add(media(1, Some(Arrival::ingested("r1")), None), "john".into())
			.rlock()
			.id;
		let view = db.create_view(
			"john".into(),
			"hand".into(),
			Membership {
				all_of: vec![Filter::Arrival(Arrived::Drop)],
				..Default::default()
			},
			flat(Membership::default()).layout,
			Order::default(),
		);
		let (_, result) = db
			.fence_view("john", view.id, &[id], &[], &no_tell(), &no_ask())
			.unwrap();
		assert_eq!(
			result.refused[0].why,
			"That's how it arrived; I can't rewrite that."
		);
	}

	/// Label/event/person are tellable: a drop-in writes the told, as the
	/// person, and `fence.in_` records it — the view holds the record
	/// exactly when the told made the question true, never because the
	/// fence exempts it from the question.
	#[test]
	fn label_person_event_drops_write_a_told_and_land_when_the_question_answers() {
		let mut db = test_db();
		let id = db.add(media(1, None, None), "john".into()).rlock().id;
		let view = db.create_view(
			"john".into(),
			"wedding".into(),
			Membership {
				all_of: vec![Filter::Label("wedding".into())],
				..Default::default()
			},
			flat(Membership::default()).layout,
			Order::default(),
		);
		// A librarian that writes the told down as it is said — the real
		// lanli reads `/correct` at once, so its next answer knows.
		let answers: std::cell::RefCell<MeaningAnswers> = Default::default();
		let calls: std::cell::RefCell<Vec<(Vec<String>, Told)>> = Default::default();
		let tell = |b3s: &[String], told: &Told| -> Result<(), String> {
			calls.borrow_mut().push((b3s.to_vec(), told.clone()));
			answers
				.borrow_mut()
				.push((Filter::Label("wedding".into()), [(id, 1.0)].into()));
			Ok(())
		};
		let ask = |f: &[Filter]| -> Result<BTreeSet<MediaId>, String> {
			Ok(
				answers
					.borrow()
					.iter()
					.find(|(seen, _)| std::slice::from_ref(seen) == f)
					.map(|(_, scores)| scores.keys().copied().collect())
					.unwrap_or_default(),
			)
		};
		assert!(
			!db.resolve_view("john", &view, &ask).unwrap().contains(&id),
			"not a member before the drop"
		);
		let (view, result) = db
			.fence_view("john", view.id, &[id], &[], &tell, &ask)
			.unwrap();
		assert_eq!(result.added, vec![id], "{:?}", result.refused);
		assert!(result.refused.is_empty());
		assert_eq!(view.fence.in_, vec![id], "the drop is recorded");
		let told = calls.borrow();
		assert_eq!(told.len(), 1);
		assert_eq!(told[0].1.text, "This wears the wedding label.");
		assert_eq!(
			told[0].1.label.as_deref(),
			Some("wedding"),
			"the label rides across as a label — the words alone are not \
			 something `POST /lanli/resolve {{label}}` can ever find again"
		);
		assert!(
			db.resolve_view("john", &view, &ask).unwrap().contains(&id),
			"the told made the question true: the view holds it"
		);
		// …and the fence alone never does: an ask that hasn't seen the
		// told leaves the record out, fence entry or no.
		assert!(
			!db
				.resolve_view("john", &view, &no_ask())
				.unwrap()
				.contains(&id),
			"the fence is the record of the told, not an exemption from the question"
		);
	}

	/// …and a person or an event rides across **structured**, exactly as
	/// a label does. A composed sentence alone ("Rosa is in this one.")
	/// only ever becomes meaning on a box with a model configured; on
	/// every other box the drop would join *this* view's fence and
	/// nothing else in the house would ever agree —
	/// `POST /lanli/resolve {person: "Rosa"}` wouldn't find it, search
	/// wouldn't, another view wouldn't.
	#[test]
	fn a_person_and_an_event_drop_ride_across_structured_not_just_as_words() {
		let said = |filter: Filter| -> Told {
			let mut db = test_db();
			let id = db.add(media(1, None, None), "john".into()).rlock().id;
			let view = db.create_view(
				"john".into(),
				"meaning".into(),
				Membership {
					all_of: vec![filter],
					..Default::default()
				},
				flat(Membership::default()).layout,
				Order::default(),
			);
			let calls: std::cell::RefCell<Vec<Told>> = Default::default();
			let tell = |_: &[String], told: &Told| -> Result<(), String> {
				calls.borrow_mut().push(told.clone());
				Ok(())
			};
			// The told made the question true — the answer the real
			// lanli's next interpretation gives.
			let known = |_: &[Filter]| -> Result<BTreeSet<MediaId>, String> { Ok([id].into()) };
			let (_, result) = db
				.fence_view("john", view.id, &[id], &[], &tell, &known)
				.unwrap();
			assert_eq!(result.added, vec![id], "{:?}", result.refused);

			calls.borrow().first().cloned().expect("one told said")
		};

		let person = said(Filter::Person("Rosa".into()));
		assert_eq!(person.text, "Rosa is in this one.");
		assert_eq!(
			person.person.as_deref(),
			Some("Rosa"),
			"the person rides across as a person, not only as words"
		);
		assert_eq!(person.event, None);
		assert_eq!(person.label, None);

		let event = said(Filter::Event("Rosa's wedding".into()));
		assert_eq!(event.text, "This belongs to the Rosa's wedding event.");
		assert_eq!(
			event.event.as_deref(),
			Some("Rosa's wedding"),
			"the event rides across as an event, not only as words"
		);
		assert_eq!(event.person, None);
		assert_eq!(event.label, None);

		// …and that is exactly what goes on the wire to lanli.
		assert_eq!(
			correct_body(&["b3".to_string()], &person),
			serde_json::json!({
				"b3s": ["b3"],
				"text": "Rosa is in this one.",
				"person": "Rosa",
			})
		);
		assert_eq!(
			correct_body(&["b3".to_string()], &event),
			serde_json::json!({
				"b3s": ["b3"],
				"text": "This belongs to the Rosa's wedding event.",
				"event": "Rosa's wedding",
			})
		);
	}

	/// An `any_of` group is the person's own "either of these" — so a
	/// drop into one may never pick which. A filter the record already
	/// satisfies wins wherever it sits in the group (nothing to tell); a
	/// lone tellable one is not a choice and lands; two or more and the
	/// door refuses, naming them, because writing "this wears the dog
	/// label" onto a cat is putting words in the person's mouth.
	#[test]
	fn an_any_of_drop_never_picks_the_word_for_you() {
		let drop_into = |any_of: Vec<Filter>, arrival: Option<Arrival>| {
			let mut db = test_db();
			let id = db.add(media(1, arrival, None), "john".into()).rlock().id;
			let view = db.create_view(
				"john".into(),
				"either".into(),
				Membership {
					any_of,
					..Default::default()
				},
				flat(Membership::default()).layout,
				Order::default(),
			);
			let calls: std::cell::RefCell<Vec<Told>> = Default::default();
			let known = |_: &[Filter]| -> Result<BTreeSet<MediaId>, String> { Ok([id].into()) };
			let (_, result) = {
				let tell = |_: &[String], told: &Told| -> Result<(), String> {
					calls.borrow_mut().push(told.clone());
					Ok(())
				};
				db.fence_view("john", view.id, &[id], &[], &tell, &known)
					.unwrap()
			};
			(result, calls.into_inner())
		};

		let (result, said) = drop_into(
			vec![Filter::Label("dog".into()), Filter::Label("cat".into())],
			None,
		);
		assert!(said.is_empty(), "nothing said on the person's behalf");
		assert_eq!(
			result.refused.first().map(|r| r.why.as_str()),
			Some("Which is it — dog or cat? Tag it and it lands."),
			"the refusal names the choice instead of making it"
		);

		// A filter the record already satisfies wins wherever it sits —
		// the group is true already, so there is nothing to tell.
		let (result, said) = drop_into(
			vec![Filter::Label("dog".into()), Filter::Arrival(Arrived::Drop)],
			Some(Arrival::dropped("b1")),
		);
		assert!(result.refused.is_empty(), "{:?}", result.refused);
		assert_eq!(result.added.len(), 1);
		assert!(said.is_empty(), "already true — nothing to say: {said:?}");

		// One tellable filter is not a choice: it lands, like `all of`.
		let (result, said) = drop_into(vec![Filter::Label("dog".into())], None);
		assert!(result.refused.is_empty(), "{:?}", result.refused);
		assert_eq!(said.len(), 1);
		assert_eq!(said[0].label.as_deref(), Some("dog"));
	}

	/// Free text is never invertible — a search hit isn't a sentence
	/// anyone said — and the refusal offers the door that works: tagging.
	#[test]
	fn a_text_filter_drop_refuses_offering_a_tag_instead() {
		let mut db = test_db();
		let id = db.add(media(1, None, None), "john".into()).rlock().id;
		let view = db.create_view(
			"john".into(),
			"cake".into(),
			Membership {
				all_of: vec![Filter::Text("cake".into())],
				..Default::default()
			},
			flat(Membership::default()).layout,
			Order::default(),
		);
		let (_, result) = db
			.fence_view("john", view.id, &[id], &[], &no_tell(), &no_ask())
			.unwrap();
		let why = &result.refused[0].why;
		assert!(why.contains("can't put words in it"), "{why}");
		assert!(why.contains("cake"), "{why}");
	}

	/// Folders-by-reference are entered by a real `mv`, the user's own
	/// verb — not this door's, so a folder-only view refuses a drop
	/// instead of quietly accepting an id the folder never held.
	#[test]
	fn a_folder_only_view_refuses_a_drop_a_move_is_the_verb() {
		let mut db = test_db();
		let id = db.add(media(1, None, None), "john".into()).rlock().id;
		let view = db.create_view(
			"john".into(),
			"research".into(),
			Membership {
				folders: vec!["hosts/laptop/research".into()],
				..Default::default()
			},
			flat(Membership::default()).layout,
			Order::default(),
		);
		let (_, result) = db
			.fence_view("john", view.id, &[id], &[], &no_tell(), &no_ask())
			.unwrap();
		assert!(result.added.is_empty());
		assert!(result.refused[0].why.contains("folder"));
	}

	/// A stranger can't fence a view that isn't theirs.
	#[test]
	fn a_strangers_fence_refuses_the_whole_view() {
		let mut db = test_db();
		let view = db.create_view(
			"john".into(),
			"mine".into(),
			Membership::default(),
			flat(Membership::default()).layout,
			Order::default(),
		);
		assert!(
			db.fence_view("mallory", view.id, &[], &[], &no_tell(), &no_ask())
				.is_err()
		);
	}

	/// An id you don't own can't be dropped into your own view either.
	#[test]
	fn an_id_you_dont_own_cannot_be_dropped_in() {
		let mut db = test_db();
		let theirs = db.add(media(1, None, None), "mallory".into()).rlock().id;
		let view = db.create_view(
			"john".into(),
			"mine".into(),
			Membership::default(),
			flat(Membership::default()).layout,
			Order::default(),
		);
		let (_, result) = db
			.fence_view("john", view.id, &[theirs], &[], &no_tell(), &no_ask())
			.unwrap();
		assert!(result.added.is_empty());
		assert_eq!(result.refused[0].id, theirs);
	}

	/// The starters' boot reconcile, table-driven: a stored starter still
	/// carrying an older mint of its question gets today's, and a person's
	/// own view of the same name and question is left exactly alone —
	/// rewriting that one would answer something they didn't ask.
	/// Idempotent.
	#[test]
	fn reconcile_starters_upgrades_old_mints_and_touches_nothing_else() {
		// The mints a box from before the rolling window / the counted
		// bridge can hold: the frozen absolute range, `Arrival(Drop)` alone
		let old_mints = [
			("added", Membership {
				all_of: vec![Filter::Arrival(Arrived::Drop)],
				..Default::default()
			}),
			("recent", Membership {
				all_of: vec![Filter::DateRange {
					from: Some(1_000),
					to: None,
					within: None,
					clock: None,
				}],
				..Default::default()
			}),
		];
		let mut db = test_db();
		db.ensure_starters("john");
		let mut views = vec![];
		for (name, old) in &old_mints {
			// Freeze the stored starter back to the mint this box holds
			let mut starter = db
				.views_of("john")
				.into_iter()
				.find(|v| v.name == *name)
				.unwrap();
			starter.membership = old.clone();
			db.persist_view(&starter);
			// A hand-made view of the person's own — same name and same
			// question, but no starter, so no migration may touch it
			let mine = db.create_view(
				"john".into(),
				(*name).into(),
				old.clone(),
				flat(Membership::default()).layout,
				Order::default(),
			);
			views.push((starter.id, mine.id));
		}

		db.reconcile_starters();

		for ((name, old), (starter, mine)) in old_mints.iter().zip(&views) {
			let today = DB::starter_set()
				.into_iter()
				.find(|(n, ..)| n == name)
				.unwrap()
				.1;
			assert_eq!(
				db.get_view(*starter, "john").unwrap().membership,
				today,
				"the stored {name} starter gets today's question"
			);
			assert_eq!(
				db.get_view(*mine, "john").unwrap().membership,
				*old,
				"a person's own {name} is their question — untouched"
			);
		}

		// Idempotent: a second pass has nothing left to rewrite.
		db.reconcile_starters();
		for ((name, ..), (starter, _)) in old_mints.iter().zip(&views) {
			let today = DB::starter_set()
				.into_iter()
				.find(|(n, ..)| n == name)
				.unwrap()
				.1;
			assert_eq!(
				db.get_view(*starter, "john").unwrap().membership,
				today,
				"a second reconcile leaves the {name} starter where it is"
			);
		}
	}

	/// The counter flip is the record's own fact now: it moves no fence
	/// entry, and the `added` starter reads it through its own question —
	/// `Counted(true)` lets the promotion in, and stowing it again drops it
	/// out.
	#[test]
	fn put_on_the_counter_moves_no_fence_and_the_question_reads_it() {
		let mut db = test_db();
		let id = db
			.add(
				Media {
					name: "promoted.jpg".into(),
					counted: false,
					..media(1, Some(Arrival::ingested("r1")), None)
				},
				"john".into(),
			)
			.rlock()
			.id;
		let starter = db
			.views_of("john")
			.into_iter()
			.find(|v| v.name == "added")
			.unwrap();
		let ask = no_ask();
		assert!(
			!db
				.resolve_view("john", &starter, &ask)
				.unwrap()
				.contains(&id),
			"stowed before the flip"
		);

		db.put_on_the_counter(id, true, "john").unwrap();
		let view = db.get_view(starter.id, "john").unwrap();
		assert!(view.fence.in_.is_empty(), "the flip writes no fence");
		assert!(
			db.resolve_view("john", &view, &ask).unwrap().contains(&id),
			"on the counter, in the view"
		);

		db.put_on_the_counter(id, false, "john").unwrap();
		let view = db.get_view(starter.id, "john").unwrap();
		assert!(view.fence.out.is_empty(), "and none on the way back");
		assert!(
			!db.resolve_view("john", &view, &ask).unwrap().contains(&id),
			"back in the attic, out of the view"
		);
	}

	/// A drop into the `added` starter reads both halves of its question:
	/// the arrival half is already true for a dropped record, so nothing is
	/// told and it lands; an attic ingest gets the `Counted` refusal, naming
	/// the verb that works ([`DB::put_on_the_counter`]).
	#[test]
	fn a_drop_into_added_reads_both_halves_of_its_question() {
		let mut db = test_db();
		let dropped = db
			.add(media(1, Some(Arrival::dropped("b1")), None), "john".into())
			.rlock()
			.id;
		let stowed = db
			.add(
				Media {
					counted: false,
					..media(2, Some(Arrival::ingested("r1")), None)
				},
				"john".into(),
			)
			.rlock()
			.id;
		let starter = db
			.views_of("john")
			.into_iter()
			.find(|v| v.name == "added")
			.unwrap();
		let calls: std::cell::RefCell<Vec<Told>> = Default::default();
		let tell = |_: &[String], told: &Told| -> Result<(), String> {
			calls.borrow_mut().push(told.clone());
			Ok(())
		};

		let (view, result) = db
			.fence_view("john", starter.id, &[dropped], &[], &tell, &no_ask())
			.unwrap();
		assert_eq!(result.added, vec![dropped], "{:?}", result.refused);
		assert!(result.refused.is_empty(), "{:?}", result.refused);
		assert!(
			calls.borrow().is_empty(),
			"the arrival half is already true — nothing to tell"
		);
		assert!(
			db.resolve_view("john", &view, &no_ask())
				.unwrap()
				.contains(&dropped)
		);

		let (_, result) = db
			.fence_view("john", starter.id, &[stowed], &[], &tell, &no_ask())
			.unwrap();
		assert!(result.added.is_empty(), "the attic half refuses it");
		assert_eq!(
			result.refused[0].why,
			"That's in the attic. Put it on the counter and it'll show up here."
		);
	}

	// ── the honesty line ─────────────────────────────────────────────────

	/// A date just past the range's edge — within the band — counts as
	/// close; one thirty days out doesn't.
	#[test]
	fn view_edge_counts_a_date_just_past_the_bound_as_close() {
		let mut db = test_db();
		let in_range = db
			.add(media(1, None, Some(2_000)), "john".into())
			.rlock()
			.id;
		let near = db.add(media(2, None, Some(999)), "john".into()).rlock().id;
		let far = db
			.add(
				media(3, None, Some(1_000 - 40 * 24 * 60 * 60)),
				"john".into(),
			)
			.rlock()
			.id;
		let view = db.create_view(
			"john".into(),
			"recent".into(),
			Membership {
				all_of: vec![Filter::DateRange {
					from: Some(1_000),
					to: None,
					within: None,
					clock: None,
				}],
				..Default::default()
			},
			flat(Membership::default()).layout,
			Order::default(),
		);
		let edge = db.view_edge("john", &view, &no_ask()).unwrap();
		assert_eq!(edge.in_, Some(1));
		assert!(!edge.near.contains(&in_range), "already in, not near");
		assert!(edge.near.contains(&near), "one second inside the band");
		assert!(!edge.near.contains(&far), "thirty days out is not a band");
		assert_eq!(edge.close, Some(1));
	}

	/// A label's near-miss is a plain text hit lanli's broader search
	/// already reaches, that the exact label match doesn't cover — one
	/// extra ask, no new lanli door.
	#[test]
	fn view_edge_label_near_via_a_weaker_text_hit() {
		let mut db = test_db();
		let tagged = db.add(media(1, None, None), "john".into()).rlock().id;
		let mentioned = db.add(media(2, None, None), "john".into()).rlock().id;
		let unrelated = db.add(media(3, None, None), "john".into()).rlock().id;
		let view = db.create_view(
			"john".into(),
			"wedding".into(),
			Membership {
				all_of: vec![Filter::Label("wedding".into())],
				..Default::default()
			},
			flat(Membership::default()).layout,
			Order::default(),
		);
		let ask = move |filters: &[Filter]| -> Result<BTreeSet<MediaId>, String> {
			match filters {
				[Filter::Label(l)] if l == "wedding" => Ok([tagged].into()),
				[Filter::Text(t)] if t == "wedding" => Ok([tagged, mentioned].into()),
				_ => Ok(BTreeSet::new()),
			}
		};
		let edge = db.view_edge("john", &view, &ask).unwrap();
		assert_eq!(edge.in_, Some(1), "tagged is in");
		assert_eq!(edge.near, vec![mentioned]);
		assert!(!edge.near.contains(&unrelated));
	}

	/// The honesty line never fabricates a count when lanli can't answer.
	#[test]
	fn view_edge_is_honestly_absent_when_lanli_cant_answer() {
		let db = test_db();
		let view = flat(Membership {
			all_of: vec![Filter::Label("wedding".into())],
			..Default::default()
		});
		let ask = |_: &[Filter]| -> Result<BTreeSet<MediaId>, String> {
			Err("lanli didn't answer".into())
		};
		assert!(db.view_edge("john", &view, &ask).is_err());
	}

	// ── the grammar the builder wanted (2026-09-08) ─────────────────────

	/// **The wire doesn't move.** Every spelling a view blob could hold
	/// before this seam reads back as the same filter and means the same
	/// thing — that is the whole of "an old view blob loads and means what
	/// it meant", and it is what makes five new variants safe to add.
	#[test]
	fn every_old_wire_spelling_still_loads_and_means_what_it_meant() {
		let old = serde_json::json!([
			{"type": "kind", "value": "image"},
			{"type": "kind", "value": "other"},
			{"type": "date_range", "value": {"from": 1000, "to": 2000}},
			{"type": "arrival", "value": "drop"},
			{"type": "batch", "value": "b1"},
			{"type": "label", "value": "dog"},
			{"type": "person", "value": "rosa"},
			{"type": "event", "value": "wedding"},
			{"type": "text", "value": "cake"},
			{"type": "counted", "value": true},
		]);
		let read: Vec<Filter> = serde_json::from_value(old.clone()).unwrap();
		assert_eq!(read, vec![
			Filter::Kind(KindFacet::Image),
			Filter::Kind(KindFacet::Other),
			Filter::DateRange {
				from: Some(1000),
				to: Some(2000),
				within: None,
				clock: None,
			},
			Filter::Arrival(Arrived::Drop),
			Filter::Batch("b1".into()),
			Filter::Label("dog".into()),
			Filter::Person("rosa".into()),
			Filter::Event("wedding".into()),
			Filter::Text("cake".into()),
			Filter::Counted(true),
		]);
		// …and back out unchanged: a bare word stays a bare word, and the
		// two new date keys never appear unless someone set them.
		assert_eq!(serde_json::to_value(&read).unwrap(), old);

		// The words *nested* inside a known filter, likewise: every spelling
		// this build knows still maps to the same variant and writes the same
		// bytes — the fixture `an_unknown_window_keeps_its_words` is the other
		// direction, where the word isn't ours.
		for (wire, filter) in [
			(
				r#"{"type":"date_range","value":{"within":"90d","clock":"mtime"}}"#,
				Filter::DateRange {
					from: None,
					to: None,
					within: Some(Window::D90),
					clock: Some(Clock::Mtime),
				},
			),
			(
				r#"{"type":"kind","value":"code"}"#,
				Filter::Kind(KindFacet::Code),
			),
			(
				r#"{"type":"label","value":{"name":"dog","min":"maybe"}}"#,
				Filter::Label(Scored {
					name: "dog".into(),
					min: Some(Detent::Maybe),
				}),
			),
			(
				r#"{"type":"shelf","value":"tuck"}"#,
				Filter::Shelf(Scored {
					name: ShelfFacet::Tuck,
					min: None,
				}),
			),
		] {
			let read: Filter = serde_json::from_str(wire).unwrap();
			assert_eq!(read, filter, "{wire}");
			assert_eq!(serde_json::to_string(&read).unwrap(), wire, "{wire}");
		}

		// The layout's old spellings, likewise.
		for (wire, shape) in [
			("\"flat\"", Shape::Flat),
			("\"by-date\"", Shape::ByDate),
			("\"by-person\"", Shape::ByPerson),
			("\"by-kind\"", Shape::ByKind),
			("{\"group-by\":\"dog\"}", Shape::GroupBy("dog".into())),
		] {
			let read: Shape = serde_json::from_str(wire).unwrap();
			assert_eq!(read, shape, "{wire}");
			assert_eq!(serde_json::to_string(&read).unwrap(), wire);
		}

		// A view with no `order` at all is `newest`, which is what every
		// view was before the field existed.
		let view: View = serde_json::from_value(serde_json::json!({
			"id": ViewId::default(), "name": "old", "owner": "john",
			"membership": {}, "layout": {"shape": "flat", "name": "given"},
			"created": 1,
		}))
		.unwrap();
		assert_eq!(view.order, Order::Newest);
	}

	/// **The same rule, one word in.** `Filter::Unknown` keeps a whole
	/// question it can't read; this is the other half — a word this build
	/// can't read *inside* one it can. The enums' `from`/`into` are the
	/// wire, and the unknown arm used to answer the literal `"unknown"`
	/// (`_ => Unknown`, `Unknown => "unknown"`), so the first write through
	/// an older box rewrote every owner's window and clock into a word
	/// nobody wrote. It keeps its spelling now, byte for byte.
	#[test]
	fn an_unknown_window_keeps_its_words() {
		let raw = r#"{"type":"date_range","value":{"within":"45d","clock":"sundial"}}"#;
		let read: Filter = serde_json::from_str(raw).unwrap();
		assert_eq!(
			serde_json::to_string(&read).unwrap(),
			raw,
			"a window and a clock this build can't read round-trip as the words \
			 they came in as"
		);
		assert!(
			read.unreadable().is_some(),
			"and the filter still answers honest-absent, never a silent everything"
		);

		// One level up: a newer box's view rides through an older one, the
		// nested words included. (`layout.name` is a *known* scheme here on
		// purpose — a view with a word no catch-all covers fails to decode,
		// which is `db::spine`'s `an_undecodable_view_survives_a_later_write`.)
		let view = serde_json::json!({
			"id": ViewId::default(),
			"name": "newer",
			"owner": "john",
			"membership": {"all_of": [serde_json::from_str::<serde_json::Value>(raw).unwrap()]},
			"layout": {"shape": "spiral", "name": "given"},
			"created": 1,
		});
		let read: View = serde_json::from_value(view).unwrap();
		let back = serde_json::to_value(&read).unwrap();
		assert_eq!(
			back["membership"]["all_of"][0],
			serde_json::from_str::<serde_json::Value>(raw).unwrap(),
			"the words inside the view ride it exactly"
		);
		assert_eq!(
			back["layout"]["shape"],
			serde_json::json!("spiral"),
			"and a layout this build can't read keeps its spelling too"
		);
	}

	/// **The forward-compat rule** (`docs/kurji.md`): a filter type this
	/// build doesn't know reads as [`Filter::Unknown`], never resolves
	/// vacuously true, and answers honest-absent — it does not quietly
	/// match everything, and it does not take its view down.
	#[test]
	fn an_unknown_filter_type_is_honestly_absent_never_vacuously_true() {
		let raw = serde_json::json!({"type": "hologram", "value": {"seed": 7}});
		let f: Filter = serde_json::from_value(raw.clone()).unwrap();
		assert_eq!(f, Filter::Unknown(raw.clone()));
		assert!(f.unreadable().is_some(), "it says why, in a sentence");
		assert_eq!(
			serde_json::to_value(&f).unwrap(),
			raw,
			"and it goes back to disk exactly as it came — an older box \
			 passing a newer view through costs a person nothing"
		);

		let mut db = test_db();
		db.add(media(1, None, None), "john".into());
		let membership = Membership {
			all_of: vec![f],
			..Default::default()
		};
		let err = db
			.resolve_membership("john", &membership, &no_ask())
			.expect_err("honest-absent, not a silent everything");
		assert!(err.contains("newer Talebox"), "{err}");
	}

	/// The same rule one level down: an unrecognized **value** inside a
	/// filter type this build does know — a ninth kind, a fourth clock, a
	/// window nobody named yet — is unreadable too, never a quiet "no".
	///
	/// The corpus's refused filter spellings — the ones no writer produces —
	/// sit here too (`config/view_membership_vectors.json`): a machine naming
	/// no machine (`""` or an all-slash spelling like `"//"` — the walk
	/// drops the empty segments, so `hosts/` would be *every* machine's
	/// tree, never none), a counted face that isn't the wire's bool, and a
	/// `date_range` whose content the wire never had.
	#[test]
	fn an_unknown_value_inside_a_known_filter_is_unreadable_too() {
		let cases = [
			serde_json::json!({"type": "kind", "value": "hologram"}),
			serde_json::json!({"type": "date_range", "value": {"clock": "sundial"}}),
			serde_json::json!({"type": "date_range", "value": {"within": "45d"}}),
			serde_json::json!({"type": "label", "value": {"name": "dog", "min": "sure"}}),
			serde_json::json!({"type": "shelf", "value": "attic"}),
			serde_json::json!({"type": "machine", "value": ""}),
			serde_json::json!({"type": "machine", "value": "//"}),
			serde_json::json!({"type": "machine", "value": "/"}),
			serde_json::json!({"type": "counted", "value": "false"}),
			serde_json::json!({"type": "date_range", "value": null}),
			serde_json::json!({"type": "date_range"}),
		];
		for case in cases {
			let f: Filter = serde_json::from_value(case.clone()).unwrap();
			assert!(f.unreadable().is_some(), "{case} should be unreadable");
			assert!(
				!f.matches_local(&media(1, None, Some(1_000)), &Local::now()),
				"{case} must never be vacuously true"
			);
		}
	}

	/// The `counted` chip's wire (`docs/room.md` §5), both words — and
	/// the codec rule under it: a value this build can't read lands the
	/// whole filter in [`Filter::Unknown`] and rides back out verbatim,
	/// never a guessed bool and never a lost view.
	#[test]
	fn counted_round_trips_both_spellings_and_refuses_to_guess() {
		for (wire, want) in [
			(serde_json::json!({"type": "counted", "value": true}), true),
			(
				serde_json::json!({"type": "counted", "value": false}),
				false,
			),
		] {
			let f: Filter = serde_json::from_value(wire.clone()).unwrap();
			assert_eq!(f, Filter::Counted(want));
			assert!(f.is_local(), "a custody fact never falls through to lanli");
			assert_eq!(f.dimension(), "counted");
			assert_eq!(serde_json::to_value(&f).unwrap(), wire);
		}

		let raw = serde_json::json!({"type": "counted", "value": "maybe"});
		let f: Filter = serde_json::from_value(raw.clone()).unwrap();
		assert_eq!(f, Filter::Unknown(raw.clone()));
		assert!(f.unreadable().is_some(), "honest-absent, never vacuous");
		assert_eq!(
			serde_json::to_value(&f).unwrap(),
			raw,
			"and back to disk exactly as it came"
		);
	}

	/// `Counted(true)` is [`DB::on_the_counter`], as a chip: a drop sits
	/// there by arrival even unpromoted, a hand promotion counts, and the
	/// attic — `Counted(false)` — is exactly the rest.
	#[test]
	fn counted_matches_the_counter_and_its_absence_the_attic() {
		let mut db = test_db();
		let mut dropped = media(1, Some(Arrival::dropped("b1")), None);
		dropped.counted = false; // arrival alone carries a drop
		let dropped = db.add(dropped, "john".into()).rlock().id;
		let mut stowed = media(2, Some(Arrival::ingested("r1")), None);
		stowed.name = "stowed.bin".into();
		stowed.counted = false;
		let stowed = db.add(stowed, "john".into()).rlock().id;
		// …and an ingest a hand later promoted: `counted`, without a drop.
		let mut promoted = media(3, Some(Arrival::ingested("r1")), None);
		promoted.name = "promoted.jpg".into();
		let promoted = db.add(promoted, "john".into()).rlock().id;

		let resolve = |want: bool| {
			db.resolve_membership(
				"john",
				&Membership {
					all_of: vec![Filter::Counted(want)],
					..Default::default()
				},
				&no_ask(),
			)
			.unwrap()
		};
		assert_eq!(resolve(true), [dropped, promoted].into(), "the counter");
		assert_eq!(
			resolve(false),
			[stowed].into(),
			"the attic, exactly the rest"
		);
	}

	/// A shape a newer box wrote degrades to `flat` and says so — a layout
	/// is a render, so degrading is honest, and it must never cost the
	/// view.
	#[test]
	fn an_unknown_shape_degrades_to_flat() {
		let s: Shape = serde_json::from_str("\"spiral\"").unwrap();
		assert_eq!(s, Shape::Unknown(serde_json::json!("spiral")));
		assert_eq!(s.degraded(), Shape::Flat);
		assert_eq!(
			serde_json::to_string(&s).unwrap(),
			"\"spiral\"",
			"…and the word rides back out: degrading is the render's job, not the wire's"
		);
		let s: Shape = serde_json::from_str("{\"cluster-by\":\"dog\"}").unwrap();
		assert_eq!(s.degraded(), Shape::Flat);
		assert_eq!(
			serde_json::to_string(&s).unwrap(),
			"{\"cluster-by\":\"dog\"}",
			"a shape this build can't even parse goes back out verbatim, too"
		);
		// …and `tree` is a shape now.
		let s: Shape = serde_json::from_str("\"tree\"").unwrap();
		assert_eq!(s, Shape::Tree);
		assert_eq!(serde_json::to_string(&s).unwrap(), "\"tree\"");
		// An order likewise: unknown falls back to newest, never refuses.
		let o: Order = serde_json::from_str("\"oldest\"").unwrap();
		assert_eq!(o.degraded(), Order::Newest);
	}

	/// **Item 1: a window has to roll.** The `recent` starter is minted
	/// with a relative bound, so the same view answers differently as time
	/// passes — a standing question, not a snapshot of the day it was made.
	#[test]
	fn a_rolling_window_re_evaluates_as_time_passes() {
		let mut db = test_db();
		let day = 24 * 60 * 60;
		let now = get_secs();
		let recent = db
			.add(media(1, None, Some((now - 5 * day) as i64)), "john".into())
			.rlock()
			.id;
		db.add(
			media(2, None, Some((now - 200 * day) as i64)),
			"john".into(),
		);
		db.ensure_starters("john");
		let view = db
			.views_of("john")
			.into_iter()
			.find(|v| v.name == "recent")
			.expect("the starter mints");
		assert_eq!(
			view.membership.all_of,
			vec![Filter::DateRange {
				from: None,
				to: None,
				within: Some(Window::D30),
				clock: None,
			}],
			"minted rolling, not frozen"
		);
		let ids = db
			.resolve_membership("john", &view.membership, &no_ask())
			.unwrap();
		assert_eq!(ids, [recent].into(), "the last 30 days, right now");

		// Move the clock forward a year and the *same* stored view answers
		// differently — which a frozen `from` could never do.
		let f = &view.membership.all_of[0];
		let later = Local {
			now: now + 365 * day,
			..Local::now()
		};
		let m = db.get(recent).unwrap();
		assert!(
			!f.matches_local(&m.rlock(), &later),
			"a year on, five-days-ago is not in the last 30 days"
		);
	}

	/// **Item 2: a date filter names its clock.** `taken` is absent on
	/// about half a real corpus; `created` is always there; `mtime` is what
	/// the machine said. The filter carries which one it means, and an
	/// absent clock is `taken` — exactly what every blob written before
	/// this field meant.
	#[test]
	fn a_date_range_answers_the_clock_it_names() {
		let mut db = test_db();
		let mut undated = media(1, None, None);
		undated.created = 5_000;
		let undated = db.add(undated, "john".into()).rlock().id;
		let mut dated = media(2, None, Some(1_500));
		dated.created = 9_000;
		let dated = db.add(dated, "john".into()).rlock().id;
		// One of them sits in a machine's tree, with an mtime on it.
		let b3 = db.get(undated).unwrap().rlock().meta.b3().unwrap();
		let dir = db
			.tree_mut()
			.ensure_path(tree::Tree::root(), ["hosts", "laptop"], "john")
			.unwrap();
		db.tree_mut()
			.upsert(
				dir,
				"notes.txt",
				Stat {
					kind: EntryKind::File,
					blob: Some(b3),
					size: 1,
					mtime: 7_000 * 1_000_000_000,
					pool: None,
				},
				"john",
			)
			.unwrap();

		let ask_for = |clock: Option<Clock>, from: u64, to: u64| {
			let membership = Membership {
				all_of: vec![Filter::DateRange {
					from: Some(from),
					to: Some(to),
					within: None,
					clock,
				}],
				..Default::default()
			};
			db.resolve_membership("john", &membership, &no_ask())
				.unwrap()
		};
		assert_eq!(
			ask_for(None, 1_000, 2_000),
			[dated].into(),
			"no clock named is `taken`, exactly as before"
		);
		assert_eq!(ask_for(Some(Clock::Taken), 1_000, 2_000), [dated].into());
		let born = db.get(undated).unwrap().rlock().created;
		assert_eq!(
			ask_for(Some(Clock::Created), born, born),
			[undated, dated].into(),
			"created is always there — the undated one is findable by it"
		);
		assert_eq!(
			ask_for(Some(Clock::Mtime), 6_000, 8_000),
			[undated].into(),
			"the machine's own word, off the tree entry"
		);
	}

	/// **Item 3: a machine filter.** The tree already keys every ingested
	/// path under `hosts/<machine>/`, and "all my downloads from every
	/// machine" was unsayable without this.
	#[test]
	fn a_machine_filter_answers_off_the_hosts_tree() {
		let mut db = test_db();
		let laptop = db.add(media(1, None, None), "john".into()).rlock().id;
		let desktop = db.add(media(2, None, None), "john".into()).rlock().id;
		db.add(media(3, None, None), "john".into()); // never on a machine
		for (id, machine) in [(laptop, "laptop"), (desktop, "desktop")] {
			let b3 = db.get(id).unwrap().rlock().meta.b3().unwrap();
			let dir = db
				.tree_mut()
				.ensure_path(tree::Tree::root(), ["hosts", machine, "Downloads"], "john")
				.unwrap();
			db.tree_mut()
				.upsert(
					dir,
					"a.bin",
					Stat {
						kind: EntryKind::File,
						blob: Some(b3),
						size: 1,
						mtime: 1,
						pool: None,
					},
					"john",
				)
				.unwrap();
		}
		let ids = db
			.resolve_membership(
				"john",
				&Membership {
					all_of: vec![Filter::Machine("laptop".into())],
					..Default::default()
				},
				&no_ask(),
			)
			.unwrap();
		assert_eq!(ids, [laptop].into());
		// A machine nobody has answers nothing, not everything.
		let ids = db
			.resolve_membership(
				"john",
				&Membership {
					all_of: vec![Filter::Machine("phone".into())],
					..Default::default()
				},
				&no_ask(),
			)
			.unwrap();
		assert!(ids.is_empty());
	}

	/// **The machine is key not hostname** (`docs/anchor.md`, rule 2): the
	/// slot is the device id and every user-facing path names the machine
	/// by its **label** — so a `Filter::Machine("laptop")` and a
	/// `hosts/laptop/…` folder resolve through the label to the keyed
	/// tree, with no `hosts/laptop` slot ever existing.
	#[test]
	fn a_machine_filter_and_folder_resolve_a_label_to_the_keyed_tree() {
		let mut db = test_db();
		let kept = db.add(media(1, None, None), "john".into()).rlock().id;
		let laptop;
		{
			let b3 = db.get(kept).unwrap().rlock().meta.b3().unwrap();
			let tree = db.tree_mut();
			laptop = tree
				.note_machine(
					None,
					MachineSpec::new("babab_dabab", "aabb", "laptop", "john", 7),
					None,
				)
				.unwrap();
			let dir = tree.ensure_dir(laptop, "research", "john").unwrap();
			tree
				.upsert(
					dir,
					"paper.pdf",
					Stat {
						kind: EntryKind::File,
						blob: Some(b3),
						size: 1,
						mtime: 1,
						pool: None,
					},
					"john",
				)
				.unwrap();
		}
		assert_eq!(db.tree().machine_of("babab_dabab"), Some(laptop));
		assert!(
			db.tree()
				.lookup(db.tree().hosts().unwrap(), "laptop")
				.is_none(),
			"the label is never a slot"
		);
		let ids = db
			.resolve_membership(
				"john",
				&Membership {
					all_of: vec![Filter::Machine("laptop".into())],
					..Default::default()
				},
				&no_ask(),
			)
			.unwrap();
		assert_eq!(ids, [kept].into(), "the label names the keyed tree");
		let ids = db
			.resolve_membership(
				"john",
				&Membership {
					folders: vec!["hosts/laptop/research".into()],
					..Default::default()
				},
				&no_ask(),
			)
			.unwrap();
		assert_eq!(ids, [kept].into(), "a folder under it walks the same way");
	}

	/// **A place is told the way a person knows the machine**: its nice
	/// name, never the device id the slot is keyed by (`docs/kurji.md`,
	/// "the hostname rides as the label"). A tree with no label keeps its
	/// slot name — the legacy shape, unchanged.
	#[test]
	fn a_place_names_the_machine_by_its_label() {
		let mut db = test_db();
		let kept = db.add(media(1, None, None), "john".into()).rlock().id;
		{
			let b3 = db.get(kept).unwrap().rlock().meta.b3().unwrap();
			let file = Stat {
				kind: EntryKind::File,
				blob: Some(b3),
				size: 1,
				mtime: 1,
				pool: None,
			};
			let tree = db.tree_mut();
			let laptop = tree
				.note_machine(
					None,
					MachineSpec::new("babab_dabab", "aabb", "laptop", "john", 7),
					None,
				)
				.unwrap();
			let dir = tree.ensure_dir(laptop, "research", "john").unwrap();
			tree.upsert(dir, "paper.pdf", file, "john").unwrap();
			// A pre-keying tree: no label, so the slot is the name
			let old = tree
				.ensure_path(tree::Tree::root(), ["hosts", "oldpc", "notes"], "john")
				.unwrap();
			tree.upsert(old, "paper.pdf", file, "john").unwrap();
		}
		let places = db.places_of("john", &[kept]);
		assert_eq!(
			places[&kept],
			[
				"hosts/laptop/research/paper.pdf",
				"hosts/oldpc/notes/paper.pdf"
			],
			"the label, and the slot name where there is no label"
		);
	}

	/// **Item 4: eight kinds, not five.** Text, archive and code used to
	/// collapse into "other files" — the biggest, blindest pile on any
	/// machine with a checkout on it. `Other` still means *other*.
	#[test]
	fn the_eight_kinds_split_text_archive_and_code_out_of_other() {
		let named = |id: u64, name: &str, mime: &str| {
			let mut m = media(id, None, None);
			m.name = name.into();
			m.meta._type = mime.into();
			m
		};
		let cases = [
			(named(1, "a.jpg", "image/jpeg"), KindFacet::Image),
			(named(2, "b.mp4", "video/mp4"), KindFacet::Video),
			(named(3, "c.mp3", "audio/mpeg"), KindFacet::Audio),
			(named(4, "d.pdf", "application/pdf"), KindFacet::Document),
			(named(5, "e.md", ""), KindFacet::Text),
			(named(6, "f.zip", "application/zip"), KindFacet::Archive),
			(named(7, "g.rs", ""), KindFacet::Code),
			(
				named(8, "h.bin", "application/octet-stream"),
				KindFacet::Other,
			),
		];
		for (m, want) in &cases {
			assert_eq!(KindFacet::of(m), want.clone(), "{}", m.name);
			assert!(want.matches(m));
			// …and exactly one of the eight claims it.
			let claimed: Vec<KindFacet> = [
				KindFacet::Image,
				KindFacet::Video,
				KindFacet::Audio,
				KindFacet::Document,
				KindFacet::Text,
				KindFacet::Archive,
				KindFacet::Code,
				KindFacet::Other,
			]
			.into_iter()
			.filter(|k| k.matches(m))
			.collect();
			assert_eq!(claimed, vec![want.clone()], "{}", m.name);
		}
		// The wire words are the same eight lanli files them under.
		assert_eq!(serde_json::to_string(&KindFacet::Code).unwrap(), "\"code\"");
	}

	/// **Item 8: the floor rides the filter.** No floor named is today's
	/// behaviour, and the wire for one is the bare word it always was.
	#[test]
	fn a_scored_filter_carries_its_floor_and_keeps_the_old_wire() {
		let bare = Filter::Label("dog".into());
		assert_eq!(bare.min(), None);
		assert_eq!(bare.floor(), Detent::Likely.floor());
		assert_eq!(
			serde_json::to_value(&bare).unwrap(),
			serde_json::json!({"type": "label", "value": "dog"}),
			"a filter with no floor writes exactly what it always wrote"
		);
		let tuned = Filter::Label(Scored {
			name: "dog".into(),
			min: Some(Detent::Maybe),
		});
		assert_eq!(
			serde_json::to_value(&tuned).unwrap(),
			serde_json::json!({"type": "label", "value": {"name": "dog", "min": "maybe"}})
		);
		let back: Filter = serde_json::from_value(serde_json::json!(
			{"type": "label", "value": {"name": "dog", "min": "certain"}}
		))
		.unwrap();
		assert_eq!(back.min(), Some(Detent::Certain));
		assert_eq!(back.floor(), 0.80);

		// And the floor is what decides membership, applied on the way
		// out of lanli's answer — never shown to anyone as a number.
		let a: MediaId = 1u64.into();
		let b: MediaId = 2u64.into();
		let answers: MeaningAnswers = vec![(
			back.clone(),
			[(a, 0.95f32), (b, 0.61f32)].into_iter().collect(),
		)];
		let read = answered(&answers);
		assert_eq!(
			read(std::slice::from_ref(&back)).unwrap(),
			[a].into(),
			"`certain` leaves the 0.61 behind"
		);
		let loose = Filter::Label(Scored {
			name: "dog".into(),
			min: Some(Detent::Maybe),
		});
		let answers: MeaningAnswers = vec![(
			loose.clone(),
			[(a, 0.95f32), (b, 0.61f32)].into_iter().collect(),
		)];
		assert_eq!(
			answered(&answers)(std::slice::from_ref(&loose)).unwrap(),
			[a, b].into()
		);
	}

	/// A shelf is lanli's judgment, not a local fact — so it goes out on
	/// the meaning wire like the quartet, and it carries the floor the
	/// person asked for. lanli's index cuts at its own default otherwise,
	/// and a `maybe` that never reached it would find nothing to loosen.
	#[test]
	fn the_meaning_wire_names_the_shelf_and_carries_the_floor() {
		let shelf = Filter::Shelf(ShelfFacet::Tuck.into());
		assert!(!shelf.is_local(), "a judgment is lanli's, never local");
		assert_eq!(shelf.meaning_wire(), serde_json::json!({"shelf": "tuck"}));
		// A machine is a *fact* about the tree, and stays here.
		assert!(Filter::Machine("laptop".into()).is_local());

		assert_eq!(
			Filter::Label("dog".into()).meaning_wire(),
			serde_json::json!({"label": "dog"}),
			"a filter nobody tuned sends exactly the wire it always sent"
		);
		let tuned = Filter::Label(Scored {
			name: "dog".into(),
			min: Some(Detent::Maybe),
		});
		let wire = tuned.meaning_wire();
		assert_eq!(wire["label"], "dog");
		assert_eq!(wire["min"].as_f64().unwrap() as f32, Detent::Maybe.floor());
	}

	// ── item 10: `near` crosses the wire ────────────────────────────────

	/// **A `near` question is lanli's, and it is readable now.** The seed
	/// rides over verbatim — lanli's own `Seed` is adjacently tagged
	/// exactly like this enum's, so there is no mapping to get wrong —
	/// and the answer comes back as cosines, which this side must not
	/// re-cut.
	#[test]
	fn a_near_word_goes_out_whole_and_its_cosines_come_back_whole() {
		let word = Filter::Near {
			seed: Seed::Word("invoices".into()),
			threshold: None,
		};
		assert!(!word.is_local(), "closeness is lanli's, never local");
		assert_eq!(
			word.unreadable(),
			None,
			"lanli answers `near` now — it is not an honest absence any more"
		);
		assert_eq!(
			word.meaning_wire(),
			serde_json::json!({"near": {"seed": {"type": "word", "value": "invoices"}}}),
			"the shape lanli's own report spells, verbatim"
		);
		let item = Filter::Near {
			seed: Seed::Item(1u64.into()),
			threshold: Some(0.7),
		};
		assert_eq!(
			item.meaning_wire(),
			serde_json::json!({"near": {
				"seed": {"type": "item", "value": MediaId::from(1u64).to_quint()},
				// The float lanli reads back into an `f32`, bit for bit.
				"threshold": 0.7f32,
			}})
		);
		let place = Filter::Near {
			seed: Seed::Place("hosts/laptop/Documents/Research".into()),
			threshold: None,
		};
		assert_eq!(
			place.meaning_wire(),
			serde_json::json!({"near": {
				"seed": {"type": "place", "value": "hosts/laptop/Documents/Research"},
			}}),
			"a place is the group id, `hosts/` prefix and all"
		);
		// A seed kind a newer box named is the one thing left that can't
		// be read here — never a `near` as such.
		assert!(
			Filter::Near {
				seed: Seed::Unknown(serde_json::json!({"type": "hologram", "value": 7})),
				threshold: None,
			}
			.unreadable()
			.is_some()
		);
	}

	/// **A seed kind a newer box named keeps the JSON it came in as.**
	/// `Seed` is adjacently tagged exactly like `Filter`, and serde's own
	/// `#[serde(other)]` is a hard error there — *"invalid type: map,
	/// expected unit variant `Seed::Unknown`"* — so a `Near` whose seed
	/// kind is newer used to be swallowed **whole** by
	/// [`Filter::Unknown`]: lossless on disk, but the view no longer said
	/// it was a near question at all (its dimension and its chip read
	/// `unknown`). It keeps its seed now — the JSON it arrived as — and it
	/// still answers honest-absent: never a silent everything, never a
	/// reason to lose the view it sits in, never sent to lanli.
	#[test]
	fn an_unknown_seed_keeps_the_json_it_came_in_as() {
		let seed = serde_json::json!({"type": "hologram", "value": {"x": 1}});
		// The seed on its own: a kind this build doesn't know is a value it
		// keeps, not a decode failure.
		let read: Seed = serde_json::from_value(seed.clone())
			.expect("a seed kind this build doesn't know is not a decode failure");
		assert_eq!(read, Seed::Unknown(seed.clone()));
		assert_eq!(
			serde_json::to_value(&read).unwrap(),
			seed,
			"and it goes back out as the JSON it came in as — never the literal \
			 `unknown`, never dropped"
		);

		let raw = serde_json::json!({
			"type": "near",
			"value": {"seed": seed.clone(), "threshold": 0.5},
		});
		let f: Filter = serde_json::from_value(raw.clone())
			.expect("a near is a filter this build reads, whatever its seed kind");
		assert_eq!(
			f,
			Filter::Near {
				seed: Seed::Unknown(seed.clone()),
				threshold: Some(0.5),
			},
			"a newer seed kind keeps the near a near — not a whole unknown filter"
		);
		assert_eq!(
			serde_json::to_value(&f).unwrap(),
			raw,
			"the seed goes back to disk as the JSON it came in as"
		);
		assert_eq!(
			f.unreadable().as_deref(),
			Some(
				"Part of this view was written by a newer Talebox — I can't read it \
				 from here."
			),
			"honest-absent, in the house's one sentence"
		);

		// …and the whole view rides through an older box, seed included.
		let view = serde_json::json!({
			"id": ViewId::default(),
			"name": "newer",
			"owner": "john",
			"membership": {"all_of": [raw.clone()]},
			"layout": {"shape": "flat", "name": "given"},
			"created": 1,
		});
		let read: View = serde_json::from_value(view).unwrap();
		let back = serde_json::to_value(&read).unwrap();
		assert_eq!(
			back["membership"]["all_of"][0], raw,
			"a pass through an older box costs the seed nothing"
		);

		// The membership refuses rather than resolving vacuously: a filter
		// dropped out of `all_of` would match everything and one dropped
		// out of `none_of` would match nothing, and both would be lies.
		let mut db = test_db();
		db.add(media(1, None, None), "john".into());
		let membership = Membership {
			all_of: vec![f.clone()],
			..Default::default()
		};
		for group in [membership.clone(), Membership {
			none_of: vec![f.clone()],
			..Default::default()
		}] {
			let err = db
				.resolve_membership("john", &group, &no_ask())
				.expect_err("an unreadable seed never resolves");
			assert!(err.contains("newer Talebox"), "{err}");
		}
		// An unknown seed kind is `unreadable()`'s to say, never this
		// line's, and never lanli's to guess at.
		assert_eq!(db.near_unaskable("john", &f), None);
		// Nothing unreadable is ever carried to the librarian — not even
		// by the page's own pre-ask.
		assert!(
			meaning_of(&membership).is_empty(),
			"an unreadable filter is never carried to lanli"
		);
	}

	/// **The seed kinds this build knows write the bytes they always
	/// wrote.** The hand-written codec ([`SeedWire`]) is the only path a
	/// known seed takes now, so the three old wire spellings are pinned
	/// byte for byte — a fixed round trip would be a silent migration of
	/// every `near` question on every box.
	#[test]
	fn a_known_seed_round_trips_byte_for_byte() {
		for wire in [
			serde_json::json!({
				"type": "near",
				"value": {"seed": {"type": "word", "value": "invoices"}},
			}),
			serde_json::json!({
				"type": "near",
				"value": {
					"seed": {"type": "item", "value": MediaId::from(1u64).to_quint()},
					"threshold": 0.7f32,
				},
			}),
			serde_json::json!({
				"type": "near",
				"value": {
					"seed": {"type": "place", "value": "hosts/laptop/Documents"},
				},
			}),
		] {
			let f: Filter = serde_json::from_value(wire.clone()).unwrap();
			assert_eq!(serde_json::to_value(&f).unwrap(), wire, "{wire}");
			assert_eq!(f.unreadable(), None, "a kind this build knows is readable");
		}
	}

	/// **A cosine is not a detent, and the wire's one float cannot mean
	/// both.** A word seed's whole population lives under 0.34, so
	/// `certain`'s 0.80 over one would answer nothing at all and read as
	/// an empty corpus rather than a mismatched unit. So a `near` clause
	/// carries `threshold` and never `min`, and nothing on this side
	/// floors its answer by detent either — lanli already cut it at the
	/// seed's own default (a word 0.10, an item or a place 0.55, both
	/// measured, a factor of five apart).
	#[test]
	fn a_near_clause_never_carries_a_detent() {
		let near = Filter::Near {
			seed: Seed::Word("invoices".into()),
			threshold: None,
		};
		assert_eq!(near.min(), None, "there is no detent to send");
		assert_eq!(near.floor(), 0.0, "and nothing to floor the answer by");
		assert!(
			near.meaning_wire()["near"].get("min").is_none(),
			"no `min` inside the clause"
		);
		assert!(
			near.meaning_wire().get("min").is_none(),
			"and none beside it either"
		);

		// The floor is exactly what used to eat the answer: a word seed's
		// members all sit far under `likely`'s 0.60.
		let (a, b): (MediaId, MediaId) = (1u64.into(), 2u64.into());
		let answers: MeaningAnswers = vec![(
			near.clone(),
			[(a, 0.131f32), (b, 0.088f32)].into_iter().collect(),
		)];
		assert_eq!(
			answered(&answers)(std::slice::from_ref(&near)).unwrap(),
			[a, b].into(),
			"lanli cut this set once already; a detent must not cut it again"
		);

		// …and a scored sibling still floors exactly as it did.
		let label = Filter::Label("dog".into());
		assert_eq!(label.floor(), Detent::Likely.floor());
	}

	/// The whole way through: a `near` clause in a membership resolves
	/// like any other meaning filter, and its members are the ones lanli
	/// scored — not the ones that cleared a confidence they were never
	/// measured against.
	#[test]
	fn a_near_membership_resolves_to_the_records_lanli_scored() {
		let mut db = test_db();
		let ids: Vec<MediaId> = (1..=3)
			.map(|id| db.add(media(id, None, None), "john".into()).rlock().id)
			.collect();
		let near = Filter::Near {
			seed: Seed::Word("invoices".into()),
			threshold: None,
		};
		let membership = Membership {
			all_of: vec![near.clone()],
			..Default::default()
		};
		let answers: MeaningAnswers = vec![(
			near.clone(),
			[(ids[0], 0.24f32), (ids[2], 0.11f32)].into_iter().collect(),
		)];
		assert_eq!(
			db.resolve_membership("john", &membership, &answered(&answers))
				.unwrap(),
			[ids[0], ids[2]].into()
		);
	}

	/// **`Order::Closest` is a rank, never a second gate** (item 11's
	/// first warning, and the easiest thing in the whole contract to get
	/// wrong). lanli answers over the union at the widest detent, so it
	/// says things about records this view doesn't hold and says nothing
	/// about ones it does. Neither may move the membership: the set out
	/// is the set in, permuted.
	#[test]
	fn ranking_by_closest_never_changes_who_is_in() {
		let mut db = test_db();
		let ids: Vec<MediaId> = (1..=4)
			.map(|id| db.add(media(id, None, None), "john".into()).rlock().id)
			.collect();
		let mut members: Vec<LockedAtomic<Media>> =
			ids.iter().filter_map(|id| db.get(*id)).collect();
		let before: BTreeSet<MediaId> = members.iter().map(|m| m.rlock().id).collect();

		// Two of them ranked, one member lanli never mentions, and one
		// score for a record this view doesn't hold at all.
		let ranked: HashMap<MediaId, f32> = [
			(ids[3], 0.21f32),
			(ids[1], 0.64f32),
			(MediaId::from(99u64), 0.99f32),
		]
		.into_iter()
		.collect();
		rank_by_closest(&mut members, &ranked);
		let after: Vec<MediaId> = members.iter().map(|m| m.rlock().id).collect();
		assert_eq!(
			after.iter().copied().collect::<BTreeSet<_>>(),
			before,
			"a rank adds nobody and drops nobody"
		);
		assert_eq!(
			&after[..2],
			&[ids[1], ids[3]],
			"strongest first, and only among what lanli actually scored"
		);
		assert_eq!(
			&after[2..],
			&[ids[0], ids[2]],
			"a record lanli said nothing about is unranked, not last — it keeps the \
			 caller's own tie-break, in order"
		);

		// Nothing to rank by is the order it came in with, untouched.
		let mut same: Vec<LockedAtomic<Media>> =
			ids.iter().filter_map(|id| db.get(*id)).collect();
		rank_by_closest(&mut same, &HashMap::new());
		assert_eq!(same.iter().map(|m| m.rlock().id).collect::<Vec<_>>(), ids);
	}

	/// **A fallback is never silent.** `Closest` needs a librarian, and a
	/// box that can't reach one falls back to `Newest` — the default and
	/// the fallback (item 9). What it must not do is show newest while
	/// saying closest, or fall back with nothing said: the first is a
	/// page that lies and the second is one nobody can act on.
	///
	/// The membership never enters into it. An order is half question and
	/// half render, and only the render half falls back.
	#[test]
	fn an_order_that_couldnt_be_had_falls_back_to_newest_and_says_why() {
		let scored: HashMap<MediaId, f32> =
			[(MediaId::from(1u64), 0.4f32)].into_iter().collect();

		let (order, ranked, why) = ordered_page(Order::Closest, Ok(scored.clone()));
		assert_eq!((order, why), (Order::Closest, None));
		assert_eq!(ranked, scored, "and the numbers it will actually sort by");

		// The librarian answered and had nothing to say. Nothing moved, so
		// the page is newest — but nothing went wrong, so there is no
		// reason to give.
		let (order, ranked, why) = ordered_page(Order::Closest, Ok(HashMap::new()));
		assert_eq!((order, why), (Order::Newest, None));
		assert!(ranked.is_empty());

		// The librarian couldn't be reached. Same order, and now a reason.
		let (order, ranked, why) =
			ordered_page(Order::Closest, Err("lanli didn't answer".into()));
		assert_eq!(order, Order::Newest);
		assert_eq!(why.as_deref(), Some("lanli didn't answer"));
		assert!(ranked.is_empty(), "and nothing to rank by — never a guess");

		// Newest was never going to ask anyone anything.
		let (order, _, why) = ordered_page(Order::Newest, Ok(scored));
		assert_eq!((order, why), (Order::Newest, None));
	}

	/// **The one absence lanli's answer shape can't carry.**
	/// `POST /members` answers a scored set, so a seed it never found and
	/// a seed nothing is close to come back identical — an empty set. A
	/// membership that read that as "nothing is like this" would say the
	/// one thing no kurji door may say; the truth is "I never found the
	/// thing you pointed at".
	#[test]
	fn a_seed_this_box_never_heard_of_is_i_couldnt_ask() {
		let mut db = test_db();
		let held = db.add(media(1, None, None), "john".into()).rlock().id;
		let gone = MediaId::from(404u64);

		let missing = Filter::Near {
			seed: Seed::Item(gone),
			threshold: None,
		};
		let there = Filter::Near {
			seed: Seed::Item(held),
			threshold: None,
		};
		assert!(db.near_unaskable("john", &missing).is_some());
		assert!(db.near_unaskable("john", &there).is_none());
		// Somebody else's record is not this asker's to be near.
		assert!(db.near_unaskable("jane", &there).is_some());
		// A word never misses — it is embedded, not looked up.
		assert!(
			db.near_unaskable("john", &Filter::Near {
				seed: Seed::Word("invoices".into()),
				threshold: None,
			})
			.is_none()
		);
		// A folder this box's tree doesn't have…
		assert!(
			db.near_unaskable("john", &Filter::Near {
				seed: Seed::Place("hosts/laptop/gone".into()),
				threshold: None,
			})
			.is_some()
		);
		// …but a drop's or a chain's pile is lanli's own namespace, with
		// no copy here: calling it missing would be a guess.
		assert!(
			db.near_unaskable("john", &Filter::Near {
				seed: Seed::Place("drop/drop_1".into()),
				threshold: None,
			})
			.is_none()
		);

		// The membership says so.
		let membership = Membership {
			all_of: vec![missing.clone()],
			..Default::default()
		};
		let why = db
			.resolve_membership("john", &membership, &no_ask())
			.unwrap_err();
		assert!(why.contains("Like this"), "{why}");
	}

	/// **Item 9: order is part of the question, and it is not the gate.**
	/// It rides the view, it is remembered, and it changes *nothing* about
	/// who is a member — the membership reducer never sees it.
	#[test]
	fn order_rides_the_view_and_never_moves_the_membership() {
		let mut db = test_db();
		db.add(media(1, Some(Arrival::dropped("b1")), None), "john".into());
		db.add(media(2, Some(Arrival::ingested("r1")), None), "john".into());
		let membership = Membership {
			all_of: vec![Filter::Arrival(Arrived::Drop)],
			..Default::default()
		};
		let newest = db.create_view(
			"john".into(),
			"n".into(),
			membership.clone(),
			flat(Membership::default()).layout,
			Order::Newest,
		);
		let closest = db.create_view(
			"john".into(),
			"c".into(),
			membership,
			flat(Membership::default()).layout,
			Order::Closest,
		);
		assert_eq!(
			db.resolve_view("john", &newest, &no_ask()).unwrap(),
			db.resolve_view("john", &closest, &no_ask()).unwrap(),
			"the order is not the gate"
		);
		// …and with nothing to be close to, closest is *disabled*, not
		// silently the same as newest.
		assert!(!closest.can_order_closest());
		assert_eq!(closest.effective_order(), Order::Newest);
		let scored = flat(Membership {
			all_of: vec![Filter::Label("dog".into())],
			..Default::default()
		});
		assert!(scored.can_order_closest(), "a scored filter is a direction");
		// It survives a round trip through the wire, like every other part
		// of the question.
		let back: View =
			serde_json::from_value(serde_json::to_value(&closest).unwrap()).unwrap();
		assert_eq!(back.order, Order::Closest);
	}

	// ── the fence, one row per new filter ───────────────────────────────

	/// A machine, a clock and a kind are facts about how bytes arrived and
	/// what they are — a drop can't rewrite them, and each refusal names
	/// the door that works. A shelf is a judgment, so it is tellable. And
	/// a **drag-out always works**, for every one of them.
	#[test]
	fn the_new_filters_take_their_row_on_the_write_semantics_table() {
		let refuse_for = |membership: Membership| -> String {
			let mut db = test_db();
			let id = db
				.add(media(1, Some(Arrival::dropped("b1")), None), "john".into())
				.rlock()
				.id;
			let view = db.create_view(
				"john".into(),
				"v".into(),
				membership,
				flat(Membership::default()).layout,
				Order::default(),
			);
			let (_, result) = db
				.fence_view("john", view.id, &[id], &[], &no_tell(), &no_ask())
				.unwrap();
			assert!(result.added.is_empty(), "this one must refuse");
			result.refused[0].why.clone()
		};

		let machine = refuse_for(Membership {
			all_of: vec![Filter::Machine("old-laptop".into())],
			..Default::default()
		});
		assert!(machine.contains("old-laptop"), "{machine}");
		assert!(machine.contains("Copy it there"), "{machine}");

		let mtime = refuse_for(Membership {
			all_of: vec![Filter::DateRange {
				from: Some(1),
				to: Some(2),
				within: None,
				clock: Some(Clock::Mtime),
			}],
			..Default::default()
		});
		assert!(mtime.contains("machine last wrote it"), "{mtime}");
		assert!(
			mtime.contains("taken date"),
			"it names the clock that works"
		);

		let created = refuse_for(Membership {
			all_of: vec![Filter::DateRange {
				from: Some(1),
				to: Some(2),
				within: None,
				clock: Some(Clock::Created),
			}],
			..Default::default()
		});
		assert!(created.contains("first saw it"), "{created}");

		let code = refuse_for(Membership {
			all_of: vec![Filter::Kind(KindFacet::Code)],
			..Default::default()
		});
		assert!(code.contains("this view is code"), "{code}");

		// Closeness is worked out from the bytes the box was given, like a
		// thumbnail — nothing a person could truthfully say moves it. The
		// sentence is `docs/kurji.md`'s write-semantics table, verbatim.
		let near = refuse_for(Membership {
			all_of: vec![Filter::Near {
				seed: Seed::Word("research".into()),
				threshold: None,
			}],
			..Default::default()
		});
		assert_eq!(
			near,
			"I can't put something *near* a thing. Tell me a label or an event and I'll \
			 find it that way.",
			"it names the door that works"
		);

		let unknown = refuse_for(Membership {
			all_of: vec![Filter::Unknown(serde_json::json!({"type": "hologram"}))],
			..Default::default()
		});
		assert!(unknown.contains("newer Talebox"), "{unknown}");

		// A rolling window refuses exactly like an absolute one does.
		let rolling = refuse_for(Membership {
			all_of: vec![Filter::DateRange {
				from: None,
				to: None,
				within: Some(Window::D30),
				clock: None,
			}],
			..Default::default()
		});
		assert_eq!(
			rolling,
			"I don't know when this is from. Give it a date and it lands."
		);

		// Which side of the counter a record sits on is the hand's own
		// verb (`DB::put_on_the_counter`, the PATCH `counted` flip) — each
		// refusal names that door, and a drop can never leave the counter
		// because arrival can't be rewritten.
		let refuse_with = |membership: Membership, m: Media| -> String {
			let mut db = test_db();
			let id = db.add(m, "john".into()).rlock().id;
			let view = db.create_view(
				"john".into(),
				"v".into(),
				membership,
				flat(Membership::default()).layout,
				Order::default(),
			);
			let (_, result) = db
				.fence_view("john", view.id, &[id], &[], &no_tell(), &no_ask())
				.unwrap();
			assert!(result.added.is_empty(), "this one must refuse");
			result.refused[0].why.clone()
		};
		let counter_view = |want: bool| Membership {
			all_of: vec![Filter::Counted(want)],
			..Default::default()
		};
		let mut stowed = media(1, Some(Arrival::ingested("r1")), None);
		stowed.counted = false;
		let counter = refuse_with(counter_view(true), stowed);
		assert!(counter.contains("Put it on the counter"), "{counter}");

		let attic = refuse_with(
			counter_view(false),
			media(1, Some(Arrival::dropped("b1")), None),
		);
		assert!(attic.contains("stays on the counter"), "{attic}");

		let promoted = refuse_with(
			counter_view(false),
			media(1, Some(Arrival::ingested("r1")), None),
		);
		assert!(promoted.contains("Take it off"), "{promoted}");
	}

	/// A shelf is a judgment, so a drop into one is a told — and it rides
	/// across **structured**: `POST /correct` has a `shelf` field, and
	/// lanli's shelf reader reads told rows' `shelf`, never labels, so a
	/// box with no model agrees with the view.
	#[test]
	fn a_shelf_drop_is_a_told_because_a_shelf_is_a_judgment() {
		let mut db = test_db();
		let id = db
			.add(media(1, Some(Arrival::dropped("b1")), None), "john".into())
			.rlock()
			.id;
		let view = db.create_view(
			"john".into(),
			"tucked".into(),
			Membership {
				all_of: vec![Filter::Shelf(ShelfFacet::Tuck.into())],
				..Default::default()
			},
			flat(Membership::default()).layout,
			Order::default(),
		);
		let calls: std::cell::RefCell<Vec<Told>> = Default::default();
		let tell = |_: &[String], told: &Told| -> Result<(), String> {
			calls.borrow_mut().push(told.clone());
			Ok(())
		};
		// lanli's shelf resolution, answered: the told made `Tuck` true.
		let tuck = |f: &[Filter]| -> Result<BTreeSet<MediaId>, String> {
			assert_eq!(f, [Filter::Shelf(ShelfFacet::Tuck.into())]);
			Ok([id].into())
		};
		let (_, result) = db
			.fence_view("john", view.id, &[id], &[], &tell, &tuck)
			.unwrap();
		assert_eq!(result.added, vec![id], "{:?}", result.refused);
		let told = calls.borrow()[0].clone();
		assert_eq!(told.text, "This belongs on the tuck shelf.");
		assert_eq!(
			told.shelf.as_deref(),
			Some("tuck"),
			"the shelf rides across as a shelf — a label is not what the shelf reader reads"
		);
		assert_eq!(told.label, None, "and it is not smuggled in as a label");
		assert_eq!(
			correct_body(&["b3".to_string()], &told),
			serde_json::json!({
				"b3s": ["b3"],
				"text": "This belongs on the tuck shelf.",
				"shelf": "tuck",
			})
		);
	}

	/// …and the reason it matters under the new rule: the view holds the
	/// dropped record because the question answers `Filter::Shelf`, not
	/// because the fence remembers the drop.
	#[test]
	fn a_shelf_drop_lands_because_the_question_answers_the_shelf() {
		let mut db = test_db();
		let id = db.add(media(1, None, None), "john".into()).rlock().id;
		let view = db.create_view(
			"john".into(),
			"tucked".into(),
			Membership {
				all_of: vec![Filter::Shelf(ShelfFacet::Tuck.into())],
				..Default::default()
			},
			flat(Membership::default()).layout,
			Order::default(),
		);
		let calls: std::cell::RefCell<Vec<Told>> = Default::default();
		let tell = |_: &[String], told: &Told| -> Result<(), String> {
			calls.borrow_mut().push(told.clone());
			Ok(())
		};
		// lanli's shelf resolution, answered: the told made `Tuck` true.
		let tuck = |f: &[Filter]| -> Result<BTreeSet<MediaId>, String> {
			assert_eq!(f, [Filter::Shelf(ShelfFacet::Tuck.into())]);
			Ok([id].into())
		};
		let (view, result) = db
			.fence_view("john", view.id, &[id], &[], &tell, &tuck)
			.unwrap();
		assert_eq!(result.added, vec![id], "{:?}", result.refused);
		assert_eq!(view.fence.in_, vec![id], "the drop is recorded");
		assert_eq!(calls.borrow()[0].shelf.as_deref(), Some("tuck"));
		assert!(
			db.resolve_view("john", &view, &tuck).unwrap().contains(&id),
			"the question answers the shelf the told wrote"
		);
	}

	/// **A drag-out always works, for every filter kind, always** — the
	/// seam's invariant, re-checked against every filter this seam added.
	/// A view someone can't take something out of is a view that lies.
	#[test]
	fn a_drag_out_works_for_every_new_filter_kind_too() {
		for membership in [
			Membership {
				all_of: vec![Filter::Machine("laptop".into())],
				..Default::default()
			},
			Membership {
				all_of: vec![Filter::Counted(true)],
				..Default::default()
			},
			Membership {
				all_of: vec![Filter::Shelf(ShelfFacet::Keep.into())],
				..Default::default()
			},
			Membership {
				all_of: vec![Filter::Near {
					seed: Seed::Item(1u64.into()),
					threshold: Some(0.5),
				}],
				..Default::default()
			},
			Membership {
				all_of: vec![Filter::Unknown(serde_json::json!({"type": "hologram"}))],
				..Default::default()
			},
			Membership {
				all_of: vec![Filter::DateRange {
					from: None,
					to: None,
					within: Some(Window::D7),
					clock: Some(Clock::Mtime),
				}],
				..Default::default()
			},
		] {
			let mut db = test_db();
			let id = db
				.add(media(1, Some(Arrival::dropped("b1")), None), "john".into())
				.rlock()
				.id;
			let view = db.create_view(
				"john".into(),
				"v".into(),
				membership.clone(),
				flat(Membership::default()).layout,
				Order::default(),
			);
			let (view, result) = db
				.fence_view("john", view.id, &[], &[id], &no_tell(), &no_ask())
				.unwrap();
			assert!(
				result.refused.is_empty(),
				"a drag-out never refuses: {membership:?}"
			);
			assert_eq!(view.fence.out, vec![id], "{membership:?}");
		}
	}
}
