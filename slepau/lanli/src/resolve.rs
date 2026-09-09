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
//! denormalized route to the bytes, and kurji's own carve-out
//! (`CursorQuery::ids`, `slepau/kurji/src/socket.rs`) is keyed by media
//! id — the same shape `/search`'s existing precedent hands the web, so
//! the caller plugs the answer straight into the door it already has.

use std::collections::{BTreeSet, HashMap};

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
				meet(self.event_members(v));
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
		out.extend(self.told_members_named(|t| t.label.as_deref(), name));
		out
	}

	/// `event/<name>`'s rendered members (the judgment's own facet) plus
	/// every told that names the same event outright — a drop-in into an
	/// event view is a person's word, and it counts the instant it lands,
	/// on a box with no model to render an event facet at all.
	pub(crate) fn event_members(&self, name: &str) -> BTreeSet<B3> {
		let mut out = self.index_members(&format!("event/{name}"));
		out.extend(self.told_members_named(|t| t.event.as_deref(), name));
		out
	}

	/// A person's name, told (`docs/faces.md`'s naming, pull-only): no
	/// model ever guesses a face, so this answers exactly what has been
	/// said — a drop-in into a person view, the island's naming field —
	/// and is honestly empty until something has.
	pub(crate) fn person_members(&self, name: &str) -> BTreeSet<B3> {
		self.told_members_named(|t| t.person.as_deref(), name)
	}

	/// Every hash the told rows naming `name` under `field` cover —
	/// their own hashes, or their group's live members. The one walk
	/// behind label, person and event alike.
	fn told_members_named(
		&self,
		field: impl Fn(&crate::told::Told) -> Option<&str>,
		name: &str,
	) -> BTreeSet<B3> {
		let groups = self.groups();
		let mut out = BTreeSet::new();
		for t in self.told().values() {
			if field(t) != Some(name) {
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
	/// (`web/apps/kurji/views.js`'s `make_filter`/`filter_label` shape),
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
		// A name a person said counts as much as one the judge rendered —
		// on a box with no model configured a told is the *only* way a
		// label or an event exists at all, and the builder's inventory has
		// to hold what a drop-in just made (`docs/kurji.md`, "Where views
		// are born"). Person is told-only either way: no model ever
		// guesses a face (`docs/faces.md`).
		let mut names: BTreeSet<(&'static str, &str)> = BTreeSet::new();
		names.extend(self.labels().keys().map(|n| ("label", n.as_str())));
		names.extend(self.events().keys().map(|n| ("event", n.as_str())));
		for t in self.told().values() {
			for (kind, name) in [
				("label", t.label.as_deref()),
				("person", t.person.as_deref()),
				("event", t.event.as_deref()),
			] {
				if let Some(name) = name.filter(|n| !n.is_empty()) {
					names.insert((kind, name));
				}
			}
		}
		for (kind, name) in names {
			let members = match kind {
				"label" => self.label_members(name),
				"person" => self.person_members(name),
				_ => self.event_members(name),
			};
			push(kind, name, &members);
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
	use crate::{db::Facts, told::Said};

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
		let row = db
			.correct(
				"anna",
				&["bb".repeat(32)],
				None,
				"file it under home/taxes too",
				Default::default(),
				8,
			)
			.unwrap();
		db.read_into("anna", &row.id, crate::when::Reading {
			date: None,
			place: Some("home/taxes".into()),
			note: "file it under home/taxes too".into(),
		})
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
				Said {
					label: Some("wedding"),
					..Default::default()
				},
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
				Said {
					label: Some("wedding"),
					..Default::default()
				},
				8,
			)
			.unwrap();
		let row = db
			.read_into("anna", &row.id, crate::when::Reading {
				date: None,
				place: Some("finances".into()),
				note: "put it in finances".into(),
			})
			.unwrap();
		assert_eq!(row.label.as_deref(), Some("wedding"));
	}

	/// The other two rows of `docs/kurji.md`'s write-semantics table —
	/// person "invertible today by name", event "always invertible". A
	/// drop-in into a person or an event view sends the name **as a
	/// field**, so what lands is meaning the whole house agrees with:
	/// `POST /resolve` finds it by that name, and the builder's inventory
	/// counts it. Before, kurji composed a sentence ("Rosa is in this
	/// one.") and the structure fell on the floor — the drop joined that
	/// one view's fence and nothing else in the house ever knew.
	#[test]
	fn a_person_and_an_event_named_outright_are_meaning_every_room_agrees_with() {
		let mut db = seeded();
		let (a, b) = ("aa".repeat(32), "bb".repeat(32));
		// The judge rendered an event over anna's first photo…
		db.set_events([("Rosa's wedding".to_string(), [a.clone()].into())].into());

		let row = db
			.correct(
				"anna",
				&[b.clone()],
				None,
				"Rosa is in this one.",
				Said {
					person: Some("Rosa"),
					..Default::default()
				},
				8,
			)
			.unwrap();
		assert_eq!(row.person.as_deref(), Some("Rosa"));
		assert_eq!(
			db.resolve(
				"anna",
				&filter(Filter {
					person: Some("Rosa".into()),
					..Default::default()
				})
			),
			vec!["id_b".to_string()],
			"a name told is a name the house can look up"
		);

		// …and a drop-in puts the second one under the same event: the
		// facet's own members and the told word, together
		let row = db
			.correct(
				"anna",
				&[b.clone()],
				None,
				"This belongs to the Rosa's wedding event.",
				Said {
					event: Some("Rosa's wedding"),
					..Default::default()
				},
				9,
			)
			.unwrap();
		assert_eq!(row.event.as_deref(), Some("Rosa's wedding"));
		assert_eq!(
			db.resolve(
				"anna",
				&filter(Filter {
					event: Some("Rosa's wedding".into()),
					..Default::default()
				})
			),
			vec!["id_a".to_string(), "id_b".to_string()],
			"the rendered facet and the told word, one answer"
		);

		// The builder's inventory holds both, with real counts
		assert_eq!(
			json!(db.vocabulary("anna")),
			serde_json::json!([
				{ "filter": { "type": "event", "value": "Rosa's wedding" }, "count": 2 },
				{ "filter": { "type": "person", "value": "Rosa" }, "count": 1 },
			]),
		);

		// …and all of it rides the savefile, structure and all
		let json = serde_json::to_string(&db).unwrap();
		let loaded: DB = serde_json::from_str(&json).unwrap();
		assert_eq!(
			loaded.resolve(
				"anna",
				&filter(Filter {
					person: Some("Rosa".into()),
					..Default::default()
				})
			),
			vec!["id_b".to_string()]
		);
	}

	/// A label that exists **only** through `POST /correct {label}` — the
	/// no-model box, the exact case the field exists for — resolves, so it
	/// has to show up in the inventory the builder picks filters from
	/// (`docs/kurji.md`, "Where views are born"). Enumerating the
	/// judge-rendered labels alone made a drop-in's own label invisible to
	/// the room that creates views.
	#[test]
	fn the_inventory_holds_a_label_that_only_a_person_ever_named() {
		let mut db = seeded();
		db.correct(
			"anna",
			&["bb".repeat(32)],
			None,
			"This wears the wedding label.",
			Said {
				label: Some("wedding"),
				..Default::default()
			},
			8,
		)
		.unwrap();
		assert!(
			db.labels().is_empty(),
			"no model here rendered anything at all"
		);
		assert_eq!(
			json!(db.vocabulary("anna")),
			serde_json::json!([
				{ "filter": { "type": "label", "value": "wedding" }, "count": 1 },
			]),
		);
		assert_eq!(db.vocabulary("bob"), Vec::<Value>::new(), "scoped, as ever");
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
