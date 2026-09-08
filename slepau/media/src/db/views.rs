//! Views (`docs/kurji.md`, "Views — membership, layout, fence"; the
//! ratified contract at the phase 7 brief's `CONTRACT-views.md`): the unit
//! of organization, and the only one. A view is membership + layout +
//! fence — kurji resolves the filters it owns (kind, date, arrival,
//! batch, folder) over its own facts; meaning filters (label, person,
//! event, text) are lanli's, resolved through `POST /lanli/resolve` and
//! folded in by set arithmetic. **Seam 2** builds membership + layout +
//! the starter set, read-only; the fence (seam 3) is defined here so
//! views round-trip with an empty one, with no verbs yet.

use std::collections::BTreeSet;

use common::{proquint::Proquint, utils::get_secs};
use serde::{Deserialize, Serialize};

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
	#[serde(default)]
	pub fence: Fence,
	pub created: u64,
	/// A worked example, minted the first time a person's views are asked
	/// for ([`DB::ensure_starters`]) — deletable, and nothing breaks when
	/// it goes: no code may assume a starter exists.
	#[serde(default)]
	pub starter: bool,
}

/// A query over the whole corpus: `all of / any of / none of` groups of
/// flat filters, one level of nesting — never a `Filter` holding another
/// `Membership` — plus the user's real folders, held whole, by reference.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
#[serde(default)]
pub struct Membership {
	pub all_of: Vec<Filter>,
	pub any_of: Vec<Filter>,
	pub none_of: Vec<Filter>,
	/// Real tree paths (`docs/anchor.md`'s tree — `hosts/<machine>/…`
	/// until M3's canonical `tree/` lands), by reference: the actual
	/// folder, whole, never copied.
	pub folders: Vec<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum Filter {
	/// media resolves — off [`KindFacet::matches`].
	Kind(KindFacet),
	/// media resolves — off [`Media::taken`], inclusive both ends.
	DateRange {
		#[serde(default)]
		from: Option<u64>,
		#[serde(default)]
		to: Option<u64>,
	},
	/// media resolves — [`Media::arrival`]'s `how`.
	Arrival(Arrived),
	/// media resolves — [`Media::arrival`]'s `batch`, verbatim.
	Batch(String),
	/// lanli resolves.
	Label(String),
	/// lanli resolves.
	Person(String),
	/// lanli resolves.
	Event(String),
	/// lanli resolves — caption/seen/told text.
	Text(String),
}

impl Filter {
	/// Whether media can judge this filter alone, off the record. The
	/// meaning quartet (label/person/event/text) never is — lanli owns
	/// meaning, and this is the line that keeps it that way
	/// (`docs/kurji.md`: "the division that keeps lanli a placard-writer").
	pub fn is_local(&self) -> bool {
		!matches!(
			self,
			Filter::Label(_) | Filter::Person(_) | Filter::Event(_) | Filter::Text(_)
		)
	}

	/// Judges a local filter against one record. Never called with a
	/// meaning filter — [`DB::resolve_membership`] detours those through
	/// lanli before a single record is looked at. `pub(super)` so
	/// `DB::on_the_counter` (defined in the parent `db` module) can route
	/// its Arrival check through the same code the general resolver uses.
	pub(super) fn matches_local(&self, media: &Media) -> bool {
		match self {
			Filter::Kind(k) => k.matches(media),
			Filter::DateRange { from, to } => {
				let Some(taken) = media.taken else {
					return false;
				};
				let ts = taken.ts;
				from.is_none_or(|f| ts >= 0 && ts as u64 >= f)
					&& to.is_none_or(|t| ts >= 0 && (ts as u64) <= t)
			},
			Filter::Arrival(how) => media.arrival.as_ref().is_some_and(|a| a.how == *how),
			Filter::Batch(b) => media.arrival.as_ref().is_some_and(|a| &a.batch == b),
			Filter::Label(_) | Filter::Person(_) | Filter::Event(_) | Filter::Text(_) => {
				unreachable!("meaning filters never reach matches_local")
			},
		}
	}

	/// The wire shape lanli's `POST /resolve` reads
	/// (`{filters: [{label|person|event|text: "…"}, …]}`,
	/// `slepau/lanli/src/resolve.rs`) — only ever called with a meaning
	/// filter, and deliberately not this enum's own `Filter` serde shape
	/// (`{type, value}`): the two are different wires for different
	/// readers.
	fn meaning_wire(&self) -> serde_json::Value {
		match self {
			Filter::Label(v) => serde_json::json!({ "label": v }),
			Filter::Person(v) => serde_json::json!({ "person": v }),
			Filter::Event(v) => serde_json::json!({ "event": v }),
			Filter::Text(v) => serde_json::json!({ "text": v }),
			Filter::Kind(_)
			| Filter::DateRange { .. }
			| Filter::Arrival(_)
			| Filter::Batch(_) => {
				unreachable!("meaning_wire only ever called with a meaning filter")
			},
		}
	}
}

/// Presentation, not a place: computed at render, never stored per record
/// and never a directory in the database (`docs/kurji.md`: "Layout is a
/// spec, not a place").
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Layout {
	pub shape: Shape,
	pub name: NameScheme,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum Shape {
	Flat,
	ByDate,
	ByPerson,
	ByKind,
	/// `group-by-<label>` — the label named, not the word "label".
	GroupBy(String),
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

/// The view's accumulated human words — seam 3, defined here so a view
/// round-trips with an empty one (`docs/kurji.md`: "define Fence in the
/// record so the shape is there... build no verbs for it").
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
#[serde(default)]
pub struct Fence {
	/// Hand-added — a drop-in's told, once seam 3 writes one.
	#[serde(rename = "in")]
	pub in_: Vec<MediaId>,
	/// Hand-removed — the built-in `none of`.
	pub out: Vec<MediaId>,
}

/// What lanli answers a meaning ask with, or why it can't — a closure so
/// the crate's own tests can fake the door before `POST /lanli/resolve`
/// exists (a different agent's seam, same wave): see
/// [`DB::resolve_membership`]'s doc for the contract an implementation
/// must uphold, and [`lanli_ask`] for the real one.
pub type AskLanli<'a> = dyn Fn(&[Filter]) -> Result<BTreeSet<MediaId>, String> + 'a;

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

/// Where lanli listens, media's own copy of the cross-service discovery
/// rule (`progra::anchor::media_url`, `tavla::config::lanli_url`):
/// `MEDIA_LANLI_URL`/`LANLI_URL`, else `MEDIA_LANLI_SOCKET`/`LANLI_SOCKET`
/// dressed as a loopback URL. `None` means this box has no lanli — the
/// honest-absent line, same as a lanli that's merely down.
fn lanli_url() -> Option<String> {
	common::conf::Conf::var(crate::serve::SERVICE, "LANLI_URL").or_else(|| {
		common::conf::Conf::var(crate::serve::SERVICE, "LANLI_SOCKET")
			.map(|v| format!("http://{}", v.replace("0.0.0.0", "127.0.0.1")))
	})
}

/// The real door: `POST {lanli}/resolve {filters: […]} → {ids: […]}`
/// (the shape the phase 7 brief ratified — B2 builds the lanli side of it
/// in the same wave). A blocking call is fine here: view resolution is
/// nowhere near the hot media-serving path, and both the socket dispatch
/// and the REST handlers that call this are already synchronous.
///
/// `token` is the asker's own `auth` cookie ([`auth_cookie`]) — an empty
/// one still asks (a public/logged-out caller has views of their own to
/// resolve against, same as any door), lanli's own auth decides the rest.
pub fn lanli_ask(
	token: &str,
) -> impl Fn(&[Filter]) -> Result<BTreeSet<MediaId>, String> + '_ {
	move |filters: &[Filter]| {
		let Some(base) = lanli_url() else {
			return Err(
				"Meaning filters (label, person, event, text) need lanli, and this box has \
				 none configured."
					.into(),
			);
		};
		let body = serde_json::json!({
			"filters": filters.iter().map(Filter::meaning_wire).collect::<Vec<_>>()
		});
		let res = reqwest::blocking::Client::new()
			.post(format!("{base}/resolve"))
			.header(reqwest::header::COOKIE, format!("auth={token}"))
			.header("x-real-ip", "127.0.0.1")
			.json(&body)
			.send()
			.map_err(|e| format!("lanli didn't answer: {e}"))?;
		if !res.status().is_success() {
			return Err(format!("lanli said no: {}", res.status()));
		}
		let value: serde_json::Value = res.json().map_err(|e| e.to_string())?;
		Ok(
			value["ids"]
				.as_array()
				.into_iter()
				.flatten()
				.filter_map(|v| v.as_str())
				.filter_map(|s| MediaId::from_quint(s).ok())
				.collect(),
		)
	}
}

impl DB {
	fn new_view_id(&self) -> ViewId {
		let mut id;
		let mut i = 0;
		loop {
			id = Default::default();
			if !self.views.contains_key(&id) {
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
	fn persist_view(&mut self, view: &View) {
		self.views.insert(view.id, view.clone());
		if self.spine.is_some() {
			let mut rows = spine::Rows::default();
			rows.views_put = Some(serde_json::to_vec(&self.views).unwrap_or_default());
			self.spine_commit(
				rows,
				vec![Op::ViewSet { view: view.clone() }],
				&view.owner,
				true,
			);
		}
	}

	/// The memory half of [`Op::ViewSet`]/[`Op::ViewDel`] — the replay
	/// path, so it must never write through.
	pub(crate) fn apply_view_set(&mut self, view: &View) {
		self.views.insert(view.id, view.clone());
	}
	pub(crate) fn apply_view_del(&mut self, id: ViewId) { self.views.remove(&id); }

	/// The starter set (`docs/kurji.md`, "The starter set"): three worked
	/// examples, minted once per person the first time their views are
	/// asked for. Nothing else ever checks for their presence — deleting
	/// one is exactly as safe as deleting any other.
	pub fn ensure_starters(&mut self, owner: &str) {
		if self.views.values().any(|v| v.owner == owner) {
			return;
		}
		let day_secs = 24 * 60 * 60;
		let starters = [
			("timeline", Membership::default(), Layout {
				shape: Shape::ByDate,
				name: NameScheme::Given,
			}),
			(
				"added by hand",
				Membership {
					all_of: vec![Filter::Arrival(Arrived::Drop)],
					..Default::default()
				},
				Layout {
					shape: Shape::Flat,
					name: NameScheme::Given,
				},
			),
			(
				"recent arrivals",
				Membership {
					all_of: vec![Filter::DateRange {
						from: Some(get_secs().saturating_sub(30 * day_secs)),
						to: None,
					}],
					..Default::default()
				},
				Layout {
					shape: Shape::ByDate,
					name: NameScheme::Given,
				},
			),
		];
		for (name, membership, layout) in starters {
			let view = View {
				id: self.new_view_id(),
				name: name.into(),
				owner: owner.into(),
				membership,
				layout,
				fence: Fence::default(),
				created: get_secs(),
				starter: true,
			};
			self.persist_view(&view);
		}
	}

	/// The asker's views, whole — minting the starter set first if this is
	/// the first time they've been asked for.
	pub fn views_of(&mut self, owner: &str) -> Vec<View> {
		self.ensure_starters(owner);
		let mut out: Vec<View> = self
			.views
			.values()
			.filter(|v| v.owner == owner)
			.cloned()
			.collect();
		out.sort_by_key(|v| v.created);
		out
	}

	pub fn get_view(&self, id: ViewId, owner: &str) -> Option<View> {
		self.views.get(&id).filter(|v| v.owner == owner).cloned()
	}

	pub fn create_view(
		&mut self,
		owner: String,
		name: String,
		membership: Membership,
		layout: Layout,
	) -> View {
		let view = View {
			id: self.new_view_id(),
			name,
			owner,
			membership,
			layout,
			fence: Fence::default(),
			created: get_secs(),
			starter: false,
		};
		self.persist_view(&view);
		view
	}

	/// Edits membership/layout/name — `None` leaves a field untouched.
	/// Errors name the door a stranger or a typo actually hit, never
	/// leaking whether someone else's id exists.
	pub fn edit_view(
		&mut self,
		id: ViewId,
		owner: &str,
		name: Option<String>,
		membership: Option<Membership>,
		layout: Option<Layout>,
	) -> Result<View, String> {
		let mut view = self
			.get_view(id, owner)
			.ok_or_else(|| "No view like that — it may have been deleted.".to_string())?;
		if let Some(name) = name {
			view.name = name;
		}
		if let Some(membership) = membership {
			view.membership = membership;
		}
		if let Some(layout) = layout {
			view.layout = layout;
		}
		self.persist_view(&view);
		Ok(view)
	}

	/// Deletes a view — a starter deletes like any other
	/// (`docs/kurji.md`), and nothing else in this crate reads `views`
	/// except through this owner-scoped API, so nothing breaks.
	pub fn delete_view(&mut self, id: ViewId, owner: &str) -> Result<(), String> {
		if !self.get_view(id, owner).is_some() {
			return Err("No view like that — it may have been deleted.".into());
		}
		self.views.remove(&id);
		if self.spine.is_some() {
			let mut rows = spine::Rows::default();
			rows.views_put = Some(serde_json::to_vec(&self.views).unwrap_or_default());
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
	/// everything, exactly what the `timeline` starter needs. The moment
	/// anything is set — a filter group or a folder — the filter groups
	/// stop being vacuously true and answer only what they actually say;
	/// folders still union in on top. That is why `all_of: []` on a view
	/// that also names `folders` contributes nothing instead of
	/// everything.
	///
	/// `Err` is the honest-absent line (`docs/kurji.md`, "What must not
	/// happen"): at least one meaning filter was asked and lanli couldn't
	/// answer. Never a plausible subset — the caller must not fall back to
	/// the local-only match on this path.
	pub fn resolve_membership(
		&self,
		owner: &str,
		membership: &Membership,
		ask_lanli: &AskLanli,
	) -> Result<BTreeSet<MediaId>, String> {
		let groups_empty = membership.all_of.is_empty()
			&& membership.any_of.is_empty()
			&& membership.none_of.is_empty();
		let universe = self.owned(owner);
		if groups_empty && membership.folders.is_empty() {
			// Totally empty: the timeline starter's "everything".
			return Ok(universe.iter().map(|m| m.read().unwrap().id).collect());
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
			return Ok(result);
		}

		// lanli's own door ANDs a whole request's filters together
		// (`slepau/lanli/src/resolve.rs`) — the right shape for one
		// `all_of` clause, wrong for `any_of`'s OR. So each distinct
		// meaning filter is asked on its own, once, and looked back up by
		// value: `all_of`'s intersection and `any_of`'s union both fall
		// out of the same per-filter answer, and a filter repeated across
		// groups costs one ask, not two.
		let mut meaning_answers: Vec<(&Filter, BTreeSet<MediaId>)> = Vec::new();
		for f in membership
			.all_of
			.iter()
			.chain(membership.any_of.iter())
			.chain(membership.none_of.iter())
			.filter(|f| !f.is_local())
		{
			if meaning_answers.iter().any(|(seen, _)| *seen == f) {
				continue;
			}
			meaning_answers.push((f, ask_lanli(std::slice::from_ref(f))?));
		}
		let matches = |f: &Filter, media: &Media| -> bool {
			if f.is_local() {
				f.matches_local(media)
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
				let media = locked.read().unwrap();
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
		Ok(result)
	}

	/// The members of a real tree folder, owner-scoped: every file entry
	/// under `path` whose blob is a record `owner` holds
	/// (`docs/kurji.md`: "folders (real tree paths, held whole)"). An
	/// unresolvable path (a typo, a folder since renamed) answers empty,
	/// not an error — a folder reference is a fact about the tree, and a
	/// missing one is honestly nothing, the same way an unknown id is.
	fn folder_members(&self, owner: &str, path: &str) -> BTreeSet<MediaId> {
		let owned_ids: BTreeSet<MediaId> = self
			.owned(owner)
			.iter()
			.map(|m| m.read().unwrap().id)
			.collect();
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

	/// Walks `a/b/c` from the tree's root, one [`tree::Tree::lookup`] per
	/// segment — `None` the moment a segment doesn't exist.
	fn resolve_tree_path(&self, path: &str) -> Option<tree::EntryId> {
		let mut cur = tree::Tree::root();
		for seg in path.split('/').filter(|s| !s.is_empty()) {
			cur = self.tree.lookup(cur, seg)?;
		}
		Some(cur)
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::db::{
		Arrival,
		meta::FileMeta,
		tree::{EntryKind, Stat},
	};

	fn test_db() -> DB { DB::default() }

	fn media(id: u64, arrival: Option<Arrival>, taken_ts: Option<i64>) -> Media {
		Media {
			id: id.into(),
			meta: FileMeta::from(&vec![id as u8]),
			arrival,
			taken: taken_ts.map(|ts| crate::db::taken::Taken {
				ts,
				confidence: crate::db::taken::Confidence::Told,
			}),
			..Default::default()
		}
	}

	/// A view nobody has touched yet is the timeline starter's whole
	/// point: no filters, no folders, everything.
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
			"everything, per the timeline starter's contract"
		);
	}

	/// `all_of: [Arrival(Drop)]` is "added by hand", exactly — the tier's
	/// old meaning job, done as a filter over a provenance fact.
	#[test]
	fn arrival_drop_matches_only_hand_drops() {
		let mut db = test_db();
		let dropped = db
			.add(media(1, Some(Arrival::dropped("b1")), None), "john".into())
			.read()
			.unwrap()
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
			.read()
			.unwrap()
			.id;
		db.add(media(2, None, Some(500)), "john".into());
		db.add(media(3, None, None), "john".into()); // undated never matches a date range
		let membership = Membership {
			all_of: vec![Filter::DateRange {
				from: Some(1_000),
				to: None,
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
		let a = db
			.add(media(1, None, None), "john".into())
			.read()
			.unwrap()
			.id;
		let b = db
			.add(media(2, None, None), "john".into())
			.read()
			.unwrap()
			.id;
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
		let a = db
			.add(media(1, None, None), "john".into())
			.read()
			.unwrap()
			.id;
		db.add(media(2, None, None), "john".into()); // not in the folder
		let a_hash = db.get(a).unwrap().read().unwrap().meta.b3().unwrap();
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

	/// The starter set mints once, is a worked example (no code assumes it
	/// exists), and each starter reproduces its own doc'd definition.
	#[test]
	fn starters_mint_once_and_match_their_own_docs() {
		let mut db = test_db();
		let dropped = db
			.add(media(1, Some(Arrival::dropped("b1")), None), "john".into())
			.read()
			.unwrap()
			.id;
		db.add(
			media(2, Some(Arrival::ingested("run")), None),
			"john".into(),
		);

		let first = db.views_of("john");
		assert_eq!(first.len(), 3, "timeline, added by hand, recent arrivals");
		let names: Vec<&str> = first.iter().map(|v| v.name.as_str()).collect();
		assert!(names.contains(&"timeline"));
		assert!(names.contains(&"added by hand"));
		assert!(names.contains(&"recent arrivals"));
		assert!(first.iter().all(|v| v.starter));

		// Asking again mints nothing new
		let second = db.views_of("john");
		assert_eq!(
			first.iter().map(|v| v.id).collect::<Vec<_>>(),
			second.iter().map(|v| v.id).collect::<Vec<_>>()
		);

		// "added by hand" is exactly the old curated wing's filter
		let added_by_hand = first.iter().find(|v| v.name == "added by hand").unwrap();
		let ask = |_: &[Filter]| -> Result<BTreeSet<MediaId>, String> { Ok(BTreeSet::new()) };
		let ids = db
			.resolve_membership("john", &added_by_hand.membership, &ask)
			.unwrap();
		assert_eq!(ids, [dropped].into());

		// A starter deletes like any other, and nothing breaks
		db.delete_view(added_by_hand.id, "john").unwrap();
		assert_eq!(db.views_of("john").len(), 2);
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
		);
		assert!(db.get_view(view.id, "mallory").is_none());
		assert!(
			db.edit_view(view.id, "mallory", Some("stolen".into()), None, None)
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
		);
		assert!(!view.starter);
		let edited = db
			.edit_view(
				view.id,
				"john",
				Some("quicker".into()),
				Some(Membership {
					all_of: vec![Filter::Kind(KindFacet::Image)],
					..Default::default()
				}),
				None,
			)
			.unwrap();
		assert_eq!(edited.name, "quicker");
		assert_eq!(edited.layout.shape, Shape::Flat, "untouched field stays");
		db.delete_view(view.id, "john").unwrap();
		assert!(db.get_view(view.id, "john").is_none());
	}
}
