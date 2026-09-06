//! lanli's HTTP endpoints — few, on purpose: the views live on the socket
//! (`crate::socket`), and lanli serves listings, never bytes.
//!
//! The proposal doors are HTTP because their callers are: the inbox (a
//! fetch from the chrome) and tavla's review tool. The contract they all
//! share (`docs/lanli.md`, "Proposals"): **lanli never executes** —
//! accept flips state and answers the op list, and the *caller* runs
//! those ops against media's `tree/` doors with the accepting user's own
//! token, then (if it undoes) tells the undone door. Every answer and
//! every flip is scoped to what the asker owns.
//!
//! The told doors (`crate::told`) and search (`crate::search`) are HTTP
//! for the same reason: a fetch from the browser, a tool call from tavla.
//! Same scoping, same voice.

use std::collections::BTreeSet;

use auth::UserClaims;
use axum::{
	Extension, Json,
	extract::{Path, Query},
	response::IntoResponse,
};
use common::{
	client_ip::ClientIp,
	socket::ResourceSender,
	utils::{LockedAtomic, get_secs},
	vreji::{log_actor, log_node},
};
use hyper::StatusCode;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::{
	db::{AnswerState, B3, DB, DBStats, GroupAnswer},
	proposals::{
		Answer, Proposal, State, date_secs, left_view, ops_for, place_of, retarget, taken_ops,
	},
	search, told, when,
};

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct WhenBody {
	text: String,
}

/// `POST /when` `{text}` — the librarian reads a when and a where out of
/// one sentence, for the page's Save when its own parser found neither.
/// Answers `{date: "YYYY[-MM[-DD]]" | null, place: "a/folder" | null,
/// note}`: suggestions for the person to confirm, never applied here. 503
/// when no model is configured, 502 when the model didn't answer the
/// shape.
pub async fn when(
	Extension(user_claims): Extension<UserClaims>,
	ip: ClientIp,
	Json(body): Json<WhenBody>,
) -> Result<Json<Value>, (StatusCode, String)> {
	let text: String = body.text.trim().chars().take(500).collect();
	if text.is_empty() {
		return Err((StatusCode::BAD_REQUEST, "Say something first.".into()));
	}
	// The big model reads this one — dates from words is where a small
	// model slips — and the small one stands in when there is no big one
	let env = crate::pass::PassEnv::from_env();
	let (chat, model) = match (env.upstream.as_deref(), env.chat.as_deref()) {
		(Some(big), _) => (big, env.big_model.as_str()),
		(None, Some(small)) => (small, env.small_model.as_str()),
		(None, None) => {
			return Err((
				StatusCode::SERVICE_UNAVAILABLE,
				"No model here to read it — a year will do.".into(),
			));
		},
	};
	let client = reqwest::Client::builder()
		.connect_timeout(std::time::Duration::from_secs(5))
		.timeout(std::time::Duration::from_secs(30))
		.build()
		.expect("a plain http client builds");
	log_actor("lanli_when", ip.0, &user_claims.user);
	let today = when::today_line(get_secs());
	let reply =
		crate::pass::ask_chat(&client, chat, &when::request_body(model, &today, &text))
			.await
			.map_err(|err| {
				(
					StatusCode::BAD_GATEWAY,
					format!("The model didn't answer: {err}"),
				)
			})?;
	let reading = crate::pass::answer_text(&reply)
		.ok_or("the reply had no content".to_string())
		.and_then(|c| when::parse_reply(&c))
		.map_err(|why| {
			(
				StatusCode::BAD_GATEWAY,
				format!("I couldn't read that: {why}"),
			)
		})?;
	let note = if reading.note.is_empty() {
		text.clone()
	} else {
		reading.note
	};
	Ok(Json(
		json!({ "date": reading.date, "place": reading.place, "note": note }),
	))
}

/// `GET /stats` — the two tables' sizes and the last sweep's account.
/// Logged-in, like media's.
pub async fn stats(Extension(db): Extension<LockedAtomic<DB>>) -> impl IntoResponse {
	Json(DBStats::from(&*db.read().unwrap()))
}

/// `GET /proposals` — the asker's open proposals, grouped by cause: sure
/// rows as a count (plus a sample), the unsure tail whole.
pub async fn proposals(
	Extension(db): Extension<LockedAtomic<DB>>,
	Extension(user_claims): Extension<UserClaims>,
) -> impl IntoResponse {
	Json(db.read().unwrap().proposal_groups(&user_claims.user))
}

/// `GET /left` — what the librarian would leave where it is, for the
/// asker: `[ { what: "dir"|"file", path, name, media?, reason, confidence,
/// count? } ]`, newest judgment first. A left dir is one unit, its
/// descendants folded into `count`.
pub async fn left(
	Extension(db): Extension<LockedAtomic<DB>>,
	Extension(user_claims): Extension<UserClaims>,
) -> impl IntoResponse {
	Json(left_view(&db.read().unwrap(), &user_claims.user))
}

/// `GET /proposals/{id}` — one row's evidence, one tap away.
pub async fn proposal_why(
	Path(id): Path<String>,
	Extension(db): Extension<LockedAtomic<DB>>,
	Extension(user_claims): Extension<UserClaims>,
) -> Result<Json<Value>, (StatusCode, String)> {
	db.read()
		.unwrap()
		.proposal_why(&user_claims.user, &id)
		.map(Json)
		.ok_or((StatusCode::NOT_FOUND, "Nothing there.".into()))
}

/// Which rows a door means: named ids exactly, else a whole card (`group`;
/// `batch` still works) — and, for a question, the person's answer.
#[derive(Deserialize, Default)]
#[serde(default)]
pub struct ProposalAction {
	group: Option<String>,
	batch: Option<String>,
	ids: Vec<String>,
	answer: Option<Answer>,
}

impl ProposalAction {
	fn card(&self) -> Option<&str> { self.group.as_deref().or(self.batch.as_deref()) }
}

/// `POST /proposals/accept` `{group}` or `{ids}`, plus `answer: {date?,
/// text?, yes?}` for a question — flips the rows and answers the ops. A
/// card's accept takes the sure rows (the tail is answered one by one);
/// the CALLER runs the ops against media with the user's own token — a
/// `mkdir` answering 409 ("already there") is fine to skip, the seqs media
/// answers are a filing's undo, and a `taken` op is `PATCH
/// {media}/media/{media}` with `body` (its undo rides `undo_ops`).
///
/// A question closes on any answer: a date becomes the members' `taken`
/// (a year is enough), `text` is told about all of them in the asker's
/// name and read by the next judgment, and a yes/no question takes `yes`.
/// Nothing at all is a 400.
///
/// `answer.to` is a place ("resumes", "home/finances/taxes") — the
/// person's own filing, on any card: every open row of the card, the
/// unsure tail included, files under it (`tree/home/…` unless they named
/// a root), and the librarian remembers where they put it.
pub async fn proposals_accept(
	Extension(db): Extension<LockedAtomic<DB>>,
	Extension(user_claims): Extension<UserClaims>,
	Extension(tx_resource): Extension<ResourceSender>,
	ip: ClientIp,
	Json(body): Json<ProposalAction>,
) -> Result<Json<Value>, (StatusCode, String)> {
	let user = &user_claims.user;
	let answer = body.answer.clone().unwrap_or_default();
	let text = answer.text.trim().to_string();
	if text.chars().count() > told::TEXT_MAX {
		return Err((
			StatusCode::BAD_REQUEST,
			format!("Keep it under {} characters.", told::TEXT_MAX),
		));
	}
	let date = answer.date.trim();
	let ts = if date.is_empty() {
		None
	} else {
		Some(date_secs(date).ok_or((
			StatusCode::BAD_REQUEST,
			"That's not a date I can read — a year will do.".to_string(),
		))?)
	};
	let place = place_of(&answer.to);
	if !answer.to.trim().is_empty() && place.is_none() {
		return Err((
			StatusCode::BAD_REQUEST,
			"That's not a place I can file under.".into(),
		));
	}
	// What the named rows ask for, before anything flips
	let (asks, yes_no) = {
		let db = db.read().unwrap();
		let mut asks = false;
		let mut yes_no = false;
		for p in db.proposals().values() {
			let named = if !body.ids.is_empty() {
				body.ids.contains(&p.id)
			} else {
				body.card().is_some_and(|c| c == p.batch)
			};
			if named && p.state == State::Open {
				asks |= p.is_question();
				yes_no |= p.rule == "leave?";
			}
		}
		(asks, yes_no)
	};
	if yes_no && answer.yes.is_none() {
		return Err((StatusCode::BAD_REQUEST, "Yes or no?".into()));
	}
	if asks && !yes_no && ts.is_none() && text.is_empty() && place.is_none() {
		return Err((
			StatusCode::BAD_REQUEST,
			"Say something — a year, a place, or a word about them.".into(),
		));
	}

	// A person's own place takes the whole card, tail included; the
	// librarian's place takes what it was sure of
	let mut rows = db.write().unwrap().proposal_flip(
		user,
		body.card(),
		&body.ids,
		State::Open,
		State::Accepted,
		place.is_none(),
	);
	if rows.is_empty() {
		return Err((StatusCode::NOT_FOUND, "Nothing open matches that.".into()));
	}
	if let Some(place) = &place {
		let mut db = db.write().unwrap();
		retarget(&db, &mut rows, place);
		for row in &rows {
			if let Some(p) = db.proposals_mut().get_mut(&row.id) {
				p.to = row.to.clone();
			}
		}
	}
	let (questions, filings): (Vec<Proposal>, Vec<Proposal>) = rows
		.iter()
		.cloned()
		.partition(|p| p.is_question() && place.is_none());
	let mut ops = ops_for(&filings);
	let mut undo_ops = Vec::new();
	if let (Some(ts), false) = (ts, questions.is_empty()) {
		let (dated, undo) = taken_ops(&questions, ts);
		ops.extend(dated);
		undo_ops.extend(undo);
	}
	// What they said, in their words — the one thing here nobody can
	// recompute, so it's on disk before the reply. A place is a word too:
	// the next judgment learns where this person files such things.
	let mut told = Value::Null;
	let now = get_secs();
	let said = match (&place, text.is_empty()) {
		(Some(place), true) => format!("→ {place}"),
		_ => text.clone(),
	};
	if (!questions.is_empty() || place.is_some()) && !said.is_empty() {
		let b3s: Vec<B3> = rows.iter().map(|p| p.b3.clone()).collect();
		if let Ok(row) = db.write().unwrap().tell(user, &b3s, &said, now) {
			log_actor("lanli_told", ip.0, user);
			told = row.view();
		}
	}
	// The answer, remembered against the card — the next judgment reads it
	{
		let mut db = db.write().unwrap();
		let mut cards: BTreeSet<&str> = questions.iter().map(|p| p.batch.as_str()).collect();
		// A place names the card's answer only when the whole card went; a
		// row or two filed by name leave the card open and unanswered
		if yes_no || (place.is_some() && body.ids.is_empty()) {
			cards.extend(rows.iter().map(|p| p.batch.as_str()));
		}
		let cards: Vec<String> = cards.into_iter().map(String::from).collect();
		for card in cards {
			let state = match answer.yes {
				Some(true) if yes_no => AnswerState::Confirmed,
				Some(false) if yes_no => AnswerState::Dismissed,
				_ => AnswerState::Answered,
			};
			let (judged, about) = db
				.cards()
				.get(&card)
				.map(|m| (m.judged.clone(), m.what.clone()))
				.unwrap_or_default();
			db.answers_mut().insert(card, GroupAnswer {
				state,
				text: said.clone(),
				by: user.clone(),
				when: now,
				judged,
				about,
				..Default::default()
			});
		}
	}
	log_node("lanli_proposals", [0, rows.len() as u64, 0, 0, 0]);
	write_down(&db).await;
	if !told.is_null() {
		tx_resource.send("facets".into()).ok();
	}
	tx_resource.send("proposals".into()).ok();
	Ok(Json(json!({
		"ids": rows.iter().map(|p| p.id.clone()).collect::<Vec<_>>(),
		"count": rows.len(),
		"ops": ops,
		"undo_ops": undo_ops,
		"told": told,
	})))
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct ReplyBody {
	group: Option<String>,
	batch: Option<String>,
	ids: Vec<String>,
	text: String,
}

/// `POST /proposals/reply` `{group|ids, text}` — a word back on any card,
/// when it names neither a date nor a place: "these are bank statements,
/// not tax forms". The words are told about every row of the card in
/// the person's name, the card's rows come down, and the group is judged
/// again first thing, with the words in front of the model. Whatever it
/// says next comes back as a fresh card — the same one, if it still
/// thinks so. Nothing moves here.
pub async fn proposals_reply(
	Extension(db): Extension<LockedAtomic<DB>>,
	Extension(user_claims): Extension<UserClaims>,
	Extension(tx_resource): Extension<ResourceSender>,
	ip: ClientIp,
	Json(body): Json<ReplyBody>,
) -> Result<Json<Value>, (StatusCode, String)> {
	let user = &user_claims.user;
	let text = body.text.trim().to_string();
	if text.is_empty() {
		return Err((StatusCode::BAD_REQUEST, "Say something first.".into()));
	}
	if text.chars().count() > told::TEXT_MAX {
		return Err((
			StatusCode::BAD_REQUEST,
			format!("Keep it under {} characters.", told::TEXT_MAX),
		));
	}
	let card = body.group.as_deref().or(body.batch.as_deref());
	let rows: Vec<Proposal> = {
		let db = db.read().unwrap();
		db.proposals()
			.values()
			.filter(|p| p.state == State::Open && p.owners.contains(user))
			.filter(|p| {
				if !body.ids.is_empty() {
					body.ids.contains(&p.id)
				} else {
					card.is_some_and(|c| c == p.batch)
				}
			})
			.cloned()
			.collect()
	};
	if rows.is_empty() {
		return Err((StatusCode::NOT_FOUND, "Nothing open matches that.".into()));
	}
	let now = get_secs();
	let b3s: Vec<B3> = rows.iter().map(|p| p.b3.clone()).collect();
	let cards: BTreeSet<String> = rows.iter().map(|p| p.batch.clone()).collect();
	let mut judged: BTreeSet<String> = BTreeSet::new();
	{
		let mut db = db.write().unwrap();
		if let Ok(_row) = db.tell(user, &b3s, &text, now) {
			log_actor("lanli_told", ip.0, user);
		}
		for card in &cards {
			let (backing, about) = db
				.cards()
				.get(card)
				.map(|m| (m.judged.clone(), m.what.clone()))
				.unwrap_or_default();
			judged.insert(if backing.is_empty() {
				card.clone()
			} else {
				backing.clone()
			});
			db.answers_mut().insert(card.clone(), GroupAnswer {
				state: AnswerState::Answered,
				text: text.clone(),
				by: user.clone(),
				when: now,
				judged: backing,
				about,
				..Default::default()
			});
		}
		// The rows come down: the next derivation brings back whatever the
		// re-judgment says — the same card again, if it still thinks so
		for row in &rows {
			db.proposals_mut().remove(&row.id);
		}
	}
	log_node("lanli_proposals", [0, 0, rows.len() as u64, 0, 0]);
	write_down(&db).await;
	for g in judged {
		crate::sweep::nudge_path(&g);
	}
	tx_resource.send("facets".into()).ok();
	tx_resource.send("proposals".into()).ok();
	Ok(Json(json!({ "count": rows.len() })))
}

/// `POST /proposals/dismiss` — a state flip, remembered against the
/// card and, through its rows, against the files (`proposals::derive`):
/// a dismissed filing leaves the file where it is for good, a dismissed
/// question is never asked again (a filing may still be proposed), and
/// neither is ever flagged as a stranger. The judgment stays cached and
/// the next one sees the person said no. A card's dismiss covers every
/// open row of it, tail included.
pub async fn proposals_dismiss(
	Extension(db): Extension<LockedAtomic<DB>>,
	Extension(user_claims): Extension<UserClaims>,
	Extension(tx_resource): Extension<ResourceSender>,
	Json(body): Json<ProposalAction>,
) -> Result<Json<Value>, (StatusCode, String)> {
	let rows = db.write().unwrap().proposal_flip(
		&user_claims.user,
		body.card(),
		&body.ids,
		State::Open,
		State::Dismissed,
		false,
	);
	if rows.is_empty() {
		return Err((StatusCode::NOT_FOUND, "Nothing open matches that.".into()));
	}
	if let Some(card) = body.card() {
		db.write()
			.unwrap()
			.answers_mut()
			.insert(card.to_string(), GroupAnswer {
				state: AnswerState::Dismissed,
				by: user_claims.user.clone(),
				when: get_secs(),
				..Default::default()
			});
	}
	log_node("lanli_proposals", [0, 0, rows.len() as u64, 0, 0]);
	write_down(&db).await;
	tx_resource.send("proposals".into()).ok();
	Ok(Json(json!({ "count": rows.len() })))
}

/// `POST /proposals/undone` — the caller ran media's undo and the files
/// are back; the rows flip so the librarian remembers it was wrong and
/// never re-proposes it.
pub async fn proposals_undone(
	Extension(db): Extension<LockedAtomic<DB>>,
	Extension(user_claims): Extension<UserClaims>,
	Extension(tx_resource): Extension<ResourceSender>,
	Json(body): Json<ProposalAction>,
) -> Result<Json<Value>, (StatusCode, String)> {
	let rows = db.write().unwrap().proposal_flip(
		&user_claims.user,
		body.card(),
		&body.ids,
		State::Accepted,
		State::Undone,
		false,
	);
	if rows.is_empty() {
		return Err((
			StatusCode::NOT_FOUND,
			"Nothing accepted matches that.".into(),
		));
	}
	if let Some(card) = body.card() {
		db.write().unwrap().answers_mut().remove(card);
	}
	log_node("lanli_proposals", [0, 0, 0, rows.len() as u64, 0]);
	tx_resource.send("proposals".into()).ok();
	Ok(Json(json!({ "count": rows.len() })))
}

/// `POST /proposals/seen` `{group}` — a receipt read and put away: off
/// the list, and its one-tap undo folds with it (media's history still
/// holds the moves). Nothing unread under that name is a 404.
pub async fn proposals_seen(
	Extension(db): Extension<LockedAtomic<DB>>,
	Extension(user_claims): Extension<UserClaims>,
	Extension(tx_resource): Extension<ResourceSender>,
	Json(body): Json<ProposalAction>,
) -> Result<Json<Value>, (StatusCode, String)> {
	let user = &user_claims.user;
	let Some(card) = body.card() else {
		return Err((StatusCode::BAD_REQUEST, "Say which receipt.".into()));
	};
	let key = if card == crate::proposals::DATES {
		crate::proposals::receipt_key(user)
	} else {
		card.to_string()
	};
	let count = {
		let mut db = db.write().unwrap();
		match db.answers_mut().get_mut(&key) {
			Some(a) if a.state == AnswerState::Done => {
				a.state = AnswerState::Seen;
				a.ids.len()
			},
			_ => return Err((StatusCode::NOT_FOUND, "No receipt here.".into())),
		}
	};
	write_down(&db).await;
	tx_resource.send("proposals".into()).ok();
	Ok(Json(json!({ "count": count })))
}

/// `POST /proposals/undo` `{group}` — put a receipt back: the librarian
/// runs media's `tree/undo` with the seqs it kept, as itself for the
/// asker (`X-For`), and the rows it names flip to undone so it remembers.
pub async fn proposals_undo(
	Extension(db): Extension<LockedAtomic<DB>>,
	Extension(user_claims): Extension<UserClaims>,
	Extension(tx_resource): Extension<ResourceSender>,
	Json(body): Json<ProposalAction>,
) -> Result<Json<Value>, (StatusCode, String)> {
	let user = &user_claims.user;
	let Some(card) = body.card() else {
		return Err((StatusCode::BAD_REQUEST, "Say which receipt.".into()));
	};
	let key = if card == crate::proposals::DATES {
		crate::proposals::receipt_key(user)
	} else {
		card.to_string()
	};
	let (seqs, ids) = {
		let db = db.read().unwrap();
		match db.answers().get(&key) {
			Some(a) if a.state == AnswerState::Done => (a.seqs.clone(), a.ids.clone()),
			_ => return Err((StatusCode::NOT_FOUND, "Nothing to put back.".into())),
		}
	};
	let Some(media) = crate::media_url() else {
		return Err((StatusCode::SERVICE_UNAVAILABLE, "No media here.".into()));
	};
	let token = auth::service::mint(crate::serve::SERVICE);
	let client = reqwest::Client::builder()
		.connect_timeout(std::time::Duration::from_secs(5))
		.timeout(std::time::Duration::from_secs(30))
		.build()
		.expect("a plain http client builds");
	let res = client
		.post(format!("{media}/tree/undo"))
		.header(reqwest::header::AUTHORIZATION, format!("Bearer {token}"))
		.header("x-for", user)
		.header("x-real-ip", "127.0.0.1")
		.json(&json!({ "seqs": seqs }))
		.send()
		.await
		.map_err(|err| {
			(
				StatusCode::BAD_GATEWAY,
				format!("media didn't answer: {err}"),
			)
		})?;
	if !res.status().is_success() {
		return Err((
			StatusCode::BAD_GATEWAY,
			format!("media said no: {}", res.status()),
		));
	}
	let rows = {
		let mut db = db.write().unwrap();
		// The rows the receipt names; a receipt from before rows were named
		// covers its whole batch
		let rows = if ids.is_empty() {
			db.proposal_flip(user, Some(card), &[], State::Done, State::Undone, false)
		} else {
			db.proposal_flip(user, None, &ids, State::Done, State::Undone, false)
		};
		if let Some(a) = db.answers_mut().get_mut(&key) {
			a.state = AnswerState::Undone;
			a.seqs.clear();
		}
		rows
	};
	log_node("lanli_proposals", [0, 0, 0, rows.len() as u64, 0]);
	write_down(&db).await;
	tx_resource.send("proposals".into()).ok();
	tx_resource.send("facets".into()).ok();
	Ok(Json(json!({ "count": rows.len() })))
}

// ── told ────────────────────────────────────────────────────────────────

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct TellBody {
	b3s: Vec<B3>,
	text: String,
}

/// `POST /told` `{b3s, text}` — says something about content you own.
/// Hashes that aren't yours are dropped quietly; none left is a 400.
pub async fn told_post(
	Extension(db): Extension<LockedAtomic<DB>>,
	Extension(user_claims): Extension<UserClaims>,
	Extension(tx_resource): Extension<ResourceSender>,
	ip: ClientIp,
	Json(body): Json<TellBody>,
) -> Result<Json<Value>, (StatusCode, String)> {
	let row = db
		.write()
		.unwrap()
		.tell(&user_claims.user, &body.b3s, &body.text, get_secs())
		.map_err(|why| (StatusCode::BAD_REQUEST, why))?;
	log_actor("lanli_told", ip.0, &user_claims.user);
	// A told fact is the one thing here nobody can recompute: on disk now,
	// not at shutdown
	write_down(&db).await;
	// The leaves carry what was said — open views re-request off this
	tx_resource.send("facets".into()).ok();
	Ok(Json(row.view()))
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct ToldQuery {
	b3: String,
}

/// `GET /told?b3=` — everything said about one content you own.
pub async fn told_get(
	Query(query): Query<ToldQuery>,
	Extension(db): Extension<LockedAtomic<DB>>,
	Extension(user_claims): Extension<UserClaims>,
) -> impl IntoResponse {
	let rows: Vec<Value> = db
		.read()
		.unwrap()
		.told_for(&user_claims.user, &query.b3)
		.iter()
		.map(|t| t.view())
		.collect();
	Json(rows)
}

/// `DELETE /told/{id}` — the author takes it back; nobody else can.
pub async fn told_delete(
	Path(id): Path<String>,
	Extension(db): Extension<LockedAtomic<DB>>,
	Extension(user_claims): Extension<UserClaims>,
	Extension(tx_resource): Extension<ResourceSender>,
) -> Result<Json<Value>, (StatusCode, String)> {
	db.write()
		.unwrap()
		.untell(&user_claims.user, &id)
		.map_err(|(there, why)| {
			(
				if there {
					StatusCode::FORBIDDEN
				} else {
					StatusCode::NOT_FOUND
				},
				why,
			)
		})?;
	write_down(&db).await;
	tx_resource.send("facets".into()).ok();
	Ok(Json(json!({ "id": id })))
}

/// The savefile, written off the runtime — what the told doors call after
/// a write, so a crash never eats what a person said.
async fn write_down(db: &LockedAtomic<DB>) {
	let db = db.clone();
	tokio::task::spawn_blocking(move || {
		common::init::save_db(crate::serve::conf(), &db, false)
	})
	.await
	.ok();
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct AboutQuery {
	b3: String,
}

/// `GET /about?b3=` — one content as the librarian sees it, for its owner:
/// what the look saw and what people told it, newest first. Not yours, or
/// never heard of, is a 404.
pub async fn about(
	Query(query): Query<AboutQuery>,
	Extension(db): Extension<LockedAtomic<DB>>,
	Extension(user_claims): Extension<UserClaims>,
) -> Result<Json<Value>, (StatusCode, String)> {
	db.read()
		.unwrap()
		.about(&user_claims.user, &query.b3)
		.map(Json)
		.ok_or((StatusCode::NOT_FOUND, "Nothing there.".into()))
}

// ── search ────────────────────────────────────────────────────────────────

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct SearchQuery {
	q: String,
	limit: Option<usize>,
}

/// `GET /search?q=&limit=` — your contents in your words, best first:
/// `[ { media, b3, name, caption, score } ]`. Nothing asked is a 400.
pub async fn search(
	Query(query): Query<SearchQuery>,
	Extension(db): Extension<LockedAtomic<DB>>,
	Extension(user_claims): Extension<UserClaims>,
	ip: ClientIp,
) -> Result<Json<Vec<Value>>, (StatusCode, String)> {
	if search::tokens(&query.q).is_empty() {
		return Err((StatusCode::BAD_REQUEST, "What are you looking for?".into()));
	}
	let rows = db.read().unwrap().search(
		&user_claims.user,
		&query.q,
		query.limit.unwrap_or(search::LIMIT),
	);
	log_actor("lanli_search", ip.0, &user_claims.user);
	Ok(Json(rows))
}
