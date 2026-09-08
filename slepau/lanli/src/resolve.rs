//! `POST /resolve` — the door kurji's views ask meaning through
//! (`/home/rubend/.claude/jobs/70e72b81/tmp/CONTRACT-views.md`, the view
//! contract): kurji's `Filter` enum splits membership into what media
//! resolves over facts it owns (kind, date range, arrival, batch) and
//! what **lanli** resolves because it owns meaning — label, person,
//! event, free text. This door answers the second half, from the index
//! and `told` alone, scoped to the asker exactly like `/search` and
//! `/about`. **It never calls a model** — on the render path, asked on
//! every keystroke of a filter edit, that would be the one unforgivable
//! cost.
//!
//! Filters in one request combine by **AND** (every one must hold) — the
//! job a view's `all_of` group needs in one call. An `any_of` group has
//! no `mode` field to ask for here yet: the caller resolves each filter
//! on its own and unions the answers itself, the same way `all_of` and
//! `any_of` are two different loops over the same door in media.
//!
//! Answers **media ids**, not b3s: `Facts::media` is already the
//! denormalized route to the bytes, and media's own carve-out
//! (`CursorQuery::ids`, `slepau/media/src/socket.rs`) is keyed by media
//! id — the same shape `/search`'s existing precedent hands the web, so
//! the caller plugs the answer straight into the door it already has.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use serde::Deserialize;
use serde_json::{Value, json};

use crate::{
	db::{B3, DB},
	search,
};

/// One clause. The shape lets a caller pack more than one kind of hint
/// into a single object, though the contract's own examples send one
/// key each — whatever is `Some` is ANDed in.
#[derive(Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct Filter {
	pub label: Option<String>,
	pub person: Option<String>,
	pub event: Option<String>,
	pub text: Option<String>,
}

impl DB {
	/// Every media id the asker owns that matches every filter. An empty
	/// filter list answers empty — "nothing asked, nothing answered",
	/// `/search`'s own rule.
	pub fn resolve(&self, user: &str, filters: &[Filter]) -> Vec<String> {
		if filters.is_empty() {
			return Vec::new();
		}
		let mut acc: Option<BTreeSet<B3>> = None;
		let mut meet = |set: BTreeSet<B3>| {
			acc = Some(match acc.take() {
				Some(prev) => prev.intersection(&set).cloned().collect(),
				None => set,
			});
		};
		// Text is the one filter shaped like a whole query, so it is
		// tokenized and matched once, cheaply — see `text_members`
		for f in filters {
			if let Some(v) = &f.label {
				meet(self.label_members(v));
			}
			if let Some(v) = &f.event {
				meet(self.index_members(&format!("event/{v}")));
			}
			if let Some(v) = &f.person {
				meet(self.person_members(v));
			}
			if let Some(v) = &f.text {
				meet(self.text_members(v));
			}
		}
		acc
			.unwrap_or_default()
			.into_iter()
			.filter_map(|b3| self.get(&b3))
			.filter(|f| f.owners.contains(user))
			.map(|f| f.media.clone())
			.collect()
	}

	/// `label/<name>`'s rendered members (the judge's own placard) plus
	/// every told correction that names the same label directly — a
	/// person's word counts before the next pass ever re-renders the
	/// index (`docs/lanli.md`'s Corrections: "the next render agrees
	/// with it").
	pub(crate) fn label_members(&self, name: &str) -> BTreeSet<B3> {
		let mut out = self.index_members(&format!("label/{name}"));
		let groups = self.groups();
		for t in self.told().values() {
			if t.label.as_deref() != Some(name) {
				continue;
			}
			if !t.b3s.is_empty() {
				out.extend(t.b3s.iter().cloned());
			} else if let Some(g) = t.group.as_deref().and_then(|g| groups.get(g)) {
				out.extend(g.members.iter().cloned());
			}
		}
		out
	}

	/// A person's name, told (`docs/faces.md`'s naming, pull-only):
	/// nothing yet writes `Told::person` (the mount's rename verb and the
	/// island's naming field are their own seam), so this answers exactly
	/// what has been said so far — honestly empty until it has, never a
	/// guess standing in.
	fn person_members(&self, name: &str) -> BTreeSet<B3> {
		let groups = self.groups();
		let mut out = BTreeSet::new();
		for t in self.told().values() {
			if t.person.as_deref() != Some(name) {
				continue;
			}
			if !t.b3s.is_empty() {
				out.extend(t.b3s.iter().cloned());
			} else if let Some(g) = t.group.as_deref().and_then(|g| groups.get(g)) {
				out.extend(g.members.iter().cloned());
			}
		}
		out
	}

	/// Every content whose caption, seen text, heard words or told text
	/// (direct or through a group correction) carries every token of
	/// `q` — the write-semantics table's "caption / told words" half of
	/// search, without the name and label hits `/search` also ranks (the
	/// view contract's `Text` filter is meaning-only; `Label` is its own
	/// filter kind).
	fn text_members(&self, q: &str) -> BTreeSet<B3> {
		let tokens = search::tokens(q);
		if tokens.is_empty() {
			return BTreeSet::new();
		}
		let groups = self.groups();
		let mut told: HashMap<&B3, Vec<&str>> = HashMap::new();
		for t in self.told().values() {
			if !t.b3s.is_empty() {
				for b3 in &t.b3s {
					told.entry(b3).or_default().push(&t.text);
				}
			} else if let Some(g) = t.group.as_deref().and_then(|g| groups.get(g)) {
				for b3 in &g.members {
					told.entry(b3).or_default().push(&t.text);
				}
			}
		}
		self
			.facts_iter()
			.filter(|(b3, f)| {
				tokens.iter().all(|token| {
					search::hits(&f.caption, token)
						|| search::hits(&f.seen_text, token)
						|| search::hits(&f.heard, token)
						|| told
							.get(b3)
							.is_some_and(|texts| texts.iter().any(|t| search::hits(t, token)))
				})
			})
			.map(|(b3, _)| b3.clone())
			.collect()
	}

	/// `GET /vocabulary` — the corpus's own label/person/event vocabulary,
	/// scoped to the asker, each with a real count: the view builder's
	/// "3 people named, 14 events guessed, 61 things that look like
	/// invoices" (`docs/kurji.md`, "Where views are born"). Answered from
	/// the index and `told` alone, exactly like `/resolve` — never a model
	/// call, safe on every keystroke. One row per `{type, value}`
	/// (`web/apps/media/views.js`'s `make_filter`/`filter_label` shape),
	/// empty names and zero counts never surfacing.
	pub fn vocabulary(&self, user: &str) -> Vec<Value> {
		let mut out = Vec::new();
		let mut push = |kind: &'static str, name: &str, members: &BTreeSet<B3>| {
			let count = members
				.iter()
				.filter(|b3| self.get(b3).is_some_and(|f| f.owners.contains(user)))
				.count();
			if count > 0 {
				out.push(json!({
					"filter": { "type": kind, "value": name },
					"count": count,
				}));
			}
		};
		for name in self.labels().keys() {
			push("label", name, &self.label_members(name));
		}
		for (name, members) in self.events() {
			push("event", name, members);
		}
		// Person is told-only, same honesty `person_members` already keeps:
		// nothing else names a face yet (`docs/faces.md`).
		let mut people: BTreeMap<&str, BTreeSet<B3>> = BTreeMap::new();
		let groups = self.groups();
		for t in self.told().values() {
			let Some(person) = t.person.as_deref() else {
				continue;
			};
			let entry = people.entry(person).or_default();
			if !t.b3s.is_empty() {
				entry.extend(t.b3s.iter().cloned());
			} else if let Some(g) = t.group.as_deref().and_then(|g| groups.get(g)) {
				entry.extend(g.members.iter().cloned());
			}
		}
		for (name, members) in &people {
			push("person", name, members);
		}
		out.sort_by(|a, b| {
			(a["filter"]["type"].as_str(), a["filter"]["value"].as_str())
				.cmp(&(b["filter"]["type"].as_str(), b["filter"]["value"].as_str()))
		});
		out
	}
}

#[cfg(test)]
mod tests {
	use std::collections::BTreeMap;

	use super::*;
	use crate::db::Facts;

	fn filter(f: Filter) -> Vec<Filter> { vec![f] }

	fn seeded() -> DB {
		let mut db = DB::default();
		let mut new = BTreeMap::new();
		new.insert("aa".repeat(32), Facts {
			kind: "image".into(),
			name: "wedding1.jpg".into(),
			media: "id_a".into(),
			owners: ["anna".to_string()].into(),
			caption: "Rosa dances at the wedding.".into(),
			..Default::default()
		});
		new.insert("bb".repeat(32), Facts {
			kind: "image".into(),
			name: "wedding2.jpg".into(),
			media: "id_b".into(),
			owners: ["anna".to_string()].into(),
			caption: "A cake.".into(),
			..Default::default()
		});
		// bob's own wedding photo — never answers anna's asks
		new.insert("cc".repeat(32), Facts {
			kind: "image".into(),
			name: "wedding3.jpg".into(),
			media: "id_c".into(),
			owners: ["bob".to_string()].into(),
			caption: "A wedding.".into(),
			..Default::default()
		});
		db.replace_facts(new);
		db
	}

	#[test]
	fn nothing_asked_answers_nothing() {
		assert_eq!(seeded().resolve("anna", &[]), Vec::<String>::new());
	}

	#[test]
	fn text_matches_the_look_and_the_told_word_never_the_name_or_a_label() {
		let mut db = seeded();
		db.tell("anna", &["bb".repeat(32)], "our wedding cake", 7)
			.unwrap();
		let ids = db.resolve(
			"anna",
			&filter(Filter {
				text: Some("wedding".into()),
				..Default::default()
			}),
		);
		// "wedding" is in aa's caption and in bb's told text, not bb's
		// caption ("A cake.") and not via the shared "wedding_" filename
		assert_eq!(ids, vec!["id_a".to_string(), "id_b".to_string()]);
		assert!(!ids.contains(&"id_c".to_string()), "not anna's");
	}

	#[test]
	fn label_resolves_the_index_and_a_tolds_correction_together() {
		let mut db = seeded();
		db.set_labels([("home/taxes".to_string(), ["aa".repeat(32)].into())].into());
		db.correct(
			"anna",
			&["bb".repeat(32)],
			None,
			"file it under home/taxes too",
			None,
			Some(crate::when::Reading {
				date: None,
				place: Some("home/taxes".into()),
				note: "file it under home/taxes too".into(),
			}),
			8,
		)
		.unwrap();
		let ids = db.resolve(
			"anna",
			&filter(Filter {
				label: Some("home/taxes".into()),
				..Default::default()
			}),
		);
		assert_eq!(ids, vec!["id_a".to_string(), "id_b".to_string()]);
	}

	/// The other half of `docs/kurji.md`'s "a label is **always
	/// invertible**": a caller that already knows the label says so, and
	/// the word lands **with no reader at all** — a box with no model
	/// configured is exactly the box where a drop-in into a label view
	/// must still be findable by that label afterwards. The `label` field
	/// used to be accepted and silently dropped, so the drop-in wrote
	/// words nothing could ever look up again.
	#[test]
	fn a_label_named_outright_lands_and_resolves_with_no_reader() {
		let mut db = seeded();
		let row = db
			.correct(
				"anna",
				&["bb".repeat(32)],
				None,
				"This wears the wedding label.",
				Some("wedding"),
				None,
				8,
			)
			.unwrap();
		assert_eq!(row.label.as_deref(), Some("wedding"));
		assert_eq!(
			db.resolve(
				"anna",
				&filter(Filter {
					label: Some("wedding".into()),
					..Default::default()
				}),
			),
			vec!["id_b".to_string()]
		);
	}

	/// …and the caller's own word wins over the reader's guess: they know
	/// what they meant.
	#[test]
	fn a_named_label_wins_over_the_one_the_reader_found() {
		let mut db = seeded();
		let row = db
			.correct(
				"anna",
				&["bb".repeat(32)],
				None,
				"put it in finances",
				Some("wedding"),
				Some(crate::when::Reading {
					date: None,
					place: Some("finances".into()),
					note: "put it in finances".into(),
				}),
				8,
			)
			.unwrap();
		assert_eq!(row.label.as_deref(), Some("wedding"));
	}

	#[test]
	fn person_answers_only_what_has_been_told_so_far() {
		let db = seeded();
		assert_eq!(
			db.resolve(
				"anna",
				&filter(Filter {
					person: Some("rosa".into()),
					..Default::default()
				})
			),
			Vec::<String>::new(),
			"honestly empty — nothing names her yet"
		);
	}

	#[test]
	fn multiple_filters_intersect() {
		let mut db = seeded();
		db.set_labels(
			[(
				"wedding".to_string(),
				["aa".repeat(32), "bb".repeat(32)].into(),
			)]
			.into(),
		);
		db.tell("anna", &["aa".repeat(32)], "rosa's toast", 7)
			.unwrap();
		let ids = db.resolve("anna", &[
			Filter {
				label: Some("wedding".into()),
				..Default::default()
			},
			Filter {
				text: Some("rosa".into()),
				..Default::default()
			},
		]);
		assert_eq!(ids, vec!["id_a".to_string()], "only aa answers both");
	}

	// ── the vocabulary door ──────────────────────────────────────────────

	/// **The vocabulary door's gate** (`docs/kurji.md`, "Where views are
	/// born"): the corpus's own label/person/event vocabulary, each with a
	/// real count, scoped to the asker and answered with no model call.
	#[test]
	fn vocabulary_counts_labels_events_and_told_people_scoped_to_the_asker() {
		let mut db = seeded();
		db.set_labels(
			[(
				"wedding".to_string(),
				["aa".repeat(32), "bb".repeat(32)].into(),
			)]
			.into(),
		);
		db.set_events([("wedding day".to_string(), ["aa".repeat(32)].into())].into());
		db.told_mut().insert("t1".into(), crate::told::Told {
			id: "t1".into(),
			b3s: vec!["aa".repeat(32)],
			text: "that's rosa".into(),
			person: Some("rosa".into()),
			by: "anna".into(),
			when: 1,
			..Default::default()
		});

		let vocab = db.vocabulary("anna");
		assert_eq!(
			json!(vocab),
			serde_json::json!([
				{ "filter": { "type": "event", "value": "wedding day" }, "count": 1 },
				{ "filter": { "type": "label", "value": "wedding" }, "count": 2 },
				{ "filter": { "type": "person", "value": "rosa" }, "count": 1 },
			]),
			"{vocab:?}"
		);

		// Scoped: bob owns none of anna's wedding photos
		assert_eq!(db.vocabulary("bob"), Vec::<Value>::new());

		// A name nobody's said yet never surfaces a zero row
		assert!(
			db.vocabulary("anna")
				.iter()
				.all(|r| r["filter"]["value"] != "grandma"),
			"never a fabricated zero row"
		);
	}
}
