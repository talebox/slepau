//! **The membership parity corpus** (`config/view_membership_vectors.json`):
//! one file of cases where the server's resolve and the room's local sweep
//! must answer the same thing. The JS half is
//! `web/apps/kurji/parity.test.js`, reading the same file — the pattern
//! `config/note_vectors.json` set for the note format.
//!
//! What a case carries, what each field means, and what "answered" versus
//! "declined" asks of a runner is the corpus's own `doc` array, which is the
//! contract text; this module is only its Rust runner. It drives
//! [`DB::resolve_membership`] and [`DB::resolve_view`] over a DB built from
//! the case's records, with an [`answered`] closure built from its `answers`
//! — the stub librarian, cut at the corpus's own [`NearCuts`] exactly as
//! lanli cuts (`Near::cut`).
//!
//! A failure names its case, and the case's rule is in its `why`. The
//! case's membership is decoded with [`Membership`]'s own reader, never
//! around it: a shape it can't read (a non-string entry in `folders`) is
//! the box refusing the whole view, and the case must expect exactly that
//! refusal. The fixture's completeness is asserted too: every filter
//! variant the enum can carry has to appear somewhere in the corpus.
//!
//! **Two of the three constants that exist twice are pinned here by
//! behaviour**, not by a copied number — a case's expected set moves when its
//! side's constant moves (`Window::secs` against the room's `WINDOW_SECS`,
//! `Detent::floor` against `FLOORS`). The third is `Near::cut`, and it lives
//! in lanli, which this runner never calls (kurji deliberately applies no cut
//! to a `near` — `Filter::floor` is `0.0` there, lanli cut the set already);
//! its copy is asserted against the corpus's own `near_cuts` table by
//! `slepau/lanli/src/near.rs`'s own test, and the room's copy is pinned here
//! by the `near` cases. See the corpus's `doc` for the pairs.

use std::collections::{BTreeMap, BTreeSet};

use common::utils::{LockRecover, get_secs};
use serde::Deserialize;

use super::{
	Arrival, Arrived, DB, Media, MediaId,
	meta::FileMeta,
	oplog::Op,
	taken::{Confidence, Taken},
	tree::{EntryKind, Stat, Tree},
	view::KindFacet,
	views::{
		Clock, Fence, Filter, Layout, MeaningAnswers, Membership, NameScheme, Order,
		ScoredSet, Seed, Shape, UNREADABLE_LINE, View, ViewId, Window, answered,
	},
};

/// The one corpus, read in at compile time — a fixture that can't be found
/// at runtime is a fixture no one notices went missing.
const CORPUS: &str = include_str!("../../../../config/view_membership_vectors.json");

#[derive(Deserialize)]
struct Corpus {
	format: String,
	owner: String,
	near_cuts: NearCuts,
	doc: Vec<String>,
	cases: Vec<Case>,
}

/// lanli's own cut table (`Near::cut`): the cosine a seed's question clears
/// when the clause names no `threshold`.
#[derive(Deserialize)]
struct NearCuts {
	word: f32,
	item: f32,
	place: f32,
}

#[derive(Deserialize)]
struct Case {
	name: String,
	why: String,
	records: Vec<Record>,
	/// The membership **verbatim** — [`Membership`]'s own decode is part of
	/// the reading under test, so a shape it can't read (a non-string entry
	/// in `folders`, say) arrives whole here and [`membership_of`] refuses
	/// it.
	membership: serde_json::Value,
	#[serde(default)]
	fence_out: Vec<String>,
	#[serde(default)]
	answers: Vec<AnswerRow>,
	#[serde(default)]
	clock: Option<Clock>,
	#[serde(default)]
	order: Option<Order>,
	now: u64,
	expect: Expect,
}

#[derive(Deserialize)]
struct Record {
	id: String,
	name: String,
	kind: String,
	created: u64,
	#[serde(default)]
	taken: Option<i64>,
	counted: bool,
	#[serde(default)]
	arrival: Option<ArrivalWire>,
	#[serde(default)]
	paths: Vec<String>,
	#[serde(default)]
	mtime: Option<u64>,
}

#[derive(Deserialize)]
struct ArrivalWire {
	how: String,
	#[serde(default)]
	batch: Option<String>,
}

#[derive(Deserialize)]
struct AnswerRow {
	filter: serde_json::Value,
	scores: BTreeMap<String, f32>,
}

#[derive(Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
enum Expect {
	Answered {
		ids: Vec<String>,
		count: usize,
		#[serde(default)]
		excluded: Option<usize>,
	},
	Declined {
		why: String,
		#[serde(default)]
		line: Option<String>,
	},
}

fn parse_id(case: &str, what: &str, id: &str) -> MediaId {
	id.parse()
		.unwrap_or_else(|e| panic!("case {case}: {what} id {id:?} is not a proquint: {e}"))
}

/// The case's membership as the box reads it: [`Membership`]'s own wire,
/// with no coercion anywhere. A shape it can't decode — a non-string inside
/// `folders`/`folders_out` is the one in the corpus — is the box refusing
/// the whole view (its loader salvages it verbatim rather than guess), and
/// the sentence it refuses a blob it can't read with is
/// [`UNREADABLE_LINE`]. A case expecting an answer from such a membership
/// fails in [`check`], loudly.
fn membership_of(case: &Case) -> Result<Membership, String> {
	serde_json::from_value(case.membership.clone()).map_err(|_| UNREADABLE_LINE.to_string())
}

/// Whether this case rolls a window — the one reading that depends on the
/// wall clock, and so the one whose exact edge a fixture stamp can land on.
fn rolls(membership: &Membership) -> bool {
	super::views::filters_of(membership).any(|f| {
		matches!(
			f,
			Filter::DateRange {
				within: Some(w),
				..
			} if !matches!(w, Window::Unknown(_))
		)
	})
}

/// The corpus's records in a fresh box, owned by `owner` — built with
/// [`DB::apply`], not [`DB::add`], because `add` mints `created` and the
/// corpus's `created` clock has to be the value the fixture wrote.
///
/// The server's clock is the wall clock and cannot be pinned (`Local::now`
/// is `get_secs`), so a rolling case's stamps — written against the fixture's
/// own pinned `now` — are shifted by the difference, each keeping exactly the
/// distance from `now` the corpus gave it. The wall clock the shift was read
/// against comes back too: [`DB::resolve_membership`] reads it again a moment
/// later (`Local::now`), and while the second turns under an exact window edge
/// the read is not the one the fixture describes.
fn build(case: &Case, owner: &str, roll: bool) -> (DB, u64) {
	let mut db = DB::default();
	let now = get_secs();
	let shift = if roll {
		now as i64 - case.now as i64
	} else {
		0
	};
	for (i, r) in case.records.iter().enumerate() {
		let id = parse_id(&case.name, "record", &r.id);
		let media = Media {
			id,
			name: r.name.clone(),
			counted: r.counted,
			meta: FileMeta::from(&vec![(i + 1) as u8]),
			created: (r.created as i64 + shift).max(0) as u64,
			taken: r.taken.map(|ts| Taken {
				ts: ts + shift,
				confidence: Confidence::Told,
			}),
			arrival: r.arrival.as_ref().map(|a| {
				Box::new(Arrival {
					how: match a.how.as_str() {
						"drop" => Arrived::Drop,
						"ingest" => Arrived::Ingest,
						other => panic!("case {}: unknown arrival {other:?}", case.name),
					},
					batch: a.batch.clone().unwrap_or_default(),
					path: String::new(),
				})
			}),
			..Default::default()
		};
		// The corpus states a record's kind; the box derives it from the
		// name. A case where the two disagree would answer a question
		// neither runner meant to ask, so it is refused here.
		let derived = KindFacet::word_of(&media);
		assert_eq!(
			derived, r.kind,
			"case {}: record {} says kind {:?} but its name {:?} derives {derived:?}",
			case.name, r.id, r.kind, r.name
		);
		db.apply(&Op::MediaAdd {
			media: Box::new(media),
			owner: owner.into(),
		});
		for path in &r.paths {
			let (dirs, name) = path
				.rsplit_once('/')
				.unwrap_or_else(|| panic!("case {}: path {path:?} has no leaf", case.name));
			let b3 = db
				.get(id)
				.expect("apply just put it there")
				.rlock()
				.meta
				.b3()
				.expect("the fixture's records all carry a blob hash");
			let dir = db
				.tree_mut()
				.ensure_path(
					Tree::root(),
					dirs.split('/').filter(|s| !s.is_empty()),
					owner,
				)
				.unwrap_or_else(|e| panic!("case {}: {e}", case.name));
			db.tree_mut()
				.upsert(
					dir,
					name,
					Stat {
						kind: EntryKind::File,
						blob: Some(b3),
						size: 1,
						// Seconds on the wire; nanoseconds on the entry, and
						// `0` is the hand drop this clock sits out.
						mtime: r.mtime.map_or(0, |m| (m as i64 + shift).max(0) as u64)
							* 1_000_000_000,
						pool: None,
					},
					owner,
				)
				.unwrap_or_else(|e| panic!("case {}: {e}", case.name));
		}
	}
	(db, now)
}

/// The stub librarian: the case's `answers`, cut the way lanli cuts before
/// it answers. `answered` turns this back into the [`AskLanli`] the
/// resolvers ask through, so the floors are applied by the real code and
/// only the near cut is the corpus's.
fn stub(case: &Case, cuts: &NearCuts, membership: Option<&Membership>) -> MeaningAnswers {
	let mut out = MeaningAnswers::new();
	for row in &case.answers {
		let membership = membership.unwrap_or_else(|| {
			panic!(
				"case {}: an answer row under a membership this build can't read",
				case.name
			)
		});
		let filter: Filter = serde_json::from_value(row.filter.clone())
			.unwrap_or_else(|e| panic!("case {}: answer filter: {e}", case.name));
		assert!(
			super::views::filters_of(membership).any(|f| *f == filter),
			"case {}: an answer row names a filter the membership doesn't carry: {}",
			case.name,
			serde_json::to_string(&filter).unwrap_or_default()
		);
		let mut scores: ScoredSet = row
			.scores
			.iter()
			.map(|(id, s)| (parse_id(&case.name, "score", id), *s))
			.collect();
		// A `near` clause's cut is lanli's, applied before the answer comes
		// back (`Near::cut`); every other filter's floor is the filter's own
		// and `answered` applies it.
		if let Filter::Near { seed, threshold } = &filter {
			let cut = threshold.unwrap_or(match seed {
				Seed::Word(_) => cuts.word,
				Seed::Item(_) => cuts.item,
				Seed::Place(_) => cuts.place,
				// An unknown seed is unreadable and never reaches an ask.
				Seed::Unknown(_) => 0.0,
			});
			scores.retain(|_, s| *s >= cut);
		}
		out.push((filter, scores));
	}
	out
}

fn view_of(case: &Case, membership: &Membership, owner: &str) -> View {
	View {
		id: ViewId::from(0u64),
		name: case.name.clone(),
		owner: owner.into(),
		membership: membership.clone(),
		layout: Layout {
			shape: Shape::Flat,
			name: NameScheme::Given,
		},
		order: case.order.clone().unwrap_or_default(),
		clock: case.clock.clone().unwrap_or_default(),
		fence: Fence {
			in_: Vec::new(),
			out: case
				.fence_out
				.iter()
				.map(|id| parse_id(&case.name, "fence", id))
				.collect(),
		},
		edits: 0,
		created: 0,
		starter: false,
		root: false,
	}
}

/// One case, both reads of it. A failure names the case and what moved.
///
/// A rolling case's window edge is exact to the second, and this runner
/// reads the wall clock twice — once in [`build`] to place the stamps, once
/// inside the resolve ([`Local::now`] is `get_secs`). While the second turns
/// between the two, the read is not the one the corpus describes, and it is
/// read again rather than asserted: a slow machine may take a few tries,
/// and a wrong answer is never accepted.
fn run(case: &Case, corpus: &Corpus) {
	let owner = corpus.owner.as_str();
	// The membership's own decode first: a shape `Membership` can't read is
	// the box refusing the blob itself, and both reads answer that sentence
	// (`check` holds a case expecting an answer to account for this).
	let read = membership_of(case);
	let roll = read.as_ref().map(rolls).unwrap_or(false);
	for _ in 0..8 {
		let (db, built_at) = build(case, owner, roll);
		let answers = stub(case, &corpus.near_cuts, read.as_ref().ok());
		let ask = answered(&answers);
		let (membership, held) = match &read {
			Ok(membership) => {
				let view = view_of(case, membership, owner);
				(
					db.resolve_membership(owner, membership, &ask),
					db.resolve_view(owner, &view, &ask),
				)
			},
			Err(why) => (Err(why.clone()), Err(why.clone())),
		};
		if roll && get_secs() != built_at {
			continue;
		}
		check(case, membership, held);
		return;
	}
	panic!(
		"case {}: the wall clock turned under every read of a rolling window",
		case.name
	);
}

/// The assertions themselves, over answers already read in one second.
fn check(
	case: &Case,
	membership: Result<BTreeSet<MediaId>, String>,
	held: Result<BTreeSet<MediaId>, String>,
) {
	match &case.expect {
		Expect::Answered {
			ids,
			count,
			excluded,
		} => {
			let want: BTreeSet<MediaId> = ids
				.iter()
				.map(|id| parse_id(&case.name, "expected", id))
				.collect();
			assert_eq!(want.len(), *count, "case {}: count vs ids", case.name);
			let held =
				held.unwrap_or_else(|e| panic!("case {}: resolve_view declined: {e}", case.name));
			assert_eq!(
				held, want,
				"case {}: the held set (why: {})",
				case.name, case.why
			);
			if let Some(n) = excluded {
				let members = membership
					.unwrap_or_else(|e| panic!("case {}: resolve_membership: {e}", case.name));
				assert!(
					held.is_subset(&members),
					"case {}: the fence may only subtract",
					case.name
				);
				assert_eq!(
					members.len() - held.len(),
					*n,
					"case {}: fence.out removed the wrong number",
					case.name
				);
			}
		},
		Expect::Declined { why, line } => {
			let err = membership.expect_err(&format!(
				"case {}: resolve_membership must decline",
				case.name
			));
			let err_view =
				held.expect_err(&format!("case {}: resolve_view must decline", case.name));
			match why.as_str() {
				"lanli" => {
					// The honest-absent line: the stub couldn't answer a
					// meaning filter, and no plausible subset is produced.
					assert!(
						err.contains("lanli"),
						"case {}: resolve_membership says {err:?}, not the down-lanli line",
						case.name
					);
					assert!(
						err_view.contains("lanli"),
						"case {}: {err_view:?}",
						case.name
					);
				},
				"unreadable" | "near_unaskable" => {
					let want = line.as_deref().unwrap_or_else(|| {
						panic!("case {}: a declined case needs the box's line", case.name)
					});
					assert_eq!(err, want, "case {}: the box's own sentence", case.name);
					assert_eq!(
						err_view, want,
						"case {}: resolve_view's sentence",
						case.name
					);
				},
				other => panic!("case {}: unknown decline reason {other:?}", case.name),
			}
		},
	}
}

/// Every filter variant the wire can carry, by name — the fixture must hold
/// at least one of each, so adding a kind to the grammar forces a case for
/// it the same day (`Filter`'s own list, and `FILTER_KINDS` on the JS side).
fn variant_name(f: &Filter) -> &'static str {
	match f {
		Filter::Kind(_) => "kind",
		Filter::DateRange { .. } => "date_range",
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

fn corpus() -> Corpus {
	let corpus: Corpus =
		serde_json::from_str(CORPUS).expect("config/view_membership_vectors.json parses");
	assert_eq!(corpus.format, "view_membership/v1", "the corpus's format");
	assert!(
		!corpus.doc.is_empty(),
		"the corpus carries its contract text"
	);
	corpus
}

/// The corpus, every case of it, answered by the server's own resolve.
#[test]
fn the_membership_parity_corpus_is_answered_by_the_resolve() {
	let corpus = corpus();
	assert!(
		corpus.cases.len() >= 40,
		"the corpus is the matrix — {} cases is not one",
		corpus.cases.len()
	);
	for case in &corpus.cases {
		run(case, &corpus);
	}
}

/// **The fixture is the matrix.** Every filter variant the wire carries has
/// to appear in at least one case, and every case has to be reachable by
/// both runners — a kind that lands in the enum without a case is a kind
/// nobody pinned.
#[test]
fn the_corpus_covers_every_filter_variant() {
	let corpus = corpus();
	let mut seen: BTreeSet<&'static str> = BTreeSet::new();
	for case in &corpus.cases {
		// A membership this build can't decode carries no filter to cover.
		let Ok(membership) = membership_of(case) else {
			continue;
		};
		for f in super::views::filters_of(&membership) {
			seen.insert(variant_name(f));
		}
	}
	for wanted in [
		"kind",
		"date_range",
		"arrival",
		"batch",
		"label",
		"person",
		"event",
		"text",
		"shelf",
		"machine",
		"counted",
		"near",
		"unknown",
	] {
		assert!(
			seen.contains(wanted),
			"the corpus has no {wanted:?} case — the fixture is the matrix"
		);
	}
}
