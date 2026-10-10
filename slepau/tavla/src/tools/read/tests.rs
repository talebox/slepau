//! `read`'s cells: the default read for each kind, the explicit asks beyond
//! it, an ask that names several records at once — in order, one bad id never
//! silencing the good ones, and the ask's total text bounded — and that every
//! door it reaches is spoken with the asker's own token: a fake kurji and a
//! fake lanli, like the neighbouring tools'.

use std::sync::{Arc, Mutex};

use axum::{
	Router,
	extract::{Path, State},
	http::{HeaderMap, HeaderValue, Method, StatusCode, Uri, header},
	response::{IntoResponse, Response},
	routing::get,
};
use common::utils::MutexRecover;
use serde_json::{Value, json};

use super::*;

const NOTE: &str = "the lake trip was 2019\nthe second line says more\n";
const NOTE_ID: &str = "hobab_dabab_kizuz_bofab";
const BOOK_ID: &str = "hobab_dabab_kizuz_bodat";
const PIC_ID: &str = "hobab_dabab_kizuz_bogab";
const DOC_ID: &str = "hobab_dabab_kizuz_bodab";
/// A record nobody holds: a well-formed id the reader's door answers 404 for.
const GONE_ID: &str = "hobab_dabab_kizuz_bofad";
const B3: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

/// A record long enough that the default read is a head and an outline: 300
/// lines, so the line cap is the one hit first.
fn book() -> String {
	(0..300)
		.map(|i| format!("line {i:03} {}", "x".repeat(48)))
		.collect::<Vec<_>>()
		.join("\n")
}

/// The document's extracted words: three pages, a form feed after each.
fn extraction() -> String {
	format!(
		"page one words{p}page two words{p}page three words{p}",
		p = crate::read::PAGE_BREAK
	)
}

/// Everything the fake doors were asked, and with which token.
#[derive(Default)]
struct Asked {
	kurji: Mutex<Vec<(String, String, String)>>,
	lanli: Mutex<Vec<String>>,
}

async fn kurji_door(
	State(asked): State<Arc<Asked>>,
	method: Method,
	uri: Uri,
	Path(id): Path<String>,
	headers: HeaderMap,
) -> Response {
	let cookie = headers
		.get(header::COOKIE)
		.and_then(|v| v.to_str().ok())
		.unwrap_or_default()
		.to_string();
	let query = uri.query().unwrap_or_default().to_string();
	asked
		.kurji
		.mlock()
		.push((method.to_string(), query, cookie));
	let (mime, size, pages, body): (&str, u64, Option<u32>, Vec<u8>) = match id.as_str() {
		NOTE_ID => (
			"text/plain",
			NOTE.len() as u64,
			None,
			NOTE.as_bytes().to_vec(),
		),
		BOOK_ID => {
			let book = book();
			("text/plain", book.len() as u64, None, book.into_bytes())
		},
		PIC_ID => ("image/jpeg", 4096, None, vec![0xFF, 0xD8, 0xFF]),
		DOC_ID => (
			"application/pdf",
			extraction().len() as u64,
			Some(3),
			extraction().into_bytes(),
		),
		_ => return (StatusCode::NOT_FOUND, "no such record").into_response(),
	};
	if method == Method::HEAD {
		let mut res = Response::new(axum::body::Body::empty());
		res
			.headers_mut()
			.insert(header::CONTENT_TYPE, HeaderValue::from_str(mime).unwrap());
		res
			.headers_mut()
			.insert(header::CONTENT_LENGTH, HeaderValue::from(size));
		if let Some(pages) = pages {
			res
				.headers_mut()
				.insert("x-doc-pages", HeaderValue::from(pages));
		}
		return res;
	}
	// The bytes half: `raw=true` is the record as uploaded, `type=text/plain`
	// a document's extraction — the two asks the resolver makes too.
	([(header::CONTENT_TYPE, mime)], body).into_response()
}

async fn lanli_door(
	State(asked): State<Arc<Asked>>,
	headers: HeaderMap,
	axum::extract::Query(q): axum::extract::Query<
		std::collections::HashMap<String, String>,
	>,
) -> Response {
	let cookie = headers
		.get(header::COOKIE)
		.and_then(|v| v.to_str().ok())
		.unwrap_or_default()
		.to_string();
	asked.lanli.mlock().push(cookie.clone());
	let owner = if cookie.contains("anna") {
		"anna"
	} else {
		"bob"
	};
	if owner == "anna" && q.get("b3").map(String::as_str) == Some(B3) {
		axum::Json(json!({
			"b3": B3,
			"media": PIC_ID,
			"caption": "A paddle boat on the lake.",
			"tags": ["lake", "boat"],
			"seen_text": "CAMP 2019",
			"when_guess": "1990s",
		}))
		.into_response()
	} else {
		(StatusCode::NOT_FOUND, "Nothing there.").into_response()
	}
}

async fn fake() -> (String, Arc<Asked>) {
	let asked = Arc::new(Asked::default());
	let app = Router::new()
		.route("/kurji/{id}", get(kurji_door))
		.route("/about", get(lanli_door))
		.with_state(asked.clone());
	let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
	let addr = listener.local_addr().unwrap();
	tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
	(format!("http://{addr}"), asked)
}

fn ctx_at(base: &str, cookie: &str) -> ToolContext {
	ToolContext {
		kurji_url: Some(base.to_string()),
		lanli_url: Some(base.to_string()),
		auth_cookie: Some(cookie.to_string()),
		user: cookie.to_string(),
		..Default::default()
	}
}

async fn run_tool(args: Value, ctx: ToolContext) -> Value {
	tokio::task::spawn_blocking(move || run(args, &ctx))
		.await
		.unwrap()
}

/// The one record an ask with a single id answered.
fn only(out: &Value) -> &Value {
	let records = out["records"].as_array().expect("an ask answers records");
	assert_eq!(records.len(), 1, "{out}");
	&records[0]
}

#[tokio::test]
async fn a_note_reads_whole_and_the_askers_own_token_spoke_every_door() {
	let (base, asked) = fake().await;
	let out = run_tool(json!({"ids": [NOTE_ID]}), ctx_at(&base, "anna-token")).await;
	let rec = only(&out);
	assert_eq!(rec["kind"], "text");
	assert_eq!(rec["mime"], "text/plain");
	assert_eq!(rec["size"], NOTE.len());
	assert_eq!(rec["text"], NOTE, "a short note is read whole");

	let log = asked.kurji.mlock().clone();
	assert_eq!(
		log
			.iter()
			.map(|(m, q, _)| (m.as_str(), q.as_str()))
			.collect::<Vec<_>>(),
		[("HEAD", ""), ("GET", "raw=true")],
		"the type first, then the words: {log:?}"
	);
	assert!(log.iter().all(|(.., c)| c == "auth=anna-token"));
}

#[tokio::test]
async fn a_long_record_reads_its_head_and_an_outline_of_the_rest() {
	let (base, _asked) = fake().await;
	let out = run_tool(json!({"ids": [BOOK_ID]}), ctx_at(&base, "anna-token")).await;
	let book = book();
	// The rule, byte for byte, for the same bytes and the same size the door
	// handed over.
	let expected =
		crate::read::default_read(book.as_bytes(), false, Some(book.len() as u64));
	assert_eq!(
		only(&out)["text"],
		expected,
		"the tool and the rule are one"
	);
	assert!(
		only(&out)["text"]
			.as_str()
			.unwrap()
			.contains("(default read:"),
		"{out}"
	);
	assert!(
		only(&out)["text"]
			.as_str()
			.unwrap()
			.contains(&format!("from_line={}", crate::read::HEAD_LINES + 1)),
		"{out}"
	);

	// …and the model can come back for the rest
	let rest = run_tool(
		json!({"ids": [BOOK_ID], "from_line": crate::read::HEAD_LINES + 1, "lines": 3}),
		ctx_at(&base, "anna-token"),
	)
	.await;
	assert!(
		only(&rest)["text"]
			.as_str()
			.unwrap()
			.starts_with("line 080"),
		"{rest}"
	);
}

#[tokio::test]
async fn a_picture_answers_with_what_the_household_knows_and_never_its_bytes() {
	let (base, asked) = fake().await;
	let out = run_tool(json!({"b3": B3}), ctx_at(&base, "anna-token")).await;
	let rec = only(&out);
	assert_eq!(rec["id"], PIC_ID, "the librarian named the record");
	assert_eq!(rec["kind"], "image");
	assert_eq!(rec["size"], 4096);
	assert_eq!(rec["reads"]["caption"], "A paddle boat on the lake.");
	assert_eq!(rec["reads"]["seen_text"], "CAMP 2019");
	assert!(rec.get("text").is_none(), "no bytes of a picture: {out}");

	// …and the only thing fetched was a HEAD: a picture's body never crossed
	let log = asked.kurji.mlock().clone();
	assert_eq!(log.len(), 1, "{log:?}");
	assert_eq!(log[0].0, "HEAD");
	assert_eq!(asked.lanli.mlock().len(), 1, "the librarian, asked once");
	assert_eq!(asked.lanli.mlock()[0], "auth=anna-token");
}

#[tokio::test]
async fn a_slice_asks_for_more_than_the_default_read() {
	let (base, _asked) = fake().await;
	let lines = run_tool(
		json!({"ids": [NOTE_ID], "from_line": 2, "lines": 1}),
		ctx_at(&base, "anna-token"),
	)
	.await;
	assert_eq!(only(&lines)["text"], "the second line says more");

	let bytes = run_tool(
		json!({"ids": [NOTE_ID], "from_byte": 0, "bytes": 3}),
		ctx_at(&base, "anna-token"),
	)
	.await;
	assert_eq!(only(&bytes)["text"], "the");

	let all = run_tool(
		json!({"ids": [NOTE_ID], "all": true}),
		ctx_at(&base, "anna-token"),
	)
	.await;
	assert_eq!(only(&all)["text"], NOTE, "the whole of a short record");

	// A slice past the end is nothing, not an error
	let past = run_tool(
		json!({"ids": [NOTE_ID], "from_line": 900}),
		ctx_at(&base, "anna-token"),
	)
	.await;
	assert_eq!(only(&past)["text"], "");
}

#[tokio::test]
async fn a_document_answers_a_page_and_says_what_it_is() {
	let (base, _asked) = fake().await;
	let out = run_tool(json!({"ids": [DOC_ID]}), ctx_at(&base, "anna-token")).await;
	let rec = only(&out);
	assert_eq!(rec["kind"], "document");
	assert_eq!(rec["pages"], 3);
	assert_eq!(
		rec["text"],
		extraction(),
		"a short extraction is read whole"
	);

	let page = run_tool(
		json!({"ids": [DOC_ID], "page": 2}),
		ctx_at(&base, "anna-token"),
	)
	.await;
	assert_eq!(only(&page)["text"], "page two words");

	let past = run_tool(
		json!({"ids": [DOC_ID], "page": 9}),
		ctx_at(&base, "anna-token"),
	)
	.await;
	assert!(
		only(&past)["text"].as_str().unwrap().contains("no page 9"),
		"{past}"
	);
}

#[tokio::test]
async fn a_field_is_one_known_thing_wherever_it_lives() {
	let (base, _asked) = fake().await;
	let size = run_tool(
		json!({"b3": B3, "field": "size"}),
		ctx_at(&base, "anna-token"),
	)
	.await;
	assert_eq!(only(&size)["field"], "size");
	assert_eq!(only(&size)["value"], 4096);

	let caption = run_tool(
		json!({"b3": B3, "field": "caption"}),
		ctx_at(&base, "anna-token"),
	)
	.await;
	assert_eq!(only(&caption)["value"], "A paddle boat on the lake.");

	// A librarian field with no b3: named, not guessed
	let bare = run_tool(
		json!({"ids": [PIC_ID], "field": "caption"}),
		ctx_at(&base, "anna-token"),
	)
	.await;
	assert!(
		only(&bare)["error"].as_str().unwrap().contains("b3"),
		"{bare}"
	);
}

#[tokio::test]
async fn garbage_and_silence_are_refused_before_any_wire_call() {
	let (base, asked) = fake().await;
	// A malformed ask is the whole ask's error…
	for args in [
		json!({}),
		json!({"b3": "short"}),
		json!({"ids": "not-an-array"}),
	] {
		let out = run_tool(args, ctx_at(&base, "anna-token")).await;
		assert!(out["error"].is_string(), "{out}");
	}
	// …and an id that names nothing is its own entry's, never a neighbour's.
	for args in [
		json!({"ids": ["not-an-id"]}),
		json!({"ids": ["../../stats"]}),
	] {
		let out = run_tool(args, ctx_at(&base, "anna-token")).await;
		assert!(only(&out)["error"].is_string(), "{out}");
	}
	assert!(asked.kurji.mlock().is_empty(), "no wire was touched");
	assert!(asked.lanli.mlock().is_empty());

	// No session: a sentence, and no door asked
	let out = run_tool(json!({"ids": [NOTE_ID]}), ToolContext {
		kurji_url: Some(base.clone()),
		..Default::default()
	})
	.await;
	assert!(out["error"].as_str().unwrap().contains("session"), "{out}");
}

#[tokio::test]
async fn a_second_members_token_sees_nothing_of_the_firsts() {
	let (base, _asked) = fake().await;
	let out = run_tool(json!({"b3": B3}), ctx_at(&base, "bob-token")).await;
	assert!(
		only(&out)["reads"]["error"].is_string(),
		"the librarian's own no: {out}"
	);
	assert!(out.get("caption").is_none());
}

/// **Many ids, one ask, in the order asked.** A picture between two notes
/// answers what is known of it without a byte of its body, and each record
/// keeps its own entry at its own place.
#[tokio::test]
async fn several_ids_come_back_in_the_order_asked() {
	let (base, _asked) = fake().await;
	let out = run_tool(
		json!({"ids": [NOTE_ID, PIC_ID, BOOK_ID]}),
		ctx_at(&base, "anna-token"),
	)
	.await;
	let records = out["records"].as_array().unwrap();
	assert_eq!(records.len(), 3, "{out}");
	assert_eq!(records[0]["id"], NOTE_ID);
	assert_eq!(records[1]["id"], PIC_ID);
	assert_eq!(records[2]["id"], BOOK_ID);
	assert_eq!(records[0]["text"], NOTE);
	assert_eq!(records[1]["kind"], "image");
	assert!(records[1].get("text").is_none());
	assert!(
		records[2]["text"]
			.as_str()
			.unwrap()
			.contains("(default read:"),
		"{out}"
	);
}

/// **One bad id spoils nothing.** The malformed id and the vanished record
/// each answer with their own error, and the records beside them read.
#[tokio::test]
async fn one_bad_id_answers_its_own_error_and_not_its_neighbours() {
	let (base, _asked) = fake().await;
	let out = run_tool(
		json!({"ids": [NOTE_ID, "not-an-id", PIC_ID, GONE_ID]}),
		ctx_at(&base, "anna-token"),
	)
	.await;
	let records = out["records"].as_array().unwrap();
	assert_eq!(records.len(), 4, "{out}");
	assert_eq!(records[0]["text"], NOTE, "the good note still reads");
	assert!(
		records[1]["error"].as_str().unwrap().contains("media id"),
		"{out}"
	);
	assert_eq!(
		records[2]["kind"], "image",
		"the good picture still answers"
	);
	assert!(records[2].get("error").is_none(), "{out}");
	assert!(
		records[3]["error"].as_str().unwrap().contains("404"),
		"the gone record's own no: {out}"
	);
}

/// **An ask's total text is bounded.** Four books read at once with `all` cost
/// more than one ask carries: the records before the bound read whole, and the
/// one it reaches is named rather than silently dropped.
#[tokio::test]
async fn an_asks_total_text_is_bounded_and_names_what_it_left() {
	let (base, _asked) = fake().await;
	let out = run_tool(
		json!({"ids": [BOOK_ID, BOOK_ID, BOOK_ID, BOOK_ID], "all": true}),
		ctx_at(&base, "anna-token"),
	)
	.await;
	let book = book();
	let records = out["records"].as_array().unwrap();
	assert_eq!(records.len(), 4, "{out}");
	for rec in &records[..3] {
		assert_eq!(rec["text"], book, "a record inside the bound reads whole");
	}
	let left = records[3]["left_out"]
		.as_str()
		.unwrap_or_else(|| panic!("the fourth record is named: {out}"));
	assert!(left.contains(&TOTAL_TEXT.to_string()), "{left}");
	assert!(records[3].get("text").is_none(), "no silent drop: {out}");
}

/// **An ask names at most [`MAX_IDS`] records** — the rest are told so in
/// their own entries, in their own place.
#[tokio::test]
async fn an_ask_names_at_most_the_most_records() {
	let (base, _asked) = fake().await;
	let ids: Vec<&str> = std::iter::repeat_n(NOTE_ID, MAX_IDS + 1).collect();
	let out = run_tool(json!({"ids": ids}), ctx_at(&base, "anna-token")).await;
	let records = out["records"].as_array().unwrap();
	assert_eq!(records.len(), MAX_IDS + 1, "{out}");
	assert_eq!(records[0]["text"], NOTE);
	assert!(
		records[MAX_IDS]["error"]
			.as_str()
			.unwrap()
			.contains(&format!("at most {MAX_IDS}")),
		"{out}"
	);
}

/// **A `b3` hashes one record, so it answers for one record.** In a batch it
/// rides beside the record it names — here the picture — and never beside the
/// note read with it; a librarian field asked of the wrong record says so
/// instead of answering with a stranger's caption.
#[tokio::test]
async fn one_b3_answers_for_the_record_it_names_and_no_other() {
	let (base, _asked) = fake().await;
	let out = run_tool(
		json!({"ids": [NOTE_ID, PIC_ID], "b3": B3}),
		ctx_at(&base, "anna-token"),
	)
	.await;
	let records = out["records"].as_array().unwrap();
	assert_eq!(records.len(), 2, "{out}");
	assert!(
		records[0].get("reads").is_none(),
		"the note is not the b3's record: {out}"
	);
	assert_eq!(records[1]["reads"]["caption"], "A paddle boat on the lake.");

	let field = run_tool(
		json!({"ids": [NOTE_ID, PIC_ID], "b3": B3, "field": "caption"}),
		ctx_at(&base, "anna-token"),
	)
	.await;
	let records = field["records"].as_array().unwrap();
	assert!(records[0]["error"].is_string(), "{field}");
	assert_eq!(records[1]["value"], "A paddle boat on the lake.");

	// …and one id with one b3 keeps the shape this tool has always had.
	let lone = run_tool(
		json!({"ids": [PIC_ID], "b3": B3, "field": "caption"}),
		ctx_at(&base, "anna-token"),
	)
	.await;
	assert_eq!(only(&lone)["value"], "A paddle boat on the lake.");
}
