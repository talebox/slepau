//! The rendered half — what a person actually browses.
//!
//! `index` is the facet tree, derived from `facts` × `labels` × `events`
//! × `clusters` and never persisted: drop the spine, re-sweep, and the
//! same keys come back. Everything here is a *render* — a fold takes a
//! burst of near-identical shots down to one timeline row without ever
//! taking a row out of `facts`, and every scoping join happens at query
//! time, against the asker.

use std::collections::{BTreeMap, BTreeSet};

use common::proquint::Proquint;
use serde_json::{Value, json};

use super::{B3, DB, Facts};

impl DB {
	/// Tier 2's rendered labels, label → member → score (`crate::search`
	/// reads them).
	pub(crate) fn labels(&self) -> &BTreeMap<String, BTreeMap<B3, f32>> { &self.labels }

	/// The judgment cache's rendered event names, event → member → score —
	/// the vocabulary door's other half (`crate::resolve::vocabulary`).
	pub(crate) fn events(&self) -> &BTreeMap<String, BTreeMap<B3, f32>> { &self.events }

	/// The floor's own labels, label → members — every rule that fired
	/// (`smuni::rules`), gathered off the facts. Deterministic, so every
	/// member of one scores 1.0.
	pub(crate) fn rule_labels(&self) -> &BTreeMap<String, BTreeSet<B3>> {
		&self.rule_labels
	}

	/// Everything the box believes wears `label`, with a score each: the
	/// rules that fired (1.0 — a rule is the most certain thing here) and
	/// the pass's rendered topics, at whatever confidence they were
	/// rendered with. The best score wins where both say it.
	///
	/// Household-wide and unscoped, and **unfloored** — the caller's `min`
	/// is what decides ([`crate::resolve`]); told words join it there.
	pub(crate) fn label_scores(&self, name: &str) -> BTreeMap<B3, f32> {
		let mut out: BTreeMap<B3, f32> = self
			.rule_labels
			.get(name)
			.into_iter()
			.flatten()
			.map(|b3| (*b3, 1.0))
			.collect();
		for (b3, score) in self.labels.get(name).into_iter().flatten() {
			let slot = out.entry(*b3).or_insert(*score);
			*slot = slot.max(*score);
		}
		out
	}

	/// Everything the box believes belongs to the event `name`, scored —
	/// [`Self::label_scores`]'s twin, with no rule tier behind it: no
	/// deterministic rule ever names an occasion.
	pub(crate) fn event_scores(&self, name: &str) -> BTreeMap<B3, f32> {
		self.events.get(name).cloned().unwrap_or_default()
	}

	/// **A** near-dup cluster `b3` sits in — its name and every member,
	/// whole (`smuni::clusters`, seam 8) — the first by cluster key.
	/// `None` outside any cluster: no phash, nothing close enough, or no
	/// company at all.
	///
	/// Not *the* cluster: a component cuts into one group per owner
	/// (`smuni::clusters`' owner closure), so a co-owned photo sits in one
	/// cut per person and this answers the lexicographically first of
	/// them — whoever's it is. That made it the wrong question for a
	/// reader (a household-wide count and a stranger's file name on
	/// anna's leaf) and for the look (a caption lent uphill), so nothing
	/// asks it any more: a reader is shown their own cut
	/// ([`Self::dup_cut`]), the look walks every cut it may borrow from
	/// ([`Self::dups_of`]).
	///
	/// Kept as the reference the index is proved against — the linear
	/// scan over `clusters` it replaced answered exactly this, and
	/// `db::tests` still holds it to that.
	#[cfg(test)]
	pub(super) fn dup_of(&self, b3: &B3) -> Option<(&str, &BTreeSet<B3>)> {
		let name = self.dup_index.get(b3)?.first()?;
		self
			.clusters
			.get_key_value(name)
			.map(|(name, members)| (name.as_str(), members))
	}

	/// The near-dup cut to show `user`, and **how much of it is theirs** —
	/// the one a `dups/<cluster>/` listing of theirs would actually fill.
	/// `None` where they see no company at all.
	///
	/// A component cuts into one owner-closed group per owner, and the
	/// cuts overlap (`smuni::clusters`, D2's ruling): the cut to read is
	/// the one holding the most of the asker's own, first by cluster key
	/// where two hold the same. Everything a person is told about a fold
	/// then comes from that cut alone — the count they could go and see,
	/// and a name derived off their own hash-smallest member rather than
	/// off a housemate's file name.
	fn dup_cut(&self, user: &str, b3: &B3) -> Option<(&str, usize)> {
		let mut best: Option<(&str, usize)> = None;
		for (name, members) in self.dups_of(b3) {
			let mine = members
				.iter()
				.filter(|b3| self.facts.get(*b3).is_some_and(|f| f.owners.contains(user)))
				.count();
			if best.is_none_or(|(_, most)| mine > most) {
				best = Some((name, mine));
			}
		}
		best
	}

	/// The content behind one kurji media id — the route to the bytes
	/// read backwards. `None` for an id this box has never derived a fact
	/// for, which is "not yet", not "no such thing".
	pub fn by_media(&self, id: &str) -> Option<&B3> { self.media_index.get(id) }

	/// Every near-dup cluster `b3` sits in, by cluster key. A member
	/// co-owned across a household sits in one owner-closed cut per
	/// owner, and the cuts overlap on purpose (D2's ruling): the one a
	/// person should read is the one their own name is in
	/// ([`Self::dup_cut`]), and the one a caption may come from is any
	/// whose representative covers them (`DB::look_of`).
	pub fn dups_of(&self, b3: &B3) -> impl Iterator<Item = (&str, &BTreeSet<B3>)> {
		self
			.dup_index
			.get(b3)
			.into_iter()
			.flatten()
			.filter_map(|name| self.clusters.get_key_value(name))
			.map(|(name, members)| (name.as_str(), members))
	}

	// ── the pass's output → facets ──────────────────────────────

	/// Replaces the rendered topic labels wholesale (the pass re-derives
	/// them from the judgment cache — regenerable by construction).
	/// Answers whether facets moved. Scores ride in with the members:
	/// everything the pass rendered is kept, and the floor is a reader's
	/// question, not a writer's.
	#[cfg(test)]
	pub fn set_labels(&mut self, labels: BTreeMap<String, BTreeMap<B3, f32>>) -> bool {
		if labels == self.labels {
			return false;
		}
		self.labels = labels;
		self.rebuild_index();
		true
	}

	/// Replaces the rendered event names wholesale — same lifecycle as
	/// `set_labels`, one placard field over.
	#[cfg(test)]
	pub fn set_events(&mut self, events: BTreeMap<String, BTreeMap<B3, f32>>) -> bool {
		if events == self.events {
			return false;
		}
		self.events = events;
		self.rebuild_index();
		true
	}

	/// Both rendered maps in one swap and one rebuild. The pass renders
	/// them together off one walk of the judgment cache and lands them
	/// one after the other, so the index it built in between is a whole
	/// pass over the facts that nobody ever reads — and it is built under
	/// the write guard, where every door on the box waits for it.
	///
	/// The pair each keep their own entry point for one phase while the
	/// pass moves over (`set_labels`, `set_events`).
	pub fn set_labels_events(
		&mut self,
		labels: BTreeMap<String, BTreeMap<B3, f32>>,
		events: BTreeMap<String, BTreeMap<B3, f32>>,
	) -> bool {
		if labels == self.labels && events == self.events {
			return false;
		}
		self.labels = labels;
		self.events = events;
		self.rebuild_index();
		true
	}

	/// How many near-dup cuts the ladder is holding right now — what a
	/// pass reports when it skipped re-folding because nothing moved
	/// (`crate::pass`, D7).
	pub fn clusters_len(&self) -> usize { self.clusters.len() }

	/// Replaces the near-dup clusters wholesale, naming each group
	/// `<stem>_<quint>` off its hash-smallest member — deterministic, so
	/// the same corpus names the same clusters on any machine.
	///
	/// One component now cuts into one owner-closed group per owner
	/// (`smuni::clusters`, D2's ruling), and two cuts of the same
	/// component can share their hash-smallest member — so the name is no
	/// longer unique by construction, and the map it goes into would drop
	/// one of them on the floor. A contested name takes a second quint
	/// off the member set itself: still deterministic, still the same on
	/// any machine, and derived from content rather than from whose cut it
	/// is — no username ever belongs in a facet path.
	pub fn set_clusters(&mut self, groups: Vec<BTreeSet<B3>>) -> bool {
		let mut wanted: Vec<(String, BTreeSet<B3>)> = Vec::new();
		for group in groups {
			let Some(first) = group.first() else { continue };
			let stem = self
				.facts
				.get(first)
				.map(|f| smuni::clusters::norm_stem(&f.name).replace('/', "-"))
				.filter(|s| !s.is_empty())
				.unwrap_or_else(|| "dup".into());
			wanted.push((format!("{stem}_{}", quint_of(first)), group));
		}
		// Every contestant for a name takes the suffix, not just the ones
		// after the first: a cluster's name then depends on the corpus
		// alone, never on the order the ladder handed its cuts over.
		let mut taken: BTreeMap<&str, usize> = BTreeMap::new();
		for (name, _) in &wanted {
			*taken.entry(name.as_str()).or_default() += 1;
		}
		let contested: BTreeSet<String> = taken
			.into_iter()
			.filter(|(_, n)| *n > 1)
			.map(|(name, _)| name.to_string())
			.collect();
		let mut named = BTreeMap::new();
		for (name, group) in wanted {
			let name = match contested.contains(&name) {
				true => format!("{name}_{}", members_mark(&group)),
				false => name,
			};
			named.insert(name, group);
		}
		if named == self.clusters {
			return false;
		}
		self.clusters = named;
		self.reindex_dups();
		self.rebuild_index();
		true
	}

	/// Rebuilds [`Self::dups_of`]'s map — member → every cluster key it
	/// sits in. The one write path is [`Self::set_clusters`], which owns
	/// `clusters`; nothing else may move either.
	fn reindex_dups(&mut self) {
		self.dup_index.clear();
		for (name, members) in &self.clusters {
			for b3 in members {
				self.dup_index.entry(*b3).or_default().insert(name.clone());
			}
		}
	}

	/// Regenerates the index from `facts`, `labels`, `events` and
	/// `clusters` — called after a load and after every accepted
	/// derivation. Idempotent, and cheap at facts' scale.
	///
	/// The floor's own labels come with it: every rule that fired
	/// (`camera`, `screenshot`, `whatsapp`, `download`) files a
	/// `label/<rule>` key here, off `facts` alone. They cost no model and
	/// wait for no pass, which is the point — on a box with nothing
	/// configured they are the whole of what the box means, and until this
	/// they reached no facet, no vocabulary and no filter.
	///
	/// A near-dup cluster (`smuni::clusters`, seam 8) folds to one row on
	/// the timeline: every member but the hash-smallest — the same one
	/// [`Self::set_clusters`] names the cluster off — sits out of `date/…`
	/// so a burst of twelve reads as one row there. Folding is a render,
	/// never a hiding: every member still answers its own `kind/…`, its
	/// own `dups/<cluster>/` listing, and `/about?b3=` regardless.
	///
	/// And a member only ever folds into a row that actually stands **in
	/// its own place**: the representative has to sit in the very same
	/// `date/<year>/<month>` cell, and its owners have to cover the
	/// member's. Otherwise the fold is a hiding after all — two
	/// `IMG_1234.jpg` years apart would empty one month to fill another,
	/// an undated representative would take its whole cluster off the
	/// timeline, and a housemate's photo would stand in for one they
	/// can't see.
	pub fn rebuild_index(&mut self) {
		#[cfg(test)]
		{
			self.rebuilds += 1;
		}
		self.index.clear();
		self.rule_labels.clear();
		self.media_index.clear();
		// The floor's own labels, gathered off the facts: a rule fired, so
		// there is nothing to be unsure about and nothing to gate — and
		// the route to the bytes, the other way round, in the same walk
		for (b3, facts) in &self.facts {
			for label in &facts.labels {
				self
					.rule_labels
					.entry(label.clone())
					.or_default()
					.insert(*b3);
			}
			if !facts.media.is_empty() {
				self
					.media_index
					.entry(facts.media.clone())
					.or_insert_with(|| *b3);
			}
		}
		// b3 → the cluster representative it folds under, if any. A member
		// can sit in several cuts of one component now (D2's owner
		// closure), so it can be offered several reps: the first by
		// cluster key wins, named rather than left to insertion order. The
		// choice is safe whichever way it went — the guard below re-checks
		// the place and the owners per member, so a rep that doesn't stand
		// in this member's own cell simply declines to fold it — but a
		// reader deserves to know which one it is.
		let mut folded: BTreeMap<&B3, &B3> = BTreeMap::new();
		for members in self.clusters.values().filter(|m| m.len() > 1) {
			let rep = members.first().expect("len > 1");
			for b3 in members.iter().skip(1) {
				folded.entry(b3).or_insert(rep);
			}
		}
		// What each representative files under, and who may see it, once
		// per cluster instead of once per folded member: the guard below
		// asks the same two questions of the same handful of reps for
		// every one of a burst's twelve, and `keys_of` is two `format!`s
		// a piece.
		// **The household's clock, read once.** Every `date/…` key below is cut on
		// it (`Facts::day_of`): the family's months are the box's own months, and
		// the knob behind this is read once per rebuild rather than per row.
		let zone = common::household::zone();
		let reps: BTreeSet<&B3> = folded.values().copied().collect();
		let rep_stands: BTreeMap<&B3, (Vec<String>, &BTreeSet<String>)> = reps
			.into_iter()
			.filter_map(|rep| {
				self
					.facts
					.get(rep)
					.map(|r| (rep, (Self::keys_of(r, zone), &r.owners)))
			})
			.collect();
		for (b3, facts) in &self.facts {
			for key in Self::keys_of(facts, zone) {
				if key.starts_with("date/")
					&& folded.get(b3).is_some_and(|rep| {
						rep_stands.get(*rep).is_some_and(|(keys, owners)| {
							keys.contains(&key) && facts.owners.is_subset(owners)
						})
					}) {
					continue;
				}
				self.index.entry(key).or_default().insert(*b3);
			}
		}
		// The index is the *default* question's answer: a scored facet
		// files here at or above `judge::LABEL_FLOOR`, which is the gate
		// the facets have always shown. What falls below still lives in
		// `labels`/`events` whole, and a filter that asks lower finds it
		// (`crate::resolve`) — kept, not shown.
		for (prefix, map) in [("label", &self.labels), ("event", &self.events)] {
			for (key, members) in map {
				let above = members
					.iter()
					.filter(|(_, score)| **score >= crate::judge::LABEL_FLOOR)
					.map(|(b3, _)| *b3);
				let entry = self.index.entry(format!("{prefix}/{key}")).or_default();
				entry.extend(above);
				if entry.is_empty() {
					self.index.remove(&format!("{prefix}/{key}"));
				}
			}
		}
		for (key, members) in &self.rule_labels {
			self
				.index
				.entry(format!("label/{key}"))
				.or_default()
				.extend(members.iter().cloned());
		}
		for (key, members) in &self.clusters {
			self
				.index
				.entry(format!("dups/{key}"))
				.or_default()
				.extend(members.iter().cloned());
		}
	}

	fn visible<'a>(&'a self, user: &str, key: &str) -> Vec<(&'a B3, &'a Facts)> {
		self
			.index
			.get(key)
			.into_iter()
			.flatten()
			.filter_map(|b3| self.facts.get(b3).map(|f| (b3, f)))
			.filter(|(_, f)| f.owners.contains(user))
			.collect()
	}

	/// `facets` — every facet and how much of it the asker may see. The
	/// semantic facets (`label`, `event`, `dups`) list themselves only
	/// once they hold something the asker owns — nothing pretend. On a box
	/// with no model configured `label` is real all the same, and holds
	/// exactly the rules' own words (`camera`, `screenshot`, `whatsapp`,
	/// `download`): deterministic, free, and the whole of what that box
	/// means.
	pub fn facets(&self, user: &str) -> Value {
		let mine = self
			.facts
			.values()
			.filter(|f| f.owners.contains(user))
			.count();
		// by-date holds what has a real date — mtime dates nothing — and
		// a headline is what its own cells add up to. Counted off the
		// index like every other facet, because the timeline is the one
		// render that *folds*: a burst of twelve stands there as one row,
		// and a headline that counted the twelve would promise eleven
		// rows nobody can open (`dups/<cluster>/` is where they are).
		let dated = self.owned_under(user, "date");
		let mut out = vec![
			json!({ "facet": "date", "count": dated }),
			json!({ "facet": "kind", "count": mine }),
		];
		for facet in ["label", "event", "dups"] {
			let count = self.owned_under(user, facet);
			if count > 0 {
				out.push(json!({ "facet": facet, "count": count }));
			}
		}
		Value::Array(out)
	}

	/// How much of one facet the asker owns — counted off the index, so a
	/// facet's headline is exactly what its listing adds up to (a scored
	/// label below [`crate::judge::LABEL_FLOOR`] is in neither).
	fn owned_under(&self, user: &str, facet: &str) -> usize {
		let prefix = format!("{facet}/");
		self
			.index
			.range(prefix.clone()..)
			.take_while(|(k, _)| k.starts_with(&prefix))
			.flat_map(|(_, members)| members)
			.filter(|b3| self.facts.get(*b3).is_some_and(|f| f.owners.contains(user)))
			.collect::<BTreeSet<_>>()
			.len()
	}

	/// `facets/<path>` — dirs at the prefix, files at full depth. Every
	/// answer is scoped at query time: the index is household-wide, the
	/// listing joins back to what the asker owns before anything leaves.
	pub fn facet(&self, user: &str, path: &str) -> Result<Value, String> {
		let facet = path.split('/').next().unwrap_or_default();
		if !matches!(facet, "date" | "kind" | "label" | "event" | "dups") {
			return Err(format!("There's no '{facet}' facet."));
		}
		// Full-depth key: a file listing
		if self.index.contains_key(path) {
			return Ok(json!({ "dirs": [], "files": self.leaves(user, path) }));
		}
		// A prefix: derive the next level by range scan, counting only
		// what the asker may see
		let prefix = format!("{path}/");
		let mut dirs: BTreeMap<&str, usize> = BTreeMap::new();
		for key in self
			.index
			.range(prefix.clone()..)
			.take_while(|(k, _)| k.starts_with(&prefix))
			.map(|(k, _)| k)
		{
			let rest = &key[prefix.len()..];
			let name = rest.split('/').next().unwrap_or(rest);
			let count = self.visible(user, key).len();
			if count > 0 {
				*dirs.entry(name).or_default() += count;
			}
		}
		if dirs.is_empty() && facet != path {
			return Err("Nothing there.".into());
		}
		let dirs: Vec<Value> = dirs
			.into_iter()
			.map(|(name, count)| json!({ "name": name, "count": count }))
			.collect();
		Ok(json!({ "dirs": dirs, "files": [] }))
	}

	/// One key's members as facet leaves: contents, not entries — one
	/// photo on three old laptops is one row. Name clashes take the
	/// `_<quint>` suffix (dacru's convention) off the content hash; the
	/// hash-smallest member keeps the clean name, deterministically.
	fn leaves(&self, user: &str, key: &str) -> Vec<Value> {
		let members = self.visible(user, key);
		let mut by_name: BTreeMap<&str, Vec<(&B3, &Facts)>> = BTreeMap::new();
		for (b3, f) in members {
			by_name.entry(f.name.as_str()).or_default().push((b3, f));
		}
		let mut out = Vec::new();
		for (name, group) in by_name {
			for (i, (b3, f)) in group.iter().enumerate() {
				let name = if i == 0 {
					name.to_string()
				} else {
					quint_suffixed(name, b3)
				};
				let mut leaf = json!({
					"name": name,
					"b3": b3,
					"media": f.media,
					"size": f.size,
					"mtime": f.mtime,
				});
				// What the look saw and what people said ride the leaf
				if !f.caption.is_empty() {
					leaf["caption"] = json!(f.caption);
				}
				// `told_owned` and not `told_for`: `visible` already joined
				// every member here against the asker, so the ownership
				// guard `told_for` opens with is a second lookup with a
				// known answer — the fence below it (a word reaches the
				// members its author owns, Ruling 3) is the same one, and
				// it reads off the told index rather than a scan of the
				// whole table per leaf
				let told: Vec<Value> = self.told_owned(f, b3).iter().map(|t| t.leaf()).collect();
				if !told.is_empty() {
					leaf["told"] = Value::Array(told);
				}
				// A near-dup cut's own name and size — how a client finds
				// the eleven a `date/…` row folded away (`dups/<cluster>/`,
				// or `/about` on any one of them): folding is a render, never
				// a hiding (seam 8's gate, the second half). The asker's own
				// cut, counted as they can see it, so the number here and
				// the listing it points at are the same answer.
				if let Some((cluster, mine)) = self.dup_cut(user, b3)
					&& mine > 1
				{
					leaf["dup_cluster"] = json!(cluster);
					leaf["dup_count"] = json!(mine);
				}
				out.push(leaf);
			}
		}
		out.sort_by(|a, b| a["name"].as_str().cmp(&b["name"].as_str()));
		out
	}
}

/// `photo.jpg` + `<hash>` → `photo_<quint>.jpg` — the u64 short-hash's one
/// honest job, again (`digest_to_quint`'s twin over the hex spelling).
pub fn quint_suffixed(name: &str, b3: &B3) -> String {
	let quint = quint_of(b3);
	match name.rsplit_once('.') {
		Some((stem, ext)) if !stem.is_empty() => format!("{stem}_{quint}.{ext}"),
		_ => format!("{name}_{quint}"),
	}
}

/// The first 8 bytes of a blake3, as one u64 quint — the same eight the
/// hex-keyed version read off characters 0–15, so every name already
/// spelled out of one is the name it keeps.
pub fn quint_of(b3: &B3) -> String { Proquint::from(b3.head_u64()).to_quint() }

/// A cluster's own quint, off its whole member set — what disambiguates
/// two owner-closed cuts of one component that share a hash-smallest
/// member ([`DB::set_clusters`]). Derived from content and nothing else:
/// the same corpus names the same clusters on any machine, and no
/// owner's name ever reaches a facet path.
fn members_mark(members: &BTreeSet<B3>) -> String {
	let mut h = blake3::Hasher::new();
	for b3 in members {
		// The **hex**, as it always was: a cut's name is derived, not
		// persisted, but it is a facet path a person has open — feeding the
		// raw bytes here would rename every contested cut on the box for
		// nothing.
		h.update(b3.hex().as_bytes()).update(b"\x00");
	}
	quint_of(&B3::from(h.finalize()))
}
