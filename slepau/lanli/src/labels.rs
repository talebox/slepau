//! **The placards as facets** — the one rendering of judgments a reader
//! filters by (`docs/kurji.md`'s settlement). It moved out of the pass when
//! the loop left the crate (`docs/lanli_plan.md` §5.3): the read half still
//! renders it, and a crate cannot call back into the loop that drives it.
//! Pure over the store: no budget, no door, no clock.

use std::collections::{BTreeMap, BTreeSet};

use crate::{
	db::{B3, Card, DB},
	judge::{self, Placard, Shelf},
};

/// How much a label weakens per directory it falls down (`docs/kurji.md`,
/// item 8: a placard's guess is "weaker the further up the tree it was
/// inherited from"). One factor per hop, so two directories down is
/// `0.85²` of the ancestor's own confidence — and around the third hop it
/// slips under [`crate::judge::LABEL_FLOOR`] and stops answering the default
/// question, which is the honest end of a guess that was never about this
/// folder.
pub const UP_DECAY: f32 = 0.85;

/// A score into a scored facet map, best-wins: two sources may say the
/// same label about the same content, and what the box believes is the
/// stronger of them.
fn file(map: &mut BTreeMap<String, BTreeMap<B3, f32>>, key: &str, b3: &B3, score: f32) {
	let slot = map
		.entry(key.to_string())
		.or_default()
		.entry(*b3)
		.or_insert(score);
	*slot = slot.max(score);
}

/// The topic and event facets, from the description's own placard fields
/// (`docs/lanli.md` §4; `docs/kurji.md`'s settlement — the vocabulary
/// kurji's views filter by): the group's own `label`/`event` cover its
/// direct members (and a part's its members); `tuck` shelves members under
/// `tucked`. A child with no judgment of its own inherits its parent's
/// label (never its event — an occasion isn't a child directory's to
/// inherit).
///
/// **Everything renders, and everything carries a score** (`docs/kurji.md`,
/// item 8). The old confidence gate lived here, so a placard that was 0.55
/// sure was thrown away before any view could ask for it and the third
/// detent had nothing to find. Now the number rides the member instead:
/// a judgment's own word scores its confidence, an inherited one decays by
/// [`UP_DECAY`] per directory, and the *reader's* `min` decides what
/// answers (`crate::resolve`; absent, it is the very same 0.6 gate).
// The two tables are the vocabulary here: labels by place, events by name.
#[allow(
	clippy::type_complexity,
	reason = "the two returned tables are what the caller reads by name"
)]
pub fn render_labels(
	db: &DB,
) -> (
	BTreeMap<String, BTreeMap<B3, f32>>,
	BTreeMap<String, BTreeMap<B3, f32>>,
) {
	let left = db.left_places();
	let mut labels: BTreeMap<String, BTreeMap<B3, f32>> = BTreeMap::new();
	let mut events: BTreeMap<String, BTreeMap<B3, f32>> = BTreeMap::new();
	// group id → the label it stands under and how strongly, for its
	// children to inherit
	let mut inherited: BTreeMap<String, (String, f32)> = BTreeMap::new();
	// Parents before children: BTreeMap order puts `a` before `a/b`
	for (id, g) in db.groups() {
		if left.beneath(id) {
			continue;
		}
		let own = db.group_judgment(g);
		// How sure the model was about this pile — the one number every
		// facet it renders is worth. A judgment with no confidence field
		// said nothing about how sure it is, so it claims nothing.
		let sure = own
			.and_then(|j| j.confidence())
			.map(|c| (c as f32).clamp(0.0, 1.0))
			.unwrap_or(0.0);
		// Members a part names carry that part's own placard instead of
		// the group's; the group's own label/event never doubles up on
		// them. The parts run **first** for exactly that reason — the
		// group's event used to be filed on every member before `named`
		// was populated, so a part-named member ended up under both
		// occasions while the label loop, filtering the same set, gave it
		// only one (C7).
		let mut named: BTreeSet<B3> = BTreeSet::new();
		if let Some(j) = &own {
			if !j.parts().is_empty() {
				for part in j.parts() {
					let part_label = match part.shelf {
						Shelf::Tuck => Some("tucked".to_string()),
						_ if !part.label.is_empty() => Some(part.label.clone()),
						_ => None,
					};
					for b3 in judge::claimed(g, &part) {
						named.insert(b3);
						// A part carries no confidence of its own — it is one
						// clause of the judgment that named it, worth the same
						if let Some(part_label) = &part_label {
							file(&mut labels, part_label, &b3, sure);
						}
						if !part.event.is_empty() {
							file(&mut events, &part.event, &b3, sure);
						}
					}
				}
			}
			if let Some(event) = j.event() {
				for b3 in g.members.iter().filter(|b3| !named.contains(*b3)) {
					file(&mut events, event, b3, sure);
				}
			}
		}
		let label: Option<(String, f32)> = match &own {
			Some(j) => match j.shelf() {
				Some(Shelf::Tuck) => Some(("tucked".into(), sure)),
				_ => j.topic().map(|t| (t.to_string(), sure)),
			},
			None => g.parent.as_ref().and_then(|p| {
				inherited
					.get(p)
					.map(|(label, score)| (label.clone(), score * UP_DECAY))
			}),
		};
		if let Some((label, score)) = label {
			for b3 in g.members.iter().filter(|b3| !named.contains(*b3)) {
				file(&mut labels, &label, b3, score);
			}
			inherited.insert(id.clone(), (label, score));
		}
	}
	(labels, events)
}
