//! Views (`docs/kurji.md`, "Views — membership, layout, fence"; the
//! ratified contract at the phase 7 brief's `CONTRACT-views.md`): the unit
//! of organization, and the only one. A view is membership + layout +
//! fence — kurji resolves the filters it owns (kind, date, arrival,
//! batch, folder) over its own facts; meaning filters (label, person,
//! event, text) are lanli's, resolved through `POST /lanli/resolve` and
//! folded in by set arithmetic. **Seam 2** built membership + layout +
//! the starter set, read-only. **Seam 3** gives the fence its two verbs
//! (`DB::fence_view`) and the honesty line (`DB::view_edge`) — both live
//! on `DB::resolve_view`, which folds the fence on top of
//! `DB::resolve_membership` so a mount and a web listing can never
//! disagree.

use std::collections::BTreeSet;

use common::{proquint::Proquint, utils::get_secs};
use lazy_static::lazy_static;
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
	/// A worked example, minted the first time a person touches their
	/// views at all ([`DB::ensure_starters`]) — deletable, and nothing
	/// breaks when it goes: no code may assume a starter exists.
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

	/// The one word a tellable filter would put on a record — the word an
	/// `any_of` refusal names back when there is more than one to choose
	/// between ([`drop_plan`]). `None` for everything a told can't say.
	fn told_word(&self) -> Option<&str> {
		match self {
			Filter::Label(v) | Filter::Person(v) | Filter::Event(v) => Some(v),
			_ => None,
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

/// The view's accumulated human words (`docs/kurji.md`, "The fence"),
/// written by [`DB::fence_view`]'s two verbs and folded on top of
/// [`DB::resolve_membership`] by [`DB::resolve_view`].
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
#[serde(default)]
pub struct Fence {
	/// Hand-added — a drop-in's told, and the id that made it true.
	#[serde(rename = "in")]
	pub in_: Vec<MediaId>,
	/// Hand-removed — the built-in `none of`.
	pub out: Vec<MediaId>,
}

/// What lanli answers a meaning ask with, or why it can't — a closure so
/// the crate's own tests can fake the door, and so the real one can be
/// asked *before* any lock is taken: see [`DB::resolve_membership`]'s doc
/// for the contract an implementation must uphold, [`lanli_resolve`] for
/// the real ask, and [`answered`] for the closure that reads it back.
pub type AskLanli<'a> = dyn Fn(&[Filter]) -> Result<BTreeSet<MediaId>, String> + 'a;

/// What lanli said about each meaning filter, asked once, off any lock.
/// [`answered`] turns it into the [`AskLanli`] the resolvers want.
pub type MeaningAnswers = Vec<(Filter, BTreeSet<MediaId>)>;

/// Every meaning filter a membership carries, once each — what a door has
/// to have lanli answer before it may resolve the view.
pub fn meaning_of(membership: &Membership) -> Vec<Filter> {
	let mut out: Vec<Filter> = Vec::new();
	for f in membership
		.all_of
		.iter()
		.chain(&membership.any_of)
		.chain(&membership.none_of)
	{
		if !f.is_local() && !out.contains(f) {
			out.push(f.clone());
		}
	}
	out
}

/// …plus the one extra ask the honesty line's near-miss band makes
/// ([`DB::view_edge`]): a label/event/person's band is the same word
/// through lanli's weaker `Text` filter.
pub fn meaning_of_edge(membership: &Membership) -> Vec<Filter> {
	let mut out = meaning_of(membership);
	for f in membership.all_of.iter().chain(&membership.any_of) {
		if let Filter::Label(name) | Filter::Event(name) | Filter::Person(name) = f {
			let text = Filter::Text(name.clone());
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
pub fn answered(
	answers: &MeaningAnswers,
) -> impl Fn(&[Filter]) -> Result<BTreeSet<MediaId>, String> + '_ {
	move |asked: &[Filter]| {
		let mut out: Option<BTreeSet<MediaId>> = None;
		for f in asked {
			// lanli ANDs a whole request's filters together, so a slice of
			// them intersects here — the resolvers only ever ask one at a
			// time, and this keeps the two shapes honest with each other.
			let ids = answers
				.iter()
				.find(|(seen, _)| seen == f)
				.map(|(_, ids)| ids.clone())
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

/// The real door: `POST {lanli}/resolve {filters: […]} → {ids: […]}`,
/// asked once per distinct meaning filter — lanli ANDs a whole request's
/// filters together, which is `all_of`'s job and not `any_of`'s, so a
/// per-filter answer is what both groups fall out of.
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
	let mut answers: MeaningAnswers = Vec::new();
	if filters.is_empty() {
		return Ok(answers);
	}
	let Some(base) = lanli_url() else {
		return Err(
			"Meaning filters (label, person, event, text) need lanli, and this box has none \
			 configured."
				.into(),
		);
	};
	for f in filters {
		if answers.iter().any(|(seen, _)| seen == f) {
			continue;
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
				.collect(),
		));
	}
	Ok(answers)
}

/// [`lanli_resolve`] for a caller that has no `.await` to spend: the
/// socket's dispatch is a plain `Fn` (`common::socket::handle_socket`'s
/// handler), so its one ask has to be waited for right here. On a
/// multi-thread runtime that's `block_in_place` — tokio hands this
/// worker's other tasks to a sibling for the duration; anywhere else,
/// a thread of its own with a runtime of its own. Either way the ask
/// happens *before* the DB lock is taken, never underneath it.
pub fn lanli_resolve_now(
	token: &str,
	filters: &[Filter],
) -> Result<MeaningAnswers, String> {
	use tokio::runtime::{Handle, RuntimeFlavor};
	if filters.is_empty() {
		return Ok(Vec::new());
	}
	match Handle::try_current() {
		Ok(h) if matches!(h.runtime_flavor(), RuntimeFlavor::MultiThread) => {
			tokio::task::block_in_place(|| h.block_on(lanli_resolve(token, filters)))
		},
		_ => std::thread::scope(|s| {
			s.spawn(|| {
				tokio::runtime::Builder::new_current_thread()
					.enable_all()
					.build()
					.map_err(|e| format!("lanli couldn't be asked: {e}"))?
					.block_on(lanli_resolve(token, filters))
			})
			.join()
			.map_err(|_| "lanli couldn't be asked.".to_string())?
		}),
	}
}

/// One sentence a drop-in has to say, and the structured hints lanli
/// files it under. The hints are what make `docs/kurji.md`'s "a label is
/// **always invertible**" true: `POST /lanli/correct` only ever pulls a
/// label out of a sentence when a model is configured, so a box with no
/// model would keep the words and silently lose the word that made the
/// drop true — the view would hold its member by fence alone and nothing
/// else in the house would ever agree.
///
/// The same rule holds for a person and an event, and for the same
/// reason: the words "Rosa is in this one." are not something
/// `POST /lanli/resolve {person: "Rosa"}` can ever find again.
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
}

/// A drop-in's told, written *as the person* — never media's own service
/// identity (`docs/kurji.md`'s write-semantics table). A closure, like
/// [`AskLanli`], so the crate's own tests can fake the door: `b3s` are
/// the hashes the told is about, and the [`Told`] is the sentence in the
/// house voice ([`invert_filter`] composes it).
pub type TellLanli<'a> = dyn Fn(&[String], &Told) -> Result<(), String> + 'a;

/// The real door: `POST {lanli}/correct {b3s, text, label?, person?,
/// event?} → the row` — this side only cares that it landed, not what
/// lanli read out of it (`docs/lanli.md`: lanli holds no pen; the
/// sentence itself is the whole ask). The three structured fields are
/// the part that survives a box with no model: a field is sent only when
/// the filter named it, never as `null`. Async, and called with no lock
/// held, for [`lanli_resolve`]'s reasons exactly.
pub async fn lanli_say(token: &str, b3s: &[String], told: &Told) -> Result<(), String> {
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
	Ok(())
}

/// [`lanli_say`]'s wire, alone, so it can be read without a lanli to
/// answer: `{b3s, text}` always, plus whichever of `label` / `person` /
/// `event` the filter named — a field absent means "not part of this
/// told", which is not the same thing as `null`.
fn correct_body(b3s: &[String], told: &Told) -> serde_json::Value {
	let mut body = serde_json::json!({ "b3s": b3s, "text": told.text });
	for (field, value) in [
		("label", &told.label),
		("person", &told.person),
		("event", &told.event),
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
/// table, verbatim: kind/arrival/batch are facts a told can't rewrite;
/// date range needs a real date; label/event/person are tellable; free
/// text never is (a search hit isn't a sentence anyone said).
fn invert_filter(filter: &Filter, media: &Media) -> Invert {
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
		Filter::DateRange { from, to } => {
			let in_range = media.taken.is_some_and(|t| {
				t.ts >= 0
					&& from.is_none_or(|f| t.ts as u64 >= f)
					&& to.is_none_or(|t2| (t.ts as u64) <= t2)
			});
			if in_range {
				Invert::True
			} else {
				Invert::Refuse(
					"I don't know when this is from. Give it a date and it lands.".into(),
				)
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
		Filter::Label(name) => Invert::Told(Told {
			text: format!("This wears the {name} label."),
			label: Some(name.clone()),
			..Default::default()
		}),
		Filter::Event(name) => Invert::Told(Told {
			text: format!("This belongs to the {name} event."),
			event: Some(name.clone()),
			..Default::default()
		}),
		Filter::Person(name) => Invert::Told(Told {
			text: format!("{name} is in this one."),
			person: Some(name.clone()),
			..Default::default()
		}),
		Filter::Text(q) => Invert::Refuse(format!(
			"I can't put words in it. Want to tag it {q} instead?"
		)),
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
/// hands back. A membership with nothing set at all (the timeline
/// starter's shape) or folders-only (`research/`'s shape, `docs/kurji.md`)
/// needs no told either way: the first matches everything already, and
/// the second can only be entered by a real `mv`, which this door isn't.
///
/// `any_of` is the one group with a choice in it, and this door never
/// makes that choice: a filter the record already satisfies wins
/// wherever it sits in the group, a lone tellable filter lands like it
/// would in `all of`, and two or more tellable ones refuse by name
/// ("Which is it — dog or cat?").
fn drop_plan(membership: &Membership, media: &Media) -> Result<Vec<Told>, String> {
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
		match invert_filter(f, media) {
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
			match invert_filter(f, media) {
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
		if f.is_local() && f.matches_local(media) {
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

/// One `POST .../fence`'s drop-in half: which ids landed, and why the
/// rest didn't — never a silent no-op, and one id's refusal never blocks
/// another's success.
#[derive(Default, Serialize, Debug, PartialEq)]
pub struct FenceInResult {
	pub added: Vec<MediaId>,
	pub refused: Vec<Refusal>,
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
	pub(super) fn persist_view(&mut self, view: &View) {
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
	/// examples, minted once per person the first time they touch their
	/// views at all — the listing *or* a create (`views_post` asks first),
	/// because a person whose first act was building their own view used
	/// to get none of the worked examples, ever. Nothing else checks for
	/// their presence — deleting one is exactly as safe as deleting any
	/// other.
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

	/// The door every renderer should call — [`DB::resolve_membership`]'s
	/// query, with the fence folded on top: hand-added ids join, hand-
	/// removed ids drop, so a mount listing and a web listing can never
	/// disagree (`docs/kurji.md`, "The fence"; the phase 7 view contract).
	/// `resolve_membership` alone is the query's own answer, unfenced —
	/// this is the fenced one, and the one every caller (the REST doors,
	/// the socket's `views/{id}/paged`, dacru's mount) should use from
	/// here on.
	pub fn resolve_view(
		&self,
		owner: &str,
		view: &View,
		ask_lanli: &AskLanli,
	) -> Result<BTreeSet<MediaId>, String> {
		let mut ids = self.resolve_membership(owner, &view.membership, ask_lanli)?;
		if !view.fence.in_.is_empty() {
			let owned: BTreeSet<MediaId> = self
				.owned(owner)
				.iter()
				.map(|m| m.read().unwrap().id)
				.collect();
			// Still owner-checked here, even though `fence_view` only ever
			// writes ids `owner` held at the time — a deleted record's
			// stale fence entry must never resurrect a phantom row.
			ids.extend(view.fence.in_.iter().filter(|id| owned.contains(id)));
		}
		for id in &view.fence.out {
			ids.remove(id);
		}
		Ok(ids)
	}

	/// `POST /media/views/{id}/fence` — the two verbs (`docs/kurji.md`'s
	/// write-semantics table, folded in dated 2026-09-08). A drag-out
	/// always works, for every filter kind, always: it appends to
	/// `fence.out`, view-owned, so it survives a re-sweep by construction
	/// — half the seam's gate. A drop-in tries to make the membership
	/// *true*: [`drop_plan`] decides what a told would have to say, `tell`
	/// says it (as the person — their own token, never media's service
	/// identity), and only then does the id join `fence.in_`. Each id gets
	/// its own outcome; one's refusal never blocks another's success.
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
	) -> Result<(View, FenceInResult), String> {
		let mut result = FenceInResult::default();
		for outcome in self.fence_plan(owner, id, in_ids)? {
			match outcome {
				Err(refusal) => result.refused.push(refusal),
				Ok(drop) => match drop.say(&|b3s, told| tell(b3s, told)) {
					Some(why) => result.refused.push(Refusal { id: drop.id, why }),
					None => result.added.push(drop.id),
				},
			}
		}
		let view = self.fence_commit(owner, id, &result.added, out_ids, &[], &[])?;
		Ok((view, result))
	}

	/// [`DB::fence_view`]'s read half: what each dropped id would need
	/// said, in the order it was asked for, decided under a read lock the
	/// caller can then **drop** — the tolds are said over the network, as
	/// the person, and nothing may hold a lock across that (the blind
	/// hunt's first red). An `Err` is still the view itself being
	/// unreachable; a per-id refusal is an `Err` inside the list.
	pub fn fence_plan(
		&self,
		owner: &str,
		id: ViewId,
		in_ids: &[MediaId],
	) -> Result<Vec<Result<DropIn, Refusal>>, String> {
		let view = self
			.get_view(id, owner)
			.ok_or_else(|| "No view like that — it may have been deleted.".to_string())?;
		let owned: BTreeSet<MediaId> = self
			.owned(owner)
			.iter()
			.map(|m| m.read().unwrap().id)
			.collect();
		let refuse = |id: MediaId, why: &str| {
			Err(Refusal {
				id,
				why: why.into(),
			})
		};
		Ok(
			in_ids
				.iter()
				.map(|&mid| {
					if !owned.contains(&mid) {
						return refuse(mid, "That's not yours to add.");
					}
					let Some(media) = self.get(mid) else {
						return refuse(mid, "That one's gone.");
					};
					let media = media.read().unwrap().clone();
					let tolds = match drop_plan(&view.membership, &media) {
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
				.collect(),
		)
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
	pub fn fence_commit(
		&mut self,
		owner: &str,
		id: ViewId,
		added: &[MediaId],
		out_ids: &[MediaId],
		unin: &[MediaId],
		unout: &[MediaId],
	) -> Result<View, String> {
		let mut view = self
			.get_view(id, owner)
			.ok_or_else(|| "No view like that — it may have been deleted.".to_string())?;
		for &mid in added {
			if !view.fence.in_.contains(&mid) {
				view.fence.in_.push(mid);
			}
			view.fence.out.retain(|x| *x != mid);
		}
		for &mid in out_ids {
			if !view.fence.out.contains(&mid) {
				view.fence.out.push(mid);
			}
			view.fence.in_.retain(|x| *x != mid);
		}
		// The erasing half — last, so it wins over an adding verb in the
		// same call, and touching only its own list: an undo takes a word
		// back, it never puts a different one in its place.
		view.fence.in_.retain(|x| !unin.contains(x));
		view.fence.out.retain(|x| !unout.contains(x));
		self.persist_view(&view);
		Ok(view)
	}

	/// `GET /media/views/{id}/edge` — the honesty line (`docs/kurji.md`,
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
			Filter::DateRange { from, to } => {
				for id in &candidates {
					let Some(media) = self.get(*id) else { continue };
					let m = media.read().unwrap();
					let Some(t) = m.taken else { continue };
					if t.ts < 0 {
						continue;
					}
					let ts = t.ts as u64;
					let near_from = from.is_none_or(|bound| ts + NEAR_DATE_BAND_SECS >= bound);
					let near_to = to.is_none_or(|bound| ts <= bound + NEAR_DATE_BAND_SECS);
					if near_from && near_to {
						near.insert(*id);
					}
				}
			},
			Filter::Label(name) | Filter::Event(name) | Filter::Person(name) => {
				let text_ids = ask_lanli(std::slice::from_ref(&Filter::Text(name.clone())))?;
				near.extend(text_ids.intersection(&candidates));
			},
			// Crisp facts (kind, arrival, batch) have no "almost"; free
			// text is already the loosest match lanli offers.
			Filter::Kind(_) | Filter::Arrival(_) | Filter::Batch(_) | Filter::Text(_) => {},
		}
		Ok(())
	}

	/// The counted bridge's migration (`docs/kurji.md`'s write-semantics
	/// table, seam 3): every owner with a hand-promoted record from before
	/// the fence existed — `counted: true` that isn't itself an
	/// `Arrival::Drop` match, the exact case `DB::on_the_counter`'s old
	/// `||` covered — gets it folded into their "added by hand" starter's
	/// `fence.in_`, so a view-based renderer (a mount, a view's `/edge`)
	/// agrees with the legacy gallery from day one. Additive (an id
	/// already fenced in is skipped) and safe to call every boot: once
	/// folded, a record's next pass finds nothing left to add. Mints the
	/// starter set for an owner who has never asked for their views yet —
	/// the one deviation from "starters mint lazily, on first ask" this
	/// migration needs, so a box that predates the arrival stamp doesn't
	/// wait for a UI visit to keep its old promotions visible to a view.
	pub fn migrate_hand_promotions(&mut self) {
		let owners: Vec<String> = self.by_owner.keys().cloned().collect();
		for owner in owners {
			let hand_ids: Vec<MediaId> = self
				.owned(&owner)
				.iter()
				.filter_map(|m| {
					let m = m.read().unwrap();
					(m.counted && !Filter::Arrival(Arrived::Drop).matches_local(&m)).then_some(m.id)
				})
				.collect();
			if hand_ids.is_empty() {
				continue;
			}
			self.ensure_starters(&owner);
			let Some(mut view) = self
				.views
				.values()
				.find(|v| v.owner == owner && v.starter && v.name == "added by hand")
				.cloned()
			else {
				continue;
			};
			let existing: BTreeSet<MediaId> = view.fence.in_.iter().cloned().collect();
			let new: Vec<MediaId> = hand_ids
				.into_iter()
				.filter(|id| !existing.contains(id))
				.collect();
			if new.is_empty() {
				continue;
			}
			view.fence.in_.extend(new);
			self.persist_view(&view);
		}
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

	// ── the fence (seam 3) ──────────────────────────────────────────────

	fn flat(membership: Membership) -> View {
		View {
			id: Default::default(),
			name: "test".into(),
			owner: "john".into(),
			membership,
			layout: Layout {
				shape: Shape::Flat,
				name: NameScheme::Given,
			},
			fence: Fence::default(),
			created: 0,
			starter: false,
		}
	}

	fn no_ask() -> impl Fn(&[Filter]) -> Result<BTreeSet<MediaId>, String> {
		|_: &[Filter]| Ok(BTreeSet::new())
	}
	fn no_tell() -> impl Fn(&[String], &Told) -> Result<(), String> {
		|_: &[String], _: &Told| Ok(())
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
			.read()
			.unwrap()
			.id;
		let view = db.create_view(
			"john".into(),
			"hand".into(),
			Membership {
				all_of: vec![Filter::Arrival(Arrived::Drop)],
				..Default::default()
			},
			flat(Membership::default()).layout,
		);
		let ask = no_ask();
		assert!(
			db.resolve_view("john", &view, &ask).unwrap().contains(&id),
			"in before the drag-out"
		);
		let (view, result) = db
			.fence_view("john", view.id, &[], &[id], &no_tell())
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
			.read()
			.unwrap()
			.id;
		let view = db.create_view(
			"john".into(),
			"hand".into(),
			Membership {
				all_of: vec![Filter::Arrival(Arrived::Drop)],
				..Default::default()
			},
			flat(Membership::default()).layout,
		);
		let ask = no_ask();

		let view = db
			.fence_commit("john", view.id, &[], &[id], &[], &[])
			.unwrap();
		assert_eq!(view.fence.out, vec![id]);
		assert!(!db.resolve_view("john", &view, &ask).unwrap().contains(&id));

		// Never mind.
		let view = db
			.fence_commit("john", view.id, &[], &[], &[], &[id])
			.unwrap();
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
		let view = db
			.fence_commit("john", view.id, &[id], &[], &[], &[])
			.unwrap();
		assert_eq!(view.fence.in_, vec![id]);
		let view = db
			.fence_commit("john", view.id, &[], &[], &[id], &[])
			.unwrap();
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
		let id = db
			.add(media(1, None, None), "john".into())
			.read()
			.unwrap()
			.id;
		let view = db.create_view(
			"john".into(),
			"recent".into(),
			Membership {
				all_of: vec![Filter::DateRange {
					from: Some(1_000),
					to: None,
				}],
				..Default::default()
			},
			flat(Membership::default()).layout,
		);
		let (view, result) = db
			.fence_view("john", view.id, &[id], &[], &no_tell())
			.unwrap();
		assert!(result.added.is_empty());
		assert_eq!(result.refused.len(), 1);
		assert_eq!(
			result.refused[0].why,
			"I don't know when this is from. Give it a date and it lands."
		);
		assert!(view.fence.in_.is_empty(), "never a silent no-op write");
	}

	/// A `kind` filter is provenance-adjacent: a told can't change what a
	/// file *is*, so a drop refuses, naming both sides.
	#[test]
	fn a_kind_mismatch_refuses_naming_what_it_is_and_what_the_view_wants() {
		let mut db = test_db();
		let mut doc = media(1, Some(Arrival::dropped("b1")), None);
		doc.meta._type = "application/pdf".into();
		let id = db.add(doc, "john".into()).read().unwrap().id;
		let view = db.create_view(
			"john".into(),
			"photos".into(),
			Membership {
				all_of: vec![Filter::Kind(KindFacet::Image)],
				..Default::default()
			},
			flat(Membership::default()).layout,
		);
		let (_, result) = db
			.fence_view("john", view.id, &[id], &[], &no_tell())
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
			.read()
			.unwrap()
			.id;
		let view = db.create_view(
			"john".into(),
			"hand".into(),
			Membership {
				all_of: vec![Filter::Arrival(Arrived::Drop)],
				..Default::default()
			},
			flat(Membership::default()).layout,
		);
		let (_, result) = db
			.fence_view("john", view.id, &[id], &[], &no_tell())
			.unwrap();
		assert_eq!(
			result.refused[0].why,
			"That's how it arrived; I can't rewrite that."
		);
	}

	/// Label/event/person are tellable: a drop-in writes the told, as the
	/// person, and the id joins `fence.in_` — visible *now*, whatever
	/// lanli's own index (faked absent here) still thinks.
	#[test]
	fn label_person_event_drops_write_a_told_and_land_at_once() {
		let mut db = test_db();
		let id = db
			.add(media(1, None, None), "john".into())
			.read()
			.unwrap()
			.id;
		let view = db.create_view(
			"john".into(),
			"wedding".into(),
			Membership {
				all_of: vec![Filter::Label("wedding".into())],
				..Default::default()
			},
			flat(Membership::default()).layout,
		);
		let calls: std::cell::RefCell<Vec<(Vec<String>, Told)>> = Default::default();
		let tell = |b3s: &[String], told: &Told| -> Result<(), String> {
			calls.borrow_mut().push((b3s.to_vec(), told.clone()));
			Ok(())
		};
		let ask = no_ask(); // lanli's index knows nothing about it yet
		assert!(
			!db.resolve_view("john", &view, &ask).unwrap().contains(&id),
			"not a member before the drop"
		);
		let (view, result) = db.fence_view("john", view.id, &[id], &[], &tell).unwrap();
		assert_eq!(result.added, vec![id]);
		assert!(result.refused.is_empty());
		assert_eq!(view.fence.in_, vec![id]);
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
			"the fence makes it visible now, before lanli's next pass"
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
			let id = db
				.add(media(1, None, None), "john".into())
				.read()
				.unwrap()
				.id;
			let view = db.create_view(
				"john".into(),
				"meaning".into(),
				Membership {
					all_of: vec![filter],
					..Default::default()
				},
				flat(Membership::default()).layout,
			);
			let calls: std::cell::RefCell<Vec<Told>> = Default::default();
			let tell = |_: &[String], told: &Told| -> Result<(), String> {
				calls.borrow_mut().push(told.clone());
				Ok(())
			};
			let (_, result) = db.fence_view("john", view.id, &[id], &[], &tell).unwrap();
			assert_eq!(result.added, vec![id], "{:?}", result.refused);
			let told = calls.borrow().first().cloned().expect("one told said");
			told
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
			let id = db
				.add(media(1, arrival, None), "john".into())
				.read()
				.unwrap()
				.id;
			let view = db.create_view(
				"john".into(),
				"either".into(),
				Membership {
					any_of,
					..Default::default()
				},
				flat(Membership::default()).layout,
			);
			let calls: std::cell::RefCell<Vec<Told>> = Default::default();
			let (_, result) = {
				let tell = |_: &[String], told: &Told| -> Result<(), String> {
					calls.borrow_mut().push(told.clone());
					Ok(())
				};
				db.fence_view("john", view.id, &[id], &[], &tell).unwrap()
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
		let id = db
			.add(media(1, None, None), "john".into())
			.read()
			.unwrap()
			.id;
		let view = db.create_view(
			"john".into(),
			"cake".into(),
			Membership {
				all_of: vec![Filter::Text("cake".into())],
				..Default::default()
			},
			flat(Membership::default()).layout,
		);
		let (_, result) = db
			.fence_view("john", view.id, &[id], &[], &no_tell())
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
		let id = db
			.add(media(1, None, None), "john".into())
			.read()
			.unwrap()
			.id;
		let view = db.create_view(
			"john".into(),
			"research".into(),
			Membership {
				folders: vec!["hosts/laptop/research".into()],
				..Default::default()
			},
			flat(Membership::default()).layout,
		);
		let (_, result) = db
			.fence_view("john", view.id, &[id], &[], &no_tell())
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
		);
		assert!(
			db.fence_view("mallory", view.id, &[], &[], &no_tell())
				.is_err()
		);
	}

	/// An id you don't own can't be dropped into your own view either.
	#[test]
	fn an_id_you_dont_own_cannot_be_dropped_in() {
		let mut db = test_db();
		let theirs = db
			.add(media(1, None, None), "mallory".into())
			.read()
			.unwrap()
			.id;
		let view = db.create_view(
			"john".into(),
			"mine".into(),
			Membership::default(),
			flat(Membership::default()).layout,
		);
		let (_, result) = db
			.fence_view("john", view.id, &[theirs], &[], &no_tell())
			.unwrap();
		assert!(result.added.is_empty());
		assert_eq!(result.refused[0].id, theirs);
	}

	/// The counted bridge's migration: a legacy hand promotion —
	/// `counted: true` on an ingested record, from before the fence
	/// existed — folds into "added by hand"'s `fence.in_`, additively and
	/// idempotently, without needing the person to ever open their views.
	#[test]
	fn migrate_hand_promotions_folds_old_counted_records_in() {
		let mut db = test_db();
		let hand = db
			.add(
				Media {
					counted: true,
					..media(1, Some(Arrival::ingested("r1")), None)
				},
				"john".into(),
			)
			.read()
			.unwrap()
			.id;
		// Never touched by hand: stays out.
		let untouched = db
			.add(
				Media {
					counted: false,
					..media(2, Some(Arrival::ingested("r1")), None)
				},
				"john".into(),
			)
			.read()
			.unwrap()
			.id;
		db.migrate_hand_promotions();
		let view = db
			.views_of("john")
			.into_iter()
			.find(|v| v.name == "added by hand")
			.unwrap();
		assert_eq!(view.fence.in_, vec![hand]);
		assert!(!view.fence.in_.contains(&untouched));
		// Idempotent: running it again adds nothing new
		db.migrate_hand_promotions();
		let view = db
			.views_of("john")
			.into_iter()
			.find(|v| v.name == "added by hand")
			.unwrap();
		assert_eq!(view.fence.in_, vec![hand]);
	}

	/// `put_on_the_counter` mirrors its flip into the fence too, so a
	/// view-based renderer agrees with the legacy toggle at once.
	#[test]
	fn put_on_the_counter_mirrors_into_the_fence() {
		let mut db = test_db();
		let id = db
			.add(
				Media {
					counted: false,
					..media(1, Some(Arrival::ingested("r1")), None)
				},
				"john".into(),
			)
			.read()
			.unwrap()
			.id;
		db.put_on_the_counter(id, true).unwrap();
		let view = db
			.views_of("john")
			.into_iter()
			.find(|v| v.name == "added by hand")
			.unwrap();
		assert!(view.fence.in_.contains(&id));
		db.put_on_the_counter(id, false).unwrap();
		let view = db
			.views_of("john")
			.into_iter()
			.find(|v| v.name == "added by hand")
			.unwrap();
		assert!(!view.fence.in_.contains(&id));
	}

	// ── the honesty line ─────────────────────────────────────────────────

	/// A date just past the range's edge — within the band — counts as
	/// close; one thirty days out doesn't.
	#[test]
	fn view_edge_counts_a_date_just_past_the_bound_as_close() {
		let mut db = test_db();
		let in_range = db
			.add(media(1, None, Some(2_000)), "john".into())
			.read()
			.unwrap()
			.id;
		let near = db
			.add(media(2, None, Some(999)), "john".into())
			.read()
			.unwrap()
			.id;
		let far = db
			.add(
				media(3, None, Some(1_000 - 40 * 24 * 60 * 60)),
				"john".into(),
			)
			.read()
			.unwrap()
			.id;
		let view = db.create_view(
			"john".into(),
			"recent".into(),
			Membership {
				all_of: vec![Filter::DateRange {
					from: Some(1_000),
					to: None,
				}],
				..Default::default()
			},
			flat(Membership::default()).layout,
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
		let tagged = db
			.add(media(1, None, None), "john".into())
			.read()
			.unwrap()
			.id;
		let mentioned = db
			.add(media(2, None, None), "john".into())
			.read()
			.unwrap()
			.id;
		let unrelated = db
			.add(media(3, None, None), "john".into())
			.read()
			.unwrap()
			.id;
		let view = db.create_view(
			"john".into(),
			"wedding".into(),
			Membership {
				all_of: vec![Filter::Label("wedding".into())],
				..Default::default()
			},
			flat(Membership::default()).layout,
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
}
