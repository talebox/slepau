//! The semantic pass — evidence and judgment, run after every sweep,
//! still zero cloud unless the household pointed a model row somewhere
//! else (the landlord clause, a keeper's own choice on the settings page,
//! watched through the meter).
//!
//! The honesty rules, enforced here:
//!
//! - **every judgment cached by input hash** — a second pass (or a second
//!   machine with the same groups) re-derives nothing; a live group is
//!   re-asked by [`lanli::judge::wants_rejudge`]'s rule, never by every
//!   new file, and a [`judge::JUDGE_VERSION`] bump re-asks — an answer
//!   under an older key is not read;
//! - **budgeted** — [`PassEnv::look_budget`] looks and reads,
//!   [`PassEnv::hear_budget`] listens, [`PassEnv::judge_budget`]
//!   judgments per sweep, metered to vreji (`lanli_look`, `lanli_hear`,
//!   `lanli_judge`) and visible in `status`;
//! - **the nudge jumps the queue** — a nudged path's groups are judged
//!   first, a nudged hash is looked at and embedded first;
//! - **content stays size-capped** — the only byte paths are kurji's
//!   own lease, thumb and excerpt ([`crate::derive::bytes`]); an over-cap
//!   answer is a *named, cached* skip, never a retry loop;
//! - **no model, no problem** — each job asks its own binding
//!   (`common::models::ask`), and a binding with nothing behind it means
//!   that job idles: the looks and reads, the listens and the judgments
//!   each say so on their own. The stem rung of the clusters still runs,
//!   free, and the deterministic floor (`by-date/`, `by-kind/`) stands;
//! - **describes, never writes** — `describe_group`'s reply becomes a
//!   facet index (`render_labels`), never a move: the librarian holds no
//!   pen (`docs/lanli.md`, seam 4 — kurji's `lanli:file` cap is withdrawn).

use std::{
	collections::{BTreeMap, BTreeSet},
	path::PathBuf,
};

use common::{
	knobs, models,
	utils::{LockRecover, LockedAtomic, MutexRecover, get_secs},
};
use lanli::{
	db::{B3, DB, Gen, Lease, PassStats, read_db, write_db},
	groups::Group,
	hear,
	judge::{self, Placard, Shelf},
	labels::render_labels,
	look, near,
};
use lazy_static::lazy_static;
use log::warn;
use serde_json::{Value, json};
use smuni::{
	clusters::{self, COSINE_THRESHOLD, Member},
	embed::embed,
	judgment::{self, Judgment},
	vectors::Sidecar,
};

use crate::{
	db::{
		MediaId,
		version::{VersionReference, VersionString},
	},
	derive::{
		bytes::{Fetch, Media},
		peaks, witness,
	},
};

/// The byte lease's default cap — text worth embedding fits in 256 KiB;
/// what doesn't is skipped with a named reason, never streamed whole.
pub const DEFAULT_BLOB_MAX: u64 = 256 * 1024;

/// The one reason a lease has no head: kurji said the content is bigger
/// than the cap. Named, cached, and final until the cap is raised.
pub const LEASE_TOO_BIG: &str = "content too big for the byte lease";

/// The read's cooling refusal when the byte door has no bytes for this
/// content (404) — a record mid-GC, a media that hasn't stored them yet.
/// It used to borrow [`look::NO_THUMB`], which says "there is no picture
/// of it": true of a photo, nonsense about a text file, and the wrong
/// sentence for a person reading why their note was never read.
pub const NO_BYTES: &str = "media had no bytes for it";

/// The byte lease's own refusal contract — its cache namespace, and the
/// one reason it names.
///
/// [`lease_pass`] used to answer a persistent non-413 failure with a bare
/// `continue`, remembering nothing: the same wedged blobs then filled the
/// whole batch on every pass, forever, and nothing behind them was ever
/// leased. A cooling refusal moves them out of the queue for an hour and
/// lets the rest through, which is the same discipline the look keeps for
/// a thumb that isn't there yet.
pub const LEASE_VERSION: &str = "lanli-lease-v1";
pub const LEASE_NO_BYTES: &str = "the byte door wouldn't hand these over";

/// The lease refusal's cache key: the content and the cap it was asked
/// at, since a raised cap is a new question.
fn lease_key(b3: &B3, max: u64) -> B3 {
	B3::of_key(judgment::key(LEASE_VERSION, &format!("{b3}\x00{max}")))
}

/// How much of a leased document is remembered, in characters.
///
/// A mean-pooled static embedding saturates fast, and the head of a
/// document is the best single statement of what it is; the rest would
/// cost the savefile a megabyte per thousand files to move a cosine by
/// hundredths. [`lanli::near::LEASE_CAP`] is what actually reaches the
/// recipe, and this is what is kept so the recipe can be re-derived
/// without asking kurji again.
pub const LEASE_HEAD: usize = 1024;

/// How many contents one pass will **lease** — bounds a pass's wall time
/// and its neighbour's rate limit; the rest queue for the next sweep.
/// The built-in embedder needs no such cap ([`embed_pass`]).
pub const EMBED_BATCH: usize = 256;

/// How long one model call may take. Generous on purpose, and **the box
/// waits for the model, it does not trim it**: a household box answers one
/// request at a time, the call may sit behind a person's own question for
/// minutes, and a look at a text-dense picture is a *transcription* —
/// thousands of characters out of one screenshot, which is minutes of
/// generation and no fault at all (the owner, 2026-10-14: the last pass
/// exists to capture everything about the content, never to store a
/// trimmed answer). A five-minute leash made that call a transport error
/// every sweep, so the picture was never looked at and blocked the queue.
/// Past this it is a transport error — nothing cached, asked again next
/// sweep.
pub const REQUEST_SECS: u64 = 1800;

/// How long a connection may take to open.
pub const CONNECT_SECS: u64 = 10;

/// The big model's wake-up probe: any answer within this means it's
/// listening; silence — a timeout, a refused connection — means the
/// judgments skip this pass rather than queue the whole loop behind it,
/// and what the probe heard is what the journal says ([`Woke`]).
pub const PROBE_SECS: u64 = 5;

/// Is this fact's own hash old enough for a look, a read, a listen or a
/// judgment to spend on it (`docs/kurji.md`, "The watched home — churn
/// discipline"): every save mints a new blake3, and no meaning pass
/// spends on one younger than `SETTLE_SECS` — the very knob
/// [`lanli::arrivals::settle_secs`] gates the settle line on, shared
/// rather than duplicated (one window, two consumers).
///
/// Gated on the file's own **mtime**, never `created`: `created` is when
/// kurji's *record* was made, which is "now" for every file a bulk ingest
/// ever touches, old drive or not — gating on it would delay a whole
/// machine's first pass by `SETTLE_SECS` regardless of the bytes' real
/// age. `mtime` is the source machine's own report of when the *content*
/// last changed: an old drive's files carry old mtimes and settle the
/// instant they land (day one stays the floor), while a live build's
/// output keeps resetting its mtime for as long as the build keeps
/// running (so it never settles while the build runs). A fact with no
/// mtime at all (`0` — a drop with nothing to report, every fixture from
/// before this mattered) is never gated: only real evidence of youth can
/// make something too young. The floor (facts, facets) never asks this
/// question — only the three meaning passes below do.
///
/// An mtime **ahead of the clock** — a camera set to 2050, a FAT drive
/// read in the wrong timezone — is settled too. A broken clock is not
/// youth, and the arithmetic below can never clear it on its own: one
/// such file would hold its whole directory's judgment (`judge_pass`
/// asks this of every member) for as many years as the stamp is wrong.
///
/// The window is [`lanli::arrivals::settle_secs`], read **once per pass**
/// and handed down, never per fact: reading it per row cost a `var` plus a
/// `parse` per member under the read guard. It stays a read and never a
/// `static`/`OnceLock` — the integration lanes set `LANLI_SETTLE_SECS` per
/// process and unit tests change it in-process, so one pass's reading is
/// the only honest cache.
pub(crate) fn settled(f: &lanli::db::Facts, now: u64, window: u64) -> bool {
	let mtime = f.mtime / 1_000_000_000;
	f.mtime == 0 || mtime > now || now.saturating_sub(mtime) >= window
}

/// Every group a hash belongs to, by id — built once a pass so the look
/// and hear queues can weigh churn without walking every group per
/// candidate. Cost: one pass over every group's members, once a pass —
/// the same shape building the candidate queues themselves already pays.
fn group_of_map(db: &DB) -> std::collections::HashMap<B3, String> {
	db.groups()
		.values()
		.flat_map(|g| g.members.iter().map(move |b3| (*b3, g.id.clone())))
		.collect()
}

/// The room a silent or timed-out big model gets before the next try:
/// this at first, doubling every time, never more than [`ROOM_MAX_SECS`].
/// One answer resets it. The household's box is a person's first, the
/// librarian's second.
pub const ROOM_MIN_SECS: u64 = 600;
pub const ROOM_MAX_SECS: u64 = 4 * 3600;

/// How many byte fetches one look or listen pass may make, as a multiple
/// of its model budget.
///
/// The budgets gate **model calls**, and that is most of what a pass
/// spends — but not all of it. A thumb that answers 415, 404 or too-big
/// costs a round trip to kurji and a refusal row and never touches the
/// model, so it never counted: on a fresh box where the thumbs are still
/// rendering, one pass walked the *whole* queue, one sequential GET per
/// image, wrote a refusal for each, and did it again an hour later when
/// they cooled off. The queue's own order is what decides who goes first;
/// this only decides how many, and the rest keep their place for the next
/// sweep.
pub const FETCH_BUDGET_FACTOR: u64 = 4;

/// How long a "no picture" (415) refusal stands before the look tries
/// again: content can't change under its hash, but what media can make a
/// picture of does — a converter installed, a document door grown. An
/// hour: a 415 costs no model, only a round trip.
pub const NO_PICTURE_TTL_SECS: u64 = 3600;

/// How many bytes of a text's head the read shows the small model.
pub const READ_HEAD_BYTES: usize = 4 * 1024;

/// A model door went quiet, or failed: double the wait and say how long.
/// Answers the seconds granted.
pub fn give_room(db: &LockedAtomic<DB>, now: u64) -> u64 {
	let mut db = write_db(db);
	let p = &mut db.patience;
	p.big_backoff_secs = (p.big_backoff_secs * 2).clamp(ROOM_MIN_SECS, ROOM_MAX_SECS);
	p.big_until = now + p.big_backoff_secs;
	p.big_backoff_secs
}

/// The big model answered: no room owed.
pub fn room_taken(db: &LockedAtomic<DB>) {
	let mut db = write_db(db);
	db.patience.big_backoff_secs = 0;
	db.patience.big_until = 0;
}

/// What the wake-up probe heard — the whole answer, because "busy" was
/// every failure's sentence and the owner could not tell a gateway that
/// does not serve `/v1/models` from a 503 from a socket nobody listens on.
///
/// The policy is unchanged: [`Woke::Awake`] is *any* HTTP answer, even a
/// 404, and only [`Woke::Asleep`] says no.
pub enum Woke {
	/// It answered: a door is there and the judgments may be asked. A
	/// non-2xx status is no failure *here* by policy — it travels on to the
	/// call itself, whose own line names the status it heard.
	Awake,
	/// It said nothing at all — a timeout, a refused connection, a name
	/// that does not resolve — and this is [`why`]'s sentence for the
	/// journal, which used to be thrown away for the single word "busy".
	Asleep(String),
}

/// Is the model a job asks listening right now? Any HTTP answer counts — even a
/// 404 from a box that doesn't serve `/v1/models` — only silence (a timeout, a
/// refused connection) says no.
pub async fn awake(client: &reqwest::Client, upstream: &str) -> Woke {
	let said = client
		.get(format!("{}/v1/models", upstream.trim_end_matches('/')))
		.timeout(std::time::Duration::from_secs(PROBE_SECS))
		.send()
		.await;
	// The probe is a dial like any other: what it heard is what the
	// settings page reports, so nobody needs a door that dials on request.
	// It rides the **binding** the judge job asks ([`models::JUDGE`]), which
	// is the dropdown the page draws it under.
	match &said {
		Ok(_) => {
			knobs::record(models::JUDGE, true, "");
			Woke::Awake
		},
		Err(err) => {
			let heard = why(err);
			knobs::record(models::JUDGE, false, &heard);
			Woke::Asleep(heard)
		},
	}
}

/// A transport failure in one line, for the settings page: reqwest says
/// the whole chain of causes, and the page has room for a sentence.
fn why(err: &reqwest::Error) -> String {
	let mut source: &dyn std::error::Error = err;
	while let Some(next) = source.source() {
		source = next;
	}
	source.to_string()
}

// ── the spend policy ────────────────────────────────────────────────────

/// What one upstream's answer means for the queue standing behind it.
///
/// The asymmetry is the whole point. A **4xx is the door saying this
/// request is wrong** — the pile overflows a household model's context
/// window, the picture isn't a shape it decodes, the minute of sound
/// isn't either — and asking the very same question again next sweep is
/// the definition of a stall. Every one of these queues is deterministic,
/// so a question the door won't take migrates to the front and sits there
/// blocking everything behind it, forever. A **5xx is the door saying it
/// is unwell**, and everything queued behind it deserves the same wait
/// rather than a refusal each.
///
/// | it said | what that means | what happens |
/// |---|---|---|
/// | 2xx | fine | read the body |
/// | 408, 429 | *later*, not *wrong* | back off, the queue waits |
/// | 401, 403, 404, 407 | the **door**, not this input | back off, the queue waits |
/// | any other 4xx | **this input** is bad | a named refusal for it, on to the next |
/// | 5xx, anything else | the door is unwell | back off, the queue waits |
///
/// The four 4xx exceptions earn their place: a 429 that refused every
/// candidate would cache a rate limit as if it were a verdict on the
/// content, and a wrong key or a door that doesn't serve the endpoint at
/// all would write one refusal per file in the corpus for a fault that
/// has nothing to do with any of them.
///
/// **Above the table: an input that keeps failing on its own.** A 5xx
/// aborts the pass and caches nothing, which is the right answer to a
/// door having a bad minute and the wrong one to the single file that
/// breaks it every single time — the queues are deterministic, so that
/// file leads again next sweep, and the stall survives the table (R3).
/// So the give-ups are counted ([`stumbled`]): an input given up on
/// [`STUMBLES_MAX`] times inside [`STUMBLE_TTL_SECS`] earns a named
/// [`kept_failing`] refusal and the queue moves on, whatever the status
/// said. The *shape* of the failures does the telling for free — a
/// poisoned input leads its queue and fails on every attempt, while a
/// door that is genuinely down aborts on its first candidate every pass,
/// so nothing behind it ever gets a second try to count. And only what
/// the door **answered** counts: a refused connection is no word about
/// any input, and a box with its model unplugged must not slowly mark
/// its whole corpus.
///
/// **The shape of an answer is part of it.** This table is written in
/// status codes, and a door can stall the very same queue without ever
/// leaving the 2xx column: it answers 200 and hands back something that
/// was never a reply — half a stream, an HTML error page, a proxy's
/// apology. Read as a status that is one row of this table ("fine"), and
/// read as an *answer* it is nothing at all, so the pass caches nothing
/// and gives up — and the deterministic queue hands that same input back
/// first next sweep, forever. So a body that won't parse is counted with
/// the give-ups too ([`stumbled`]): below the count the queue waits, as
/// it does for a door having a bad minute — a box garbling *everything*
/// must not have its whole corpus marked — and at the count that one
/// input earns a named [`kept_garbling`] refusal and the rest move (N5).
///
/// **Nothing here is ever final.** A refusal cools off for
/// [`judgment::REFUSAL_TTL_SECS`] and is asked again, because the model
/// behind these URLs is a knob: a household that swaps in something with
/// a bigger context window has every right to a fresh answer within the
/// hour. And the input is half the cache key, so a group whose members
/// changed is re-asked the moment it changes, cooling or not. The only
/// refusals that stand for good are the ones about the *bytes* at a cap
/// that cannot move — a thumb that outweighs the cap will outweigh it
/// forever ([`look::final_refusal`]), while a read past the byte lease's
/// cap is asked again when that cap rises.
enum Spend {
	/// It answered well: read the body.
	Read,
	/// It took the question and said no to *this* one — refuse this
	/// candidate by name, and carry on down the queue.
	Refuse,
	/// The door itself is unwell: stop, and let the whole queue wait for
	/// the next sweep.
	Unwell,
}

/// [`Spend`]'s table, as code.
fn spend_of(status: reqwest::StatusCode) -> Spend {
	use reqwest::StatusCode as S;
	match status {
		s if s.is_success() => Spend::Read,
		// "later", not "wrong"
		S::REQUEST_TIMEOUT | S::TOO_MANY_REQUESTS => Spend::Unwell,
		// the door, not what we handed it
		S::UNAUTHORIZED | S::FORBIDDEN | S::NOT_FOUND | S::PROXY_AUTHENTICATION_REQUIRED => {
			Spend::Unwell
		},
		s if s.is_client_error() => Spend::Refuse,
		_ => Spend::Unwell,
	}
}

/// The named refusal a 4xx earns, in words a person reading the filing
/// page can make sense of. The status rides along because "which 4xx"
/// is the one thing that tells a household whether to shrink the pile
/// or swap the model.
fn wont_take(who: &str, status: reqwest::StatusCode) -> String {
	format!("{who} wouldn't take this one ({status})")
}

/// …and the one an input earns by stumbling [`STUMBLES_MAX`] times on
/// its own. Same shape, different verb: nobody ever said this one was
/// wrong, it just never worked.
fn kept_failing(who: &str, status: reqwest::StatusCode) -> String {
	format!("{who} kept failing on this one ({status})")
}

/// …and the one an input earns by stumbling on a door that keeps
/// answering **well** and saying nothing: a 200 whose body was never a
/// reply. No status to name, because the status was fine — the answer
/// wasn't ([`Spend`], "the shape of an answer is part of it").
fn kept_garbling(who: &str) -> String {
	format!("{who} kept answering this one with nothing readable")
}

/// How many times an input may be given up on, on its own, before the
/// queue stops waiting for it.
///
/// **Three.** One is a door restarting mid-answer. Two is that and a
/// deploy. Three tries that all ended the same way, inside
/// [`STUMBLE_TTL_SECS`], is a pattern — and by then the head of the
/// queue has cost three whole passes, which is the rest of the corpus's
/// turn spent on one file.
const STUMBLES_MAX: u32 = 3;

/// How long one stumble is held against an input.
///
/// **A day.** Three failures in an afternoon is an input a door will
/// never take; three failures spread over a month is a door that had
/// three bad days, and holding the first against the third would cool
/// off a perfectly good file. Long enough that the judgments' own
/// patience — doubling to [`ROOM_MAX_SECS`] — still fits three tries
/// inside it.
const STUMBLE_TTL_SECS: u64 = 24 * 3600;

lazy_static! {
	/// Inputs given up on lately: cache key → how many times, and when
	/// the last one was. Small by construction — an entry leaves the moment its
	/// input answers or earns its refusal, so only what is part-way up the
	/// ladder is ever in here.
	///
	/// Runtime state, not a savefile row: the judgment cache is the box's
	/// record of *verdicts on content*, and a stumble is no verdict — a row
	/// there would show a person a refusal nobody has decided yet. Nothing
	/// is lost to a restart that matters, because the refusal this earns
	/// **is** cached: what a reboot forgets is a partial count, and the
	/// sweep re-earns it within three sweeps of coming back up.
	static ref STUMBLES: std::sync::Mutex<std::collections::HashMap<B3, (u32, u64)>> =
		Default::default();

	/// What the journal has already said about a refusal, this process
	/// ([`witness::Ledger`]): the queues are deterministic, so a content a
	/// door won't take is handed back at their head every sweep, and the
	/// point of naming it is a witness, never a flood.
	static ref SAID: std::sync::Mutex<witness::Ledger> = Default::default();
}

/// One more give-up on this input, and **true** once it has stumbled
/// [`STUMBLES_MAX`] times inside [`STUMBLE_TTL_SECS`] — the caller
/// refuses it by name ([`kept_failing`]) and carries on down the queue.
///
/// The count clears as it says so: the cooling refusal is what holds the
/// question back from here, and when that expires the input starts over
/// with a clean slate. Nothing is refused for good by this rule.
fn stumbled(key: &B3, now: u64) -> bool {
	let mut ledger = STUMBLES.mlock();
	// Whatever nobody has failed on in a day was a different bad day
	ledger.retain(|_, (_, when)| now.saturating_sub(*when) < STUMBLE_TTL_SECS);
	let entry = ledger.entry(*key).or_insert((0, now));
	entry.0 += 1;
	entry.1 = now;
	if entry.0 < STUMBLES_MAX {
		return false;
	}
	ledger.remove(key);
	true
}

/// The door handed back an answer for this input: whatever it owed, it
/// doesn't any more. Two bad passes with a good one between them are two
/// bad moments, not a file the box can't read.
fn steadied(key: &B3) { STUMBLES.mlock().remove(key); }

/// The most one model reply may weigh. A judgment is a paragraph and a
/// handful of parts; a transcript of a minute of speech is a few hundred
/// words; an embedding is a few thousand floats. Nothing honest here is
/// megabytes.
///
/// It needs saying out loud because `res.json()` and `res.text()` buffer
/// whatever the other end chooses to stream, bounded by nothing but
/// [`REQUEST_SECS`] — and the landlord clause means these URLs are a
/// household's own choice and may point anywhere. A door that answers
/// forever would otherwise take the box's memory with it.
pub const REPLY_BYTES_MAX: u64 = 4 * 1024 * 1024;

/// Why a body wasn't read whole.
enum BodyErr {
	/// It declared, or streamed, more than the caller will hold. That is
	/// a fact about the content, so it can be cached by name.
	TooBig,
	/// The stream broke part-way — nothing was learned.
	Broke(String),
}

/// The whole body, or why not — and **never more than `max` bytes held**.
///
/// Two gates, because a door can lie by omission: the declared
/// `Content-Length` is refused before a single byte is read, and the
/// stream itself is measured chunk by chunk for the doors that declare
/// nothing. Everything the pass reads off a socket comes through here.
async fn body_within(mut res: reqwest::Response, max: u64) -> Result<Vec<u8>, BodyErr> {
	if res.content_length().is_some_and(|len| len > max) {
		return Err(BodyErr::TooBig);
	}
	let mut out: Vec<u8> = Vec::new();
	loop {
		match res.chunk().await {
			Err(err) => return Err(BodyErr::Broke(why(&err))),
			Ok(None) => return Ok(out),
			Ok(Some(chunk)) => {
				if out.len() as u64 + chunk.len() as u64 > max {
					return Err(BodyErr::TooBig);
				}
				out.extend_from_slice(&chunk);
			},
		}
	}
}

/// [`body_within`], parsed as the JSON a model door promised. The size
/// cap is [`REPLY_BYTES_MAX`]; both failures read as one line.
async fn reply_within(res: reqwest::Response) -> Result<Value, String> {
	let body = body_within(res, REPLY_BYTES_MAX)
		.await
		.map_err(|err| match err {
			BodyErr::TooBig => {
				format!("the reply ran past the {REPLY_BYTES_MAX} bytes the box will hold")
			},
			BodyErr::Broke(why) => why,
		})?;
	serde_json::from_slice(&body).map_err(|err| err.to_string())
}

/// What an address said this pass, written through
/// [`knobs::record`] so the settings page can say *answered 3 min ago*
/// without any service growing a door that dials on request.
///
/// **Answering is not agreeing**: a 500 from a model that is *there* is an
/// answer, and only silence — a refused connection, a timeout — is not. A
/// silence is always written, because a pass that went well and then lost
/// the box should carry the losing; an answer is written once a pass,
/// since sixty-four looks are one address's word, not sixty-four rows.
struct Dial {
	knob: &'static str,
	answered: bool,
}

impl Dial {
	fn on(knob: &'static str) -> Self {
		Self {
			knob,
			answered: false,
		}
	}

	/// It said something — any status at all.
	fn answered(&mut self) {
		if !std::mem::replace(&mut self.answered, true) {
			knobs::record(self.knob, true, "");
		}
	}

	/// It said nothing, and this is the one line why.
	fn silent(&self, why: &str) { knobs::record(self.knob, false, why); }
}

/// Everything the pass needs from outside, so tests can point it at fake
/// upstreams without an environment.
#[derive(Clone, Default)]
pub struct PassEnv {
	/// The quick job's chat upstream — the row `models.quick` asks
	/// (`common::models::ask`), OpenAI-shaped, multimodal: the looks and the
	/// reads. Nothing bound means nobody, and the looks idle.
	pub chat: Option<String>,
	/// The judge row's box (`models.judge`): the judgments, the answer
	/// reader. The landlord clause lives here — a cloud URL is the
	/// household's own choice; lanli treats it as a URL and meters it
	/// visibly.
	pub upstream: Option<String>,
	/// The quick row's name — what to ask it by.
	pub small_model: String,
	/// The embedding row's name — the identity of the vectors this box
	/// writes, which is why it is the *name* and never the address: the
	/// sidecars and the offsets belong to the model, wherever it answers.
	pub embed_model: String,
	/// The embedding row's own address, where `/v1/embeddings` answers. A
	/// field of its own because the embedding job is its own row: it used to
	/// dial the big model's address with this name, which was one endpoint's
	/// spelling of another's job.
	pub embed_url: Option<String>,
	/// The judge row's name — what to ask it by.
	pub big_model: String,
	/// `kurji.judgments_per_task` — group judgments per sweep.
	pub judge_budget: u64,
	/// `kurji.looks_per_task` — looks and reads per sweep.
	pub look_budget: u64,
	/// The hearing row's door (`models.hear`), the whole URL —
	/// whisper.cpp's `/inference` or an OpenAI-shaped
	/// `/v1/audio/transcriptions`: the listens. Unset means no ears.
	pub hear: Option<String>,
	/// The hearing row's name — named in the form when the door wants one.
	pub hear_model: Option<String>,
	/// The hearing row's bearer token, when the door wants one.
	pub hear_key: Option<String>,
	/// `kurji.hearings_per_task` — listens per sweep.
	pub hear_budget: u64,
	/// `BLOB_MAX` (or `KURJI_BLOB_MAX`) — the lease's size cap, bytes. A tuning
	/// constant,
	/// not a setting: it stays on the environment.
	pub blob_max: u64,
	/// The folder lanli's vector sidecars live in — `<home>/cache/lanli`
	/// ([`lanli::vectors_dir`]). Derived bytes in the box's one cache, so
	/// nothing here derives a path out of another file's name.
	pub vectors: PathBuf,
	/// The **media record store** — kurji's own, handed in by the round
	/// (`derive::one_round`) so a derived artifact can be landed *as a
	/// version of its record* (the transcript keeps its words there, and
	/// [`embed_pass`] the record's f16 row). `None` where only the library
	/// is held (a unit test, a sleeve): the artifact waits, and the next
	/// round that has the store lands it.
	pub media: Option<LockedAtomic<crate::db::DB>>,
}

impl PassEnv {
	/// The settings this pass runs on, **read fresh every sweep**
	/// (`common::knobs`, mtime-cached at a second): a keeper who points a model
	/// somewhere else from a phone is heard on the next sweep, with nothing to
	/// restart. The paths around it — media's address, the savefile, the lease's
	/// cap — are plumbing and tuning, and stay where they were.
	///
	/// **Every job asks its own binding** (`common::models::ask`), and what it
	/// gets is what the keeper picked: a row, or nobody. `Asked::None` is the
	/// ordinary *no model, no problem* — that job idles. `Asked::Refused` is a
	/// binding the keeper mis-set, and it is **recorded under the binding's own
	/// name** so the settings page says why beside the dropdown that caused it,
	/// rather than idling in silence.
	pub fn from_env() -> Self {
		let asked = |knob: &'static str| match models::ask(knob) {
			models::Asked::Model(row) => Some(row),
			models::Asked::None => None,
			models::Asked::Refused(why) => {
				knobs::record(knob, false, &why);
				None
			},
		};
		Self::over(
			asked(models::JUDGE),
			asked(models::QUICK),
			asked(models::HEAR),
			asked(models::EMBED),
		)
	}

	/// [`PassEnv::from_env`]'s field map, given the four rows the box asks —
	/// the ask taken out, so the mapping is a thing a test can hand rows to
	/// rather than one that has to race the process's own `knobs.json`.
	fn over(
		judge: Option<models::Row>,
		quick: Option<models::Row>,
		hear: Option<models::Row>,
		embed: Option<models::Row>,
	) -> Self {
		// Empty is "nobody has said" for the hearing row's two, the same as an
		// address: the door's form simply leaves the field out.
		let said = |v: String| Some(v).filter(|v| !v.is_empty());
		Self {
			chat: quick.as_ref().map(|row| row.url.clone()),
			upstream: judge.as_ref().map(|row| row.url.clone()),
			small_model: quick.map(|row| row.name).unwrap_or_default(),
			embed_model: embed
				.as_ref()
				.map(|row| row.name.clone())
				.unwrap_or_default(),
			embed_url: embed.map(|row| row.url.clone()),
			big_model: judge.map(|row| row.name).unwrap_or_default(),
			judge_budget: knobs::count("kurji.judgments_per_task"),
			look_budget: knobs::count("kurji.looks_per_task"),
			hear: hear.as_ref().map(|row| row.url.clone()),
			hear_model: hear.as_ref().and_then(|row| said(row.name.clone())),
			hear_key: hear.as_ref().and_then(|row| said(row.key.clone())),
			hear_budget: knobs::count("kurji.hearings_per_task"),
			blob_max: crate::var("BLOB_MAX")
				.and_then(|v| v.parse().ok())
				.unwrap_or(DEFAULT_BLOB_MAX),
			vectors: lanli::vectors_dir(),
			media: None,
		}
	}
}

/// What the nudge door collected since the last pass: judge these first.
#[derive(Default, Debug)]
pub struct Nudges {
	/// Tree paths — their groups (and subtrees) go to the judgment's front.
	pub paths: Vec<String>,
	/// Content hashes — looked at and embedded first.
	pub b3s: Vec<B3>,
	//
	// A nudge only ever *reorders* spend, so what a pass cannot afford
	// goes back through `crate::derive::sweep::requeue_paths`/`requeue_b3s`
	// instead of being dropped — the queue empties into one pass, and
	// nothing used to put the unserved half back (R13).
}

impl Nudges {
	/// Does a nudged path reach this group — is it the path itself, or
	/// beneath it, or the parent of it?
	///
	/// Called once per candidate group per pass, and it used to allocate
	/// two `format!`s per nudged path per call to do a prefix test.
	fn covers(&self, group_id: &str) -> bool {
		self
			.paths
			.iter()
			.any(|p| under(group_id, p) || under(p, group_id))
	}

	/// The hashes as a set. `b3s` is a `Vec`, and the look and hear queues
	/// probe it from inside a sort comparator — O(n) per comparison, over
	/// a queue that can be the whole corpus.
	fn hashes(&self) -> std::collections::HashSet<B3> { self.b3s.iter().copied().collect() }
}

/// Is `path` `root` itself, or something beneath it? A prefix test that
/// stops at a directory boundary, so `a/bcd` is not beneath `a/b`.
fn under(path: &str, root: &str) -> bool {
	path == root
		|| (path.len() > root.len()
			&& path.starts_with(root)
			&& path.as_bytes()[root.len()] == b'/')
}

/// One whole pass: the looks and reads over unseen content, the
/// embeddings over unvectored text, the judgments over the groups, then
/// the cluster ladder. Answers (stats, facets moved) — the caller pings
/// the facet surface off its own flag. Nothing here writes anywhere but
/// this service's own cache: the librarian describes, it never files
/// (`docs/lanli.md`, seam 4).
pub async fn pass_once(
	env: &PassEnv,
	source: &dyn Media,
	client: &reqwest::Client,
	db: &LockedAtomic<DB>,
	nudges: &Nudges,
) -> (PassStats, bool) {
	let start = std::time::Instant::now();
	let mut stats = PassStats {
		judge_budget: env.judge_budget,
		look_budget: env.look_budget,
		hear_budget: env.hear_budget,
		..Default::default()
	};
	let mut moved = false;

	// Churn discipline's other half (`docs/kurji.md`): mark today's churn
	// before any candidate queue is built, so all three meaning passes see
	// the same fresh counts. Idempotent — an unchanged corpus costs one
	// fingerprint comparison per group and bumps nothing.
	write_db(db).mark_churn(get_secs());

	// One walk of every group's members for the whole pass: the look's
	// queue and the listen's both weigh churn by it, and both used to
	// build their own copy — a clone of every member hash and every group
	// id, twice (P14). Nothing between them moves a group's membership.
	let group_of = group_of_map(&read_db(db));
	let nudged = nudges.hashes();

	// The settle window: **one** reading of the environment for the whole
	// pass, handed to every gate that asks ([`settled`]'s own note).
	let settle = lanli::arrivals::settle_secs();

	if let Some(media_db) = env.media.clone() {
		let drawn = tokio::task::spawn_blocking(move || peaks_pass(&media_db))
			.await
			.unwrap_or_else(|err| {
				warn!("The waveforms didn't finish ({err}); the next pass draws them.");
				0
			});
		if drawn > 0 {
			log::info!("Drew {drawn} waveform(s) from the recordings' own bytes.");
		}
	}

	if let Some(chat) = &env.chat {
		moved |= look_pass(
			env, source, chat, client, db, &nudged, &group_of, settle, &mut stats,
		)
		.await;
	}
	if let Some(hear) = &env.hear {
		moved |= full_hear_pass(env, source, hear, client, db, &mut stats).await;
		moved |= hear_pass(
			env, source, hear, client, db, &nudged, &group_of, settle, &mut stats,
		)
		.await;
	}
	// The head of a text's own bytes: the box's own store, not a model's
	// — it has no business waiting behind whether a household box is
	// awake, which is where it used to sit
	{
		lease_pass(env, source, db, nudges, &mut stats).await;
	}
	// The embeddings, on **their own row's address**: the job a keeper binds
	// under Embedding, which used to ride the big model's wakefulness and
	// dial its address. Same reason the lease sits outside the judge's block —
	// one endpoint being busy or away says nothing about another. The patience
	// flag is read into a plain bool first: a read guard in the condition
	// would live through the await below and meet its own write lock.
	let embeddings_off = read_db(db).patience.no_embeddings;
	if let Some(embed) = &env.embed_url
		&& !embeddings_off
	{
		tier3_pass(env, embed, client, db, nudges, &mut stats).await;
	}
	if let Some(upstream) = &env.upstream {
		// The judge model answers one request at a time, and a person's own
		// question outranks the librarian's. Busy or away this pass means
		// the judgments wait for the next sweep — never the looks.
		let now = get_secs();
		let patience = read_db(db).patience;
		if env.judge_budget == 0 {
			// The cap is the household's word: zero means the box is never
			// touched — not even asked whether it's awake. What the cache
			// already holds still applies for free.
			moved |= judge_pass(env, upstream, client, db, nudges, settle, &mut stats).await;
		} else if now < patience.big_until {
			// The room was granted earlier ([`give_room`]); nobody asked
			// for it, the probe or a call simply failed to reach it.
			log::info!(
				"The big model is resting after a failure; the judgments wait another {}s.",
				patience.big_until - now
			);
		} else {
			match awake(client, upstream).await {
				Woke::Awake => {
					moved |=
						judge_pass(env, upstream, client, db, nudges, settle, &mut stats).await;
				},
				Woke::Asleep(heard) => {
					// What the probe actually heard, not just "busy": a
					// timeout, a refused connection, a name that does not
					// resolve. A status it *did* answer with is no silence
					// by policy ([`awake`]) — that answer travels on to the
					// call itself, and the judgments' own line names it.
					let room = give_room(db, now);
					log::info!(
						"The big model's wake-up probe heard nothing back ({heard}); the judgments wait {room}s."
					);
				},
			}
		}
	}
	// Rung 1 and the ladder again, last so they see this pass's own looks,
	// judgments and leases — the sweep already derived both over the facts
	// as they stood before any of it ([`derive_free`]). Off the async
	// runtime: both are plain CPU for as long as a big corpus takes, and a
	// worker that runs them inline holds the I/O driver — every door on
	// the box goes deaf until the folds land.
	let free = {
		let (env, db, mut stats) = (env.clone(), db.clone(), stats);
		tokio::task::spawn_blocking(move || {
			embed_pass(&env, &db, &mut stats);
			// **One recluster per cycle** (D7). The sweep's own tail
			// ([`derive_free`]) folded these very facts a moment ago, and
			// nothing between there and here moves what the ladder reads: a
			// pass adopts captions and judgments, and the folds are made of
			// kind, name, size, phash and owners. So unless something was
			// appended to a sidecar since — which [`ladder_choice`]'s reach
			// sees — the whole-corpus ladder would recompute the answer the
			// box is already holding. A restart has no provenance at all and
			// always folds; a caller that swapped facts without a sweep gets
			// the fold on the next one.
			let moved = if ladder_stale(&env, &db) {
				recluster(&env, &db, &mut stats)
			} else {
				stats.clusters = read_db(&db).clusters_len() as u64;
				false
			};
			// The tail's own housekeeping — nothing is ever pruned
			// otherwise, and both of these are plain CPU and plain file
			// I/O, which is why they ride in here beside the free rungs
			// rather than on the async runtime (R7).
			let tidied = tidy_the_files(&env, &db);
			(stats, moved || tidied)
		})
		.await
	};
	match free {
		Ok((free_stats, free_moved)) => {
			stats = free_stats;
			moved |= free_moved;
		},
		Err(err) => {
			warn!("The free rungs didn't finish ({err}); the next pass re-derives them.")
		},
	}

	stats.ms = start.elapsed().as_millis() as u64;
	stats.when = get_secs();
	// The pass's own account, in one line — the counters above were a row
	// in `status` and five `log_node` meters, and the journal said nothing
	// at all. `None` when nothing moved: a pass that spent nothing has
	// nothing to report.
	if let Some(line) = witness::pass_line(&stats, moved) {
		log::info!("{line}");
	}
	{
		let mut db = write_db(db);
		db.last_pass = Some(stats);
		// The pass's own tables — the re-judgment memory, the lease
		// answers, the vector offsets — are the box's, never facts. One
		// swap of each, in one write, so a restart doesn't re-pay for
		// what this pass already knows.
		db.persist_local();
	}
	(stats, moved)
}

/// The free half of the pass, run with the facts rather than behind them:
/// rung 1's built-in embedding and the near-dup ladder. Answers what it
/// embedded and whether the folds moved.
///
/// Neither spends anything a household can run out of — no model, no
/// network, no budget — and the shelves render over both: `dups/` *is*
/// the ladder's answer, and a cluster folds to one row in `by-date/`
/// (`docs/lanli.md`, "Shelves"). Shelves are promised idempotent — "a
/// pure function of the datasets" — and "regenerable and proven so:
/// dropping the savefile and re-sweeping rebuilds identical shelves". A
/// sweep that published its count before deriving the folds breaks both:
/// it answers this round's facts with last round's folds for as long as
/// the pass's model calls take, and since clusters never ride the
/// savefile, a box that just restarted answers every burst frame
/// unfolded until a whole pass — leases, looks, transcripts, judgments —
/// has finished.
///
/// `settled` is the sweep's own diff saying no fact changed. A settled
/// sweep that also embedded nothing skips the ladder — but **only** when
/// the standing folds were derived, this boot, from the very same model,
/// threshold and sidecar reach ([`ladder_choice`]): the ladder is a pure
/// function of those and the facts, so re-running it would recompute the
/// answer it already holds. A restart never skips — clusters don't ride
/// the savefile, and `DB::clusters_from` is forgotten with them.
pub fn derive_free(env: &PassEnv, db: &LockedAtomic<DB>, settled: bool) -> (u64, bool) {
	let mut stats = PassStats::default();
	embed_pass(env, db, &mut stats);
	if settled && stats.vectored == 0 && !ladder_stale(env, db) {
		return (0, false);
	}
	let moved = recluster(env, db, &mut stats);
	(stats.vectored, moved)
}

// ── the judgment ──────────────────────────────────────────────────────────

/// One candidate for the big model, snapshotted under the lock.
struct Candidate {
	group: Group,
	input: String,
	/// The listing's rows in order ([`judge::listed`]) — what a reply's
	/// row spans resolve against. Snapshotted beside `input` under the
	/// same guard, so the listing the reply answers is the one it was
	/// asked on.
	listed: Vec<judge::Listed>,
	key: B3,
	/// The group already stood on a good answer when the rule re-asked
	/// it — the queue's own tie-break, not a cache state.
	standing: bool,
	nudged: bool,
	/// What the group looked like when it was queued — what the rule
	/// compared against, and what the `Judged` row remembers.
	marks: judge::Marks,
	/// Today's churn (`DB::churn_of`) — a churny group sorts toward the
	/// back of the queue, never the budget's front (`docs/kurji.md`,
	/// "churn queues last").
	churn: u64,
}

/// Judge the groups: cache first, the rule for what stands, budget for
/// the rest, labels out as facets. Never sits on the DB lock across a
/// call.
///
/// **Parents before children**, and the queue is partitioned rather than
/// merely tie-broken on it: nudged first, and then, *within each half*,
/// shallowest first. Sorting on churn before depth put a busy parent
/// behind its own quiet children, and a `shelf: system` that lands after
/// the children were already spent has saved nothing — the whole point of
/// [`lanli::db::LeftPlaces`] is that a covered subtree is never separately
/// described, and it can only cover what has not been asked yet.
///
/// What depth-first does **not** buy is the parent's *words* reaching the
/// child this pass. The child's `canonical_input` is snapshotted under one
/// read guard before any call goes out, so the `parent:` line it carries
/// is last pass's answer, always. That is cross-pass by construction and
/// it is fine: a description settles in two rounds instead of one, and the
/// cache makes the second round free unless the parent's word actually
/// changed the child's input. The thing that *does* land this very pass is
/// the `system` cover.
async fn judge_pass(
	env: &PassEnv,
	upstream: &str,
	client: &reqwest::Client,
	db: &LockedAtomic<DB>,
	nudges: &Nudges,
	settle: u64,
	stats: &mut PassStats,
) -> bool {
	let now = get_secs();
	let (mut queue, mut left) = {
		let db = read_db(db);
		let left = db.left_places();
		let mut queue: Vec<Candidate> = Vec::new();
		for g in db.groups().values() {
			if g.members.is_empty() || left.beneath(&g.id) {
				continue;
			}
			// Dated pictures file by date with no call; a group with
			// nothing else in it is never a question
			let wants = g
				.members
				.iter()
				.any(|b3| db.get(b3).is_some_and(judge::wants_judgment));
			if !wants {
				continue;
			}
			// Watch discipline (`docs/kurji.md`): a directory whose own
			// members are still landing (a running build's output, a live
			// copy) waits — the big model's ~20s call is exactly the spend
			// the settle window exists to protect. A group with no young
			// member judges on schedule, same as always.
			let settled_group = g
				.members
				.iter()
				.all(|b3| db.get(b3).is_some_and(|f| settled(f, now, settle)));
			if !settled_group {
				continue;
			}
			// **The cheap half first.** The rule answers off the marks
			// alone, and in a settled corpus it says "still covered" for
			// almost every group — so building `canonical_input` before
			// asking it meant a subtree walk, a told/answers/profile scan,
			// a member table and a blake3 over tens of kilobytes per group,
			// every pass, under this one read guard, thrown away a line
			// later. Even at `judge_budget == 0` (P3).
			let marks = judge::Marks::of(&db, g);
			let nudged = nudges.covers(&g.id);
			let churn = db.churn_of(&g.id);
			// The rule: what it was judged on last time still covers it,
			// unless something the rule watches moved — or a person is
			// looking at it right now (the nudge), in which case the group
			// is re-read as it stands, and the cache says what that costs
			if !nudged && let Some(then) = db.judged().get(&g.id) {
				let standing = then
					.answered()
					.and_then(|key| db.answer(models::JUDGE, &key))
					.filter(|j| j.refused().is_none());
				if standing.is_some() && then.current() && !judge::wants_rejudge(then, &marks) {
					stats.judge_hits += 1;
					continue;
				}
				// A refusal on this group, still cooling off — and only one
				// this build wrote, under the model now in force. It rides
				// beside the standing key rather than in place of it (C3), so
				// only the *asking* waits — the description a person can
				// already see is untouched.
				if then.current()
					&& judge::refusal_cooling(then, now, |k| db.answer(models::JUDGE, k))
				{
					continue;
				}
			}
			// Past the rule: this group is a real question, so it is worth
			// composing the words that ask it.
			let parent = g
				.parent
				.as_deref()
				.and_then(|p| db.groups().get(p))
				.and_then(|p| db.group_judgment(p));
			let input = judge::canonical_input(&db, g, parent);
			let key = judge::input_hash(&input);
			match db.answer(models::JUDGE, &key) {
				Some(j) if j.refused().is_none() => {
					// The same input, described before (another machine, a
					// re-derive): borrow it, and remember what it covers.
					stats.judge_hits += 1;
					queue.push(Candidate {
						group: g.clone(),
						input,
						listed: judge::listed(&db, g),
						key,
						standing: false,
						nudged,
						marks,
						churn,
					});
					continue;
				},
				Some(j) if now.saturating_sub(j.when) < judgment::REFUSAL_TTL_SECS => {
					continue;
				},
				_ => {},
			}
			let standing = db.group_judgment(g).is_some();
			queue.push(Candidate {
				group: g.clone(),
				input,
				listed: judge::listed(&db, g),
				key,
				standing,
				nudged,
				marks,
				churn,
			});
		}
		(queue, left)
	};
	// Two partitions — what a person is looking at, then everything else
	// — and **depth decides inside each of them**, so a parent is always
	// asked before its own children and a `system` cover can still spare
	// the subtree beneath it (C7). Only then the doctrine's own
	// tie-breaks: the quiet over the churny (`docs/kurji.md`, "churn
	// queues last" — a busy directory goes to the back of the budget,
	// never the front of it), a pile that already has an answer (the
	// person sees continuity while the fresh one lands), then the biggest
	// drops and directories, newest first.
	queue.sort_by(|a, b| {
		b.nudged
			.cmp(&a.nudged)
			.then(a.group.depth.cmp(&b.group.depth))
			.then(a.churn.cmp(&b.churn))
			.then(b.standing.cmp(&a.standing))
			.then(b.group.total_files.cmp(&a.group.total_files))
			.then(b.group.created.cmp(&a.group.created))
			.then(a.group.id.cmp(&b.group.id))
	});

	let mut landed = false;
	let mut upstream_down = false;
	// The judgments ride the binding the page draws them under
	// ([`models::JUDGE`]) — the same name `awake`'s probe reports under.
	let mut dial = Dial::on(models::JUDGE);
	// Nudged paths this pass couldn't afford — handed back to the queue
	// at the tail rather than dropped, which is what "stays nudged for
	// the next" always claimed and never did (R13).
	let mut unserved: Vec<String> = Vec::new();
	// One group the big model took and said no to, by name: remembered
	// under this group's own key so the TTL — not every pass — decides
	// when to ask again, and `judged` written so the rule owns the retry.
	// The queue then carries on: a question a door won't take is about
	// *that question*, and the next group deserves its turn ([`Spend`]).
	let refuse_group = |c: &Candidate, reason: &str, now: u64, stats: &mut PassStats| {
		stats.judge_refusals += 1;
		let mut db = write_db(db);
		db.remember(c.key, judgment::refusal(&env.big_model, reason, now));
		// Whatever the person can already see stays on screen: `key` keeps
		// naming the standing description and the refusal rides in its own
		// fields (C3). Only when this group has never had a good answer
		// does its own input key stand in.
		let standing = db
			.judged()
			.get(&c.group.id)
			.filter(|then| then.current())
			.and_then(|then| then.answered())
			.filter(|key| {
				db.answer(models::JUDGE, key)
					.is_some_and(|j| j.refused().is_none())
			});
		let row = c
			.marks
			.refused(standing.as_ref().unwrap_or(&c.key), &c.key, now);
		db.judged_mut().insert(c.group.id.clone(), row);
	};
	for c in queue {
		if left.beneath(&c.group.id) {
			continue; // a leave landed above it this very pass
		}
		let now = get_secs();
		let cached = { read_db(db).answer(models::JUDGE, &c.key).cloned() };
		let judgment = match cached {
			Some(j) if j.refused().is_none() => Some(j),
			_ => {
				if upstream_down || stats.judge_calls >= env.judge_budget {
					// Budget spent (or the model away): the rest waits for
					// the next sweep — cache hits still applied for free.
					// A nudge this pass couldn't
					// afford goes back on the queue rather than being dropped
					// on the floor, which is what "stays nudged for the next"
					// always claimed and never did (R13).
					if c.nudged {
						unserved.push(c.group.id.clone());
					}
					None
				} else {
					stats.judge_calls += 1;
					let url = format!("{}/v1/chat/completions", upstream.trim_end_matches('/'));
					let reply = ask_chat_heard(
						client,
						upstream,
						&judge::request_body(&env.big_model, &c.input),
					)
					.await;
					// The address's last word, for the settings page. A 500 is
					// still a word; only a silence isn't.
					match &reply {
						Ok(_) => dial.answered(),
						Err(err) if err.answered() => dial.answered(),
						Err(err) => dial.silent(&err.why()),
					}
					match reply {
						Err(err) => match stall_of(&err, &c.key, now, "the big model") {
							// A household box answers 400 to a pile that
							// overflows its context window — and a queue that
							// aborts on it hands it back first every sweep, so
							// the one group that can never be judged is the one
							// that poisons every judgment behind it (R1)
							Stall::Refuse(reason) => {
								warn!("{url}: {reason}; the next one is asked.");
								refuse_group(&c, &reason, now, stats);
								continue;
							},
							Stall::Wait(why) => {
								// The same stall wearing a 5xx, or a 200 whose
								// body was never a reply ([`Spend`], N5): the
								// queue hands this very pile back first every
								// sweep after. The door's own failures earn it
								// room, doubling; a body it answered and we
								// couldn't read doesn't — the address is plainly
								// awake.
								if matches!(err, ChatErr::Body(_)) {
									warn!("{url}: {why}; the judgments wait.");
								} else {
									let room = give_room(db, get_secs());
									warn!("{why} — the judgments wait {room}s.");
								}
								upstream_down = true;
								None
							},
						},
						Ok(reply) => {
							room_taken(db);
							steadied(&c.key);
							let content = answer_text(&reply);
							let tokens = reply["usage"]["total_tokens"].as_u64().unwrap_or(0);
							let judged = content
								.ok_or("the reply had no content".to_string())
								.and_then(|text| judge::parse_reply(&text, &c.listed));
							match judged {
								Ok(out) => {
									let j = judge::judgment_of(&env.big_model, &out, tokens, now);
									write_db(db).remember(c.key, j.clone());
									landed = true;
									Some(j)
								},
								Err(reason) => {
									// A reply that won't parse is the same shape
									// as a door that won't take the question:
									// named, cached, and the rule owns when it
									// is asked again
									refuse_group(&c, &reason, now, stats);
									None
								},
							}
						},
					}
				}
			},
		};
		let Some(judgment) = judgment else { continue };
		write_db(db)
			.judged_mut()
			.insert(c.group.id.clone(), c.marks.judged(&c.key, now));
		if judgment.shelf() == Some(Shelf::System) {
			left.insert(&c.group.id);
		}
	}

	// Labels and events out, from every judgment that stands — none inside
	// a left place
	crate::derive::sweep::requeue_paths(unserved);
	let (labels, events) = { render_labels(&read_db(db)) };
	// One swap and one index rebuild for both maps: landing them one after
	// the other built a whole index in between that nobody ever read, under
	// the write guard every door on the box waits behind (P4).
	write_db(db).set_labels_events(labels, events) || landed
}

pub fn answer_text(reply: &Value) -> Option<String> {
	let message = &reply["choices"][0]["message"];
	let arguments = &message["tool_calls"][0]["function"]["arguments"];
	if let Some(text) = arguments.as_str() {
		return Some(text.to_string());
	}
	if arguments.is_object() {
		return Some(arguments.to_string());
	}
	message["content"].as_str().map(str::to_string)
}

/// Why one chat call came back with nothing usable — the two
/// distinctions a plain error string loses: whether the address said
/// anything at all (what [`Dial`] is about) and, when it did, *what* it
/// said, which is the only input [`spend_of`] has.
pub(crate) enum ChatErr {
	/// Nothing spoke: a refused connection, a timeout. One line why.
	Silence(String),
	/// It spoke, and this is its word on this request.
	Status(String, reqwest::StatusCode),
	/// It answered well and the body wasn't a reply at all.
	Body(String),
}

impl ChatErr {
	/// Did the address say anything at all? A 500 is a word; a refused
	/// connection isn't.
	pub(crate) fn answered(&self) -> bool { !matches!(self, Self::Silence(_)) }

	/// One line for the settings page.
	pub(crate) fn why(&self) -> String {
		match self {
			Self::Silence(why) | Self::Body(why) => why.clone(),
			Self::Status(url, status) => format!("{url}: {status}"),
		}
	}
}

/// One chat call, with why it failed kept whole — see [`ChatErr`].
pub(crate) async fn ask_chat_heard(
	client: &reqwest::Client,
	base: &str,
	body: &Value,
) -> Result<Value, ChatErr> {
	let url = format!("{}/v1/chat/completions", base.trim_end_matches('/'));
	let res = client
		.post(&url)
		.json(body)
		.send()
		.await
		.map_err(|err| ChatErr::Silence(why(&err)))?;
	if !res.status().is_success() {
		return Err(ChatErr::Status(url, res.status()));
	}
	reply_within(res).await.map_err(ChatErr::Body)
}

/// The same call with only the reason kept — what the `/when` reader
/// wants, since its address is the big model as often as the small one.
pub(crate) async fn ask_chat(
	client: &reqwest::Client,
	base: &str,
	body: &Value,
) -> Result<Value, String> {
	ask_chat_heard(client, base, body)
		.await
		.map_err(|err| err.why())
}

// ── the budgeted spend loops ────────────────────────────────────────────

/// What the cache says about one candidate, before any spending.
enum Cached {
	/// Nothing cached, or a refusal that has cooled: ask it.
	Ask,
	/// A good answer stands under its key: count it a hit and skip, free.
	Hit,
	/// A refusal still holds it: skip, free.
	Held,
}

/// What one candidate's ask came back with, before [`spend_pass`]'s
/// shared policy reads it — every kind's fetch and every door's word
/// funnels here.
enum Asked<R> {
	/// The door answered: this is the kind's own reading of the reply, for
	/// [`SpendKind::land`] to parse.
	Reply(R),
	/// Nothing more to say about this candidate: a named refusal the kind
	/// wrote itself ([`hear::REPLY_TOO_BIG`], [`look::TOO_BIG`]…), or a
	/// fetch the next sweep will retry. Either way the queue carries on.
	Pass,
	/// The address spoke, and this is why it gave nothing usable
	/// ([`ChatErr`]) — [`stall_of`] decides whether that is about this
	/// candidate or about the door.
	Failed(ChatErr),
	/// The door spoke and its answer broke off; the kind warned already.
	/// The dial keeps the answer the door gave.
	Broke,
}

/// What a failed call is about, once the shared policy has read it: this
/// candidate (a named refusal, and the queue carries on) or the door (the
/// whole queue waits). What waiting *means* is each caller's — the look
/// and the listen break, the judgments give the model room
/// ([`give_room`]).
enum Stall {
	/// Refuse this candidate by name — [`wont_take`] for a 4xx,
	/// [`kept_failing`]/[`kept_garbling`] once it has stumbled
	/// [`STUMBLES_MAX`] times — and carry on down the queue.
	Refuse(String),
	/// The failure is the door's, not this candidate's: wait, and this is
	/// one line why ([`ChatErr::why`]).
	Wait(String),
}

/// [`Stall`]'s table, shared by every kind that spends on a model: a
/// status the table calls `Refuse` is about *this* candidate and earns its
/// name; anything else is the door until the same candidate has stumbled
/// [`STUMBLES_MAX`] times — the same stall wearing a 5xx, or a 200 nobody
/// could read (N5). One table, so the three kinds can't drift apart.
fn stall_of(err: &ChatErr, key: &B3, now: u64, who: &str) -> Stall {
	match err {
		ChatErr::Status(_, status) if matches!(spend_of(*status), Spend::Refuse) => {
			Stall::Refuse(wont_take(who, *status))
		},
		ChatErr::Status(_, status) => {
			if stumbled(key, now) {
				Stall::Refuse(kept_failing(who, *status))
			} else {
				Stall::Wait(err.why())
			}
		},
		ChatErr::Body(_) => {
			if stumbled(key, now) {
				Stall::Refuse(kept_garbling(who))
			} else {
				Stall::Wait(err.why())
			}
		},
		ChatErr::Silence(_) => Stall::Wait(err.why()),
	}
}

/// The per-candidate bookkeeping the shared loop and each kind's own fetch
/// both keep: one more call, one more refusal, the pass's byte counters —
/// against this candidate's key, in this kind's column of the table.
struct Meter<'a> {
	db: &'a LockedAtomic<DB>,
	stats: &'a mut PassStats,
	/// The candidate itself — the content hash `read_db`'s facts and
	/// `look_candidates` are keyed on, which is what an operator can act
	/// on — beside the cache key the refusal rides under.
	b3: &'a B3,
	key: &'a B3,
	model: &'a str,
	/// How this kind's refusals are named ([`SpendKind::WHO`]).
	who: &'static str,
	/// The kind's own cooldown rule ([`SpendKind::cooldown`]).
	cooldown: fn(&str) -> Option<u64>,
	now: u64,
	called: fn(&mut PassStats),
	refused: fn(&mut PassStats),
}

impl Meter<'_> {
	/// The model's door is being asked: one more call on the table —
	/// counted here, before the send, so a silence is still a call.
	fn call(&mut self) { (self.called)(self.stats); }

	/// This candidate is refused by name: one more refusal on the table,
	/// and one row under its key — what [`SpendKind::cached`] reads to
	/// hold it back until the reason's own rule lets go.
	///
	/// The row is the record; the line is beside it, and the line is what
	/// did not exist before ([`witness`]). The first refusal of a
	/// (candidate, reason) pair in this process is a *cooling* one and
	/// says so at `info`; the same pair refused again can only mean the
	/// code's own cooldown lapsed and the queue asked once more, which is
	/// the loop, and it warns. A pair already on the record stays quiet,
	/// so a content the door will not take is one line and not one a
	/// sweep.
	fn say(&mut self, reason: &str) {
		(self.refused)(self.stats);
		let word = SAID
			.mlock()
			.word(self.b3, reason, (self.cooldown)(reason), self.now);
		match word {
			witness::Word::Cooling => log::info!(
				"{}",
				witness::refusal_line(self.who, self.b3, reason, false)
			),
			witness::Word::AskedAgain => {
				warn!("{}", witness::refusal_line(self.who, self.b3, reason, true))
			},
			witness::Word::Quiet => {},
		}
		write_db(self.db)
			.remember(*self.key, judgment::refusal(self.model, reason, self.now));
	}

	/// The pass's own table, for a kind's byte counters.
	fn stats(&mut self) -> &mut PassStats { self.stats }
}

/// The queue every spend loop shares: this kind's candidates, only what
/// has settled, nudged first and then the quiet over the churny
/// (`docs/kurji.md`, "churn queues last") — a build's own output never
/// beats a quiet photo to the model's budget. Stable, so the candidates'
/// own order still breaks every tie.
fn spend_queue(
	db: &DB,
	now0: u64,
	settle: u64,
	candidates: Vec<B3>,
	group_of: &std::collections::HashMap<B3, String>,
	nudged: &std::collections::HashSet<B3>,
) -> Vec<B3> {
	let mut queue: Vec<(B3, u64)> = candidates
		.into_iter()
		.filter(|b3| db.get(b3).is_some_and(|f| settled(f, now0, settle)))
		.map(|b3| {
			let churn = group_of.get(&b3).map_or(0, |g| db.churn_of(g));
			(b3, churn)
		})
		.collect();
	queue.sort_by(|a, b| {
		nudged
			.contains(&b.0)
			.cmp(&nudged.contains(&a.0))
			.then(a.1.cmp(&b.1))
	});
	queue.into_iter().map(|(b3, _)| b3).collect()
}

/// One kind of budgeted spend — the look's captions, the listen's words —
/// as the shared loop ([`spend_pass`]) sees it. Everything a kind does
/// differently is a method here: where its candidates come from, how one
/// is keyed, which cached refusals stand, and how a candidate becomes a
/// call. What the loop does with a refusal, a stumble and a spent budget
/// is the same for all of them, and lives there.
trait SpendKind {
	/// The dial's knob: which address this kind spends ([`Dial::on`]).
	const KNOB: &'static str;
	/// How refusals and warnings name this kind's address ([`wont_take`]):
	/// "the quick model", "the transcriber".
	const WHO: &'static str;
	/// The model name the cache remembers this kind's answers under — the
	/// knob a household points somewhere else, not the label the sentences
	/// use.
	fn model(env: &PassEnv) -> String;
	/// The per-sweep cap on this kind's calls.
	fn budget(env: &PassEnv) -> u64;
	/// One more call, hit or refusal on the pass's own table.
	fn called(stats: &mut PassStats);
	fn hit(stats: &mut PassStats);
	fn refused(stats: &mut PassStats);
	/// The calls already made this pass (the budget check).
	fn calls(stats: &PassStats) -> u64;
	/// The candidates, in queue order.
	fn candidates(db: &DB) -> Vec<B3>;
	/// What a request reads off a fact, snapshotted beside its key under
	/// one read guard: the look's needs the kind and the words the listen
	/// heard; the listen's needs nothing.
	type Snapshot;
	/// One kind's reading of a reply it got.
	type Reply;
	/// The cache key and that snapshot.
	fn snapshot(db: &DB, b3: &B3) -> (B3, Self::Snapshot);
	/// What the cache says about this candidate: already answered (a
	/// hit), held by a refusal that still stands, or a question to ask.
	/// The kind's own refusal rules live here ([`look::final_refusal`]'s
	/// cap at today's lease, `NO_PICTURE`'s own TTL).
	fn cached(env: &PassEnv, db: &DB, b3: &B3, key: &B3, now: u64) -> Cached;
	/// How long the rule above holds a refusal of this reason back before
	/// asking again, or `None` when it never will ([`look::final_refusal`],
	/// [`hear::final_refusal`]). [`Self::cached`] reads it while a row
	/// stands; the journal reads it ([`witness`]) to tell a refusal that
	/// cools from one that comes back.
	fn cooldown(reason: &str) -> Option<u64>;
	/// Does this candidate need kurji's door at all, or does the fact
	/// already carry the words (the look's heard sound)?
	fn fetches(snapshot: &Self::Snapshot) -> bool;
	/// Fetch what the question needs, build it, and put it to this kind's
	/// door — its own URL, its own cap, its own reading of the reply. The
	/// fetch half's refusals are the kind's ([`Meter::say`]); the model's
	/// failures come back as [`Asked::Failed`] for the shared policy.
	#[allow(clippy::too_many_arguments)]
	async fn ask(
		env: &PassEnv,
		source: &dyn Media,
		base: &str,
		client: &reqwest::Client,
		db: &LockedAtomic<DB>,
		b3: &B3,
		snapshot: &Self::Snapshot,
		meter: &mut Meter<'_>,
	) -> Asked<Self::Reply>;
	/// The kind's own reading of a reply: parse it into a judgment, or say
	/// why it wasn't one ([`look::parse_reply`], [`hear::parse_reply`]).
	/// It sees the snapshot it asked from, because what a reply may *answer
	/// with* depends on what was read: a track's read has no `text`
	/// ([`look::no_readable_text`]).
	/// An `Err` is refused by name like any other.
	fn land(
		model: &str,
		reply: &Self::Reply,
		snapshot: &Self::Snapshot,
		now: u64,
	) -> Result<Judgment, String>;
	/// **The artifact a landed judgment keeps.** The listen's is the
	/// transcript, a version of its recording (`docs/lanli_plan.md` §3):
	/// the row keeps the head, this writes the words beside it — canonical
	/// VTT and its plain-text projection. It gets the reply it was landed
	/// from, because the cues are not in the bounded head. It is handed the
	/// **handle**, not a read guard: the module's rule is that no DB lock
	/// lives across file I/O or a spine write, and landing an artifact is
	/// both. Default: nothing — a look has no artifact of its own.
	fn keep(
		_env: &PassEnv,
		_db: &LockedAtomic<DB>,
		_b3: &B3,
		_judgment: &Judgment,
		_reply: &Self::Reply,
	) {
	}
}

/// The loop every budgeted spend runs: candidates in queue order, the
/// cache first (free), the budget next, then the kind's own fetch and its
/// door. A refusal is named and the queue carries on; a stall waits for
/// the next sweep; what landed shows at the tail. One loop, so the look
/// and the listen can't drift apart on what a 4xx, a stumble or a spent
/// budget means ([`Spend`]).
///
/// Never sits on the DB lock across a call.
#[allow(clippy::too_many_arguments)]
async fn spend_pass<K: SpendKind>(
	env: &PassEnv,
	source: &dyn Media,
	base: &str,
	client: &reqwest::Client,
	db: &LockedAtomic<DB>,
	nudged: &std::collections::HashSet<B3>,
	group_of: &std::collections::HashMap<B3, String>,
	settle: u64,
	stats: &mut PassStats,
) -> bool {
	let now0 = get_secs();
	let queue = {
		let db = read_db(db);
		spend_queue(&db, now0, settle, K::candidates(&db), group_of, nudged)
	};
	let mut landed = false;
	let mut dial = Dial::on(K::KNOB);
	// Refusal-producing fetches are spend too ([`FETCH_BUDGET_FACTOR`])
	let fetch_budget = K::budget(env).saturating_mul(FETCH_BUDGET_FACTOR);
	let mut fetches = 0u64;
	// What a person asked for and this pass couldn't afford (R13)
	let mut unserved: Vec<B3> = Vec::new();
	let model = K::model(env);

	for b3 in queue {
		let (key, snapshot) = {
			let db = read_db(db);
			K::snapshot(&db, &b3)
		};
		let now = get_secs();
		let res = {
			let db = read_db(db);
			K::cached(env, &db, &b3, &key, now)
		};
		match res {
			Cached::Hit => {
				K::hit(stats);
				continue;
			},
			Cached::Held => continue,
			Cached::Ask => {},
		}
		if K::calls(stats) >= K::budget(env) {
			// Budget spent: the rest waits for the next sweep — and what a
			// person asked for goes back on the nudge queue (R13)
			if nudged.contains(&b3) {
				unserved.push(b3);
			}
			continue;
		}
		let mut meter = Meter {
			db,
			stats,
			b3: &b3,
			key: &key,
			model: &model,
			who: K::WHO,
			cooldown: K::cooldown,
			now,
			called: K::called,
			refused: K::refused,
		};
		if K::fetches(&snapshot) {
			if fetches >= fetch_budget {
				if nudged.contains(&b3) {
					unserved.push(b3);
				}
				break; // the rest keep their place for the next sweep
			}
			fetches += 1;
		}
		match K::ask(env, source, base, client, db, &b3, &snapshot, &mut meter).await {
			Asked::Pass => continue,
			Asked::Broke => {
				// The door spoke and its answer broke off, below the cap
				// that would have named it: what landed already still lands.
				dial.answered();
				break;
			},
			Asked::Reply(reply) => {
				dial.answered();
				steadied(&key);
				match K::land(&model, &reply, &snapshot, now) {
					Ok(judgment) => {
						write_db(db).remember(key, judgment.clone());
						K::keep(env, db, &b3, &judgment, &reply);
						landed = true;
					},
					Err(reason) => meter.say(&reason),
				}
			},
			Asked::Failed(err) => {
				// It spoke and refused, or it never spoke: the page shows
				// the difference, so record it before we give up on this
				// sweep.
				if err.answered() {
					dial.answered();
				} else {
					dial.silent(&err.why());
				}
				match stall_of(&err, &key, now, K::WHO) {
					Stall::Refuse(reason) => {
						// A named refusal on this content, and the queue
						// carries on: it is deterministic, so without this
						// a door that 4xxes one input leads it forever (R2).
						// `say` is the one voice for it now, named once for
						// the pair and never once a sweep ([`witness`]).
						meter.say(&reason);
						continue;
					},
					Stall::Wait(why) => {
						warn!("Couldn't reach {} ({why}); the rest waits.", K::WHO);
						break; // what landed already still lands, below
					},
				}
			},
		}
	}
	crate::derive::sweep::requeue_b3s(unserved);
	// What landed shows now, not next sweep — including the ones that
	// landed before the model or the byte door went quiet mid-pass. Every
	// giving up above `break`s here rather than returning, because what a
	// person could be reading has nothing to do with whichever call came
	// after it (R18).
	landed && write_db(db).adopt_looks()
}

// ── the look ────────────────────────────────────────────────────────────

/// The look's own half of [`SpendKind`]: unseen content to the small
/// model — kurji's JPEG thumb for anything with a picture, the head of
/// the bytes for a text, the words the listen heard for sound. A thumb
/// the door won't give (415) stands as a refusal for a day, one that
/// won't fit ([`look::THUMB_BYTES_MAX`]) forever; a thumb not there yet
/// (404), the wrong type, or a reply that isn't the shape cools off and
/// is asked again.
struct LookSpend;

/// What a look's own request reads off a fact, snapshotted beside its key
/// under one read guard: the kind, and the words the listen heard — which
/// for a track is also the read's input and so half of its key
/// ([`look::key_of`]).
#[derive(Default)]
struct LookFact {
	kind: String,
	name: String,
	tagged: String,
	heard: String,
}

/// One look's chat call as the shared loop reads it: the reply, or why
/// there wasn't one ([`ChatErr`] → [`Asked::Failed`]). The call counts
/// before the address is asked ([`Meter::call`]), so a silence is still a
/// call.
async fn chat_asked(
	client: &reqwest::Client,
	chat: &str,
	body: &Value,
	meter: &mut Meter<'_>,
) -> Asked<Value> {
	meter.call();
	match ask_chat_heard(client, chat, body).await {
		Ok(reply) => Asked::Reply(reply),
		Err(err) => Asked::Failed(err),
	}
}

impl SpendKind for LookSpend {
	type Snapshot = LookFact;
	type Reply = Value;
	const KNOB: &'static str = models::QUICK;
	const WHO: &'static str = "the quick model";

	fn model(env: &PassEnv) -> String { env.small_model.clone() }
	fn budget(env: &PassEnv) -> u64 { env.look_budget }
	fn called(stats: &mut PassStats) { stats.look_calls += 1; }
	fn hit(stats: &mut PassStats) { stats.look_hits += 1; }
	fn refused(stats: &mut PassStats) { stats.look_refusals += 1; }
	fn calls(stats: &PassStats) -> u64 { stats.look_calls }
	fn candidates(db: &DB) -> Vec<B3> { db.look_candidates() }

	fn snapshot(db: &DB, b3: &B3) -> (B3, LookFact) {
		let looked = db
			.get(b3)
			.map(|f| LookFact {
				kind: f.kind.clone(),
				name: f.name.clone(),
				tagged: f.tagged.clone(),
				heard: f.heard.clone(),
			})
			.unwrap_or_default();
		(look::key_of(&looked.kind, b3, &looked.heard), looked)
	}

	fn cooldown(reason: &str) -> Option<u64> {
		if look::final_refusal(reason) {
			// [`look::TOO_BIG`]: held for good — the same bytes weigh the
			// same under their hash for ever, so nothing asks again
			None
		} else if reason == look::NO_PICTURE {
			// its own hour: a converter can be installed, a document door
			// grown, and content can't change under its hash ([`NO_PICTURE_TTL_SECS`])
			Some(NO_PICTURE_TTL_SECS)
		} else {
			Some(judgment::REFUSAL_TTL_SECS)
		}
	}

	fn cached(env: &PassEnv, db: &DB, b3: &B3, key: &B3, now: u64) -> Cached {
		// The row must be the one the quick model now in force wrote: the
		// key names the capability, so a swapped model finds this answer
		// under the very same key and it is not one (`DB::answer`).
		let Some(j) = db.answer(models::QUICK, key) else {
			return Cached::Ask;
		};
		let Some(reason) = j.refused() else {
			return Cached::Hit;
		};
		let Some(hold) = Self::cooldown(reason) else {
			return Cached::Held;
		};
		if reason == look::READ_TOO_BIG
			&& db
				.lease(b3, env.blob_max)
				.is_some_and(|l| l.why == LEASE_TOO_BIG)
		{
			// Final at the cap that produced it, and only while the lease
			// row at today's cap still says so: a raised `BLOB_MAX`
			// is a new question (the row's `max` is part of the answer)
			return Cached::Held;
		}
		if j.cooling(now, hold) {
			Cached::Held
		} else {
			Cached::Ask
		}
	}

	fn fetches(snapshot: &LookFact) -> bool { snapshot.kind != "audio" }

	async fn ask(
		env: &PassEnv,
		source: &dyn Media,
		chat: &str,
		client: &reqwest::Client,
		db: &LockedAtomic<DB>,
		b3: &B3,
		looked: &LookFact,
		meter: &mut Meter<'_>,
	) -> Asked<Value> {
		if looked.kind == "audio" {
			// A read of the words the listen heard — no bytes to fetch
			let body = look::request_body_heard(
				&env.small_model,
				&looked.name,
				&looked.tagged,
				&looked.heard,
			);
			return chat_asked(client, chat, &body, meter).await;
		}
		if looked.kind == "text" {
			// A read: the head of the bytes, in process — the lease's own
			// cap, and the same named skip when it doesn't fit
			let bytes = match source.bytes(b3, env.blob_max).await {
				Fetch::Got { bytes, .. } => bytes,
				Fetch::TooBig => {
					// The same named skip `lease_pass` caches, so the same
					// bytes are never asked for twice
					write_db(db).remember_lease(*b3, Lease {
						max: env.blob_max,
						why: LEASE_TOO_BIG.into(),
						..Default::default()
					});
					meter.say(look::READ_TOO_BIG);
					return Asked::Pass;
				},
				Fetch::Missing => {
					meter.say(NO_BYTES);
					return Asked::Pass;
				},
				Fetch::Wrong => return Asked::Pass,
				// `bytes` never renders, so this is unreachable — but the
				// vocabulary is shared and exhaustiveness is the point.
				Fetch::Failed(_) => return Asked::Pass,
			};
			meter.stats().blob_bytes += bytes.len() as u64;
			let head =
				String::from_utf8_lossy(&bytes[..bytes.len().min(READ_HEAD_BYTES)]).into_owned();
			// One lease, two readers: the read shows the head to the small
			// model and the recipe embeds it
			write_db(db).remember_lease(*b3, Lease {
				max: env.blob_max,
				head: head.chars().take(LEASE_HEAD).collect(),
				..Default::default()
			});
			let body = look::request_body_text(&env.small_model, &looked.name, &head);
			return chat_asked(client, chat, &body, meter).await;
		}
		// A picture: the box's own thumb, built on demand through the
		// planner exactly as the gallery's is
		let (bytes, mime) = match source.thumb(b3, look::THUMB_MAX).await {
			Fetch::Got { bytes, mime } => (bytes, mime),
			Fetch::Wrong => {
				meter.say(look::NO_PICTURE);
				return Asked::Pass;
			},
			Fetch::Missing => {
				meter.say(look::NO_THUMB);
				return Asked::Pass;
			},
			Fetch::TooBig => {
				meter.say(look::TOO_BIG);
				return Asked::Pass;
			},
			Fetch::Failed(_) => return Asked::Pass,
		};
		if !look::readable(&mime) {
			// JPEG or PNG, the formats the model reads honestly — anything
			// else is refused rather than hallucinated over
			meter.say(look::NOT_A_PICTURE);
			return Asked::Pass;
		}
		let body = look::request_body(&env.small_model, &mime, &bytes);
		chat_asked(client, chat, &body, meter).await
	}

	fn land(
		model: &str,
		reply: &Value,
		looked: &LookFact,
		now: u64,
	) -> Result<Judgment, String> {
		let tokens = reply["usage"]["total_tokens"].as_u64().unwrap_or(0);
		// **A reply the cap stopped is not an answer, and it says so.** The
		// body is cut mid-JSON, so `parse_reply` would fail with a sentence
		// about JSON — which hides the one fact that matters to whoever reads
		// the refusal: it was *the cap*, not the model's shape, and the same
		// question may answer itself next time (2026-10-14).
		if look::cut_off(reply) {
			return Err(format!(
				"the reply was cut off at the cap ({tokens} tokens, {} asked)",
				look::LOOK_MAX_TOKENS
			));
		}
		let mut out = answer_text(reply)
			.ok_or("the reply had no content".to_string())
			.and_then(|c| look::parse_reply(&c))?;
		if looked.kind == "audio" {
			// The words of a song are what was *heard*, and the row carries
			// them already: a read of sound answers with no `text`, however
			// the model echoed what it was shown ([`look::no_readable_text`]).
			look::no_readable_text(&mut out);
		}
		Ok(look::judgment_of(model, &out, tokens, now))
	}
}

/// Show unseen content to the small model: kurji's JPEG thumb for
/// anything with a picture, the head of the bytes for a text, the words
/// the listen heard for sound — a caption and tags out. A picture and a
/// text are cached by content hash for ever; a track's read is cached by
/// the **words** it read ([`look::key_of`]), so a re-hear asks again and
/// no caption outlives its transcript. The order is the
/// candidates' (nudged, spoken about, the gallery, the biggest, the
/// newest); a thumb the door won't give (415) stands as a refusal for a
/// day, one that won't fit ([`look::THUMB_BYTES_MAX`]) forever; a thumb
/// not there yet (404), the wrong type, or a reply that isn't the shape
/// cools off and is asked again. Never sits on the DB lock across a call.
#[allow(clippy::too_many_arguments)]
async fn look_pass(
	env: &PassEnv,
	source: &dyn Media,
	chat: &str,
	client: &reqwest::Client,
	db: &LockedAtomic<DB>,
	nudged: &std::collections::HashSet<B3>,
	group_of: &std::collections::HashMap<B3, String>,
	settle: u64,
	stats: &mut PassStats,
) -> bool {
	spend_pass::<LookSpend>(
		env, source, chat, client, db, nudged, group_of, settle, stats,
	)
	.await
}

// ── the listen ──────────────────────────────────────────────────────────

/// The listen's own half of [`SpendKind`]: unheard sound to the
/// transcriber — kurji's first-minute WAV, the words out, cached by
/// content hash for ever ([`hear::HEAR_VERSION`]). An excerpt the door
/// won't give (415) and a minute with no words stand as refusals; an
/// excerpt not there yet (404) or a reply that isn't the shape cools off
/// and is asked again.
struct HearSpend;

impl SpendKind for HearSpend {
	type Snapshot = ();
	type Reply = hear::Heard;
	const KNOB: &'static str = models::HEAR;
	const WHO: &'static str = "the transcriber";

	fn model(env: &PassEnv) -> String {
		env
			.hear_model
			.clone()
			.unwrap_or_else(|| "transcriber".into())
	}
	fn budget(env: &PassEnv) -> u64 { env.hear_budget }
	fn called(stats: &mut PassStats) { stats.hear_calls += 1; }
	fn hit(stats: &mut PassStats) { stats.hear_hits += 1; }
	fn refused(stats: &mut PassStats) { stats.hear_refusals += 1; }
	fn calls(stats: &PassStats) -> u64 { stats.hear_calls }
	fn candidates(db: &DB) -> Vec<B3> { db.hear_candidates() }

	fn snapshot(_db: &DB, b3: &B3) -> (B3, ()) { (hear::input_hash(b3, false), ()) }

	fn cooldown(reason: &str) -> Option<u64> {
		if hear::final_refusal(reason) {
			// nothing to hear, no words in the excerpt, or past the excerpt
			// cap: held for good, so nothing asks again
			None
		} else {
			Some(judgment::REFUSAL_TTL_SECS)
		}
	}

	fn cached(_env: &PassEnv, db: &DB, _b3: &B3, key: &B3, now: u64) -> Cached {
		// Another transcriber's words are not this one's (`DB::answer`): a
		// swapped `models.hear` re-asks rather than inheriting them.
		match db.answer(models::HEAR, key) {
			None => Cached::Ask,
			Some(j) => match j.refused() {
				None => Cached::Hit,
				Some(reason) => match Self::cooldown(reason) {
					None => Cached::Held,
					Some(hold) if j.cooling(now, hold) => Cached::Held,
					Some(_) => Cached::Ask,
				},
			},
		}
	}

	fn fetches(_snapshot: &()) -> bool { true }

	async fn ask(
		env: &PassEnv,
		source: &dyn Media,
		door: &str,
		client: &reqwest::Client,
		_db: &LockedAtomic<DB>,
		b3: &B3,
		_snapshot: &(),
		meter: &mut Meter<'_>,
	) -> Asked<hear::Heard> {
		let bytes = match source.hear(b3, 0, hear::EXCERPT_SECS).await {
			Fetch::Got { bytes, .. } => bytes,
			Fetch::Wrong => {
				meter.say(hear::NO_SOUND);
				return Asked::Pass;
			},
			Fetch::Missing => {
				meter.say(hear::NO_EXCERPT);
				return Asked::Pass;
			},
			Fetch::TooBig => {
				meter.say(hear::TOO_BIG);
				return Asked::Pass;
			},
			// The box tried and the render failed: a cooling refusal that
			// names it (ffmpeg's own sentence), asked again — never the
			// final "nothing to hear", which would write the recording off.
			Fetch::Failed(why) => {
				warn!("The excerpt couldn't be made ({why}); it waits.");
				meter.say(&why);
				return Asked::Pass;
			},
		};
		meter.stats().blob_bytes += bytes.len() as u64;
		meter.call();
		let text = match post_hear(env, door, client, b3, bytes).await {
			Ok(text) => text,
			Err(Ear::Silence(why)) => return Asked::Failed(ChatErr::Silence(why)),
			// It took the excerpt of sound and wouldn't have it: a named
			// refusal on this content, and the listen carries on. The hear
			// queue is as deterministic as the look's, so without this one
			// bad file sits at its head and blocks all listening (R3).
			Err(Ear::Status(url, status)) => {
				return Asked::Failed(ChatErr::Status(url, status));
			},
			Err(Ear::TooBig) => {
				// Words, not a stream: an excerpt that arrives as megabytes of
				// prose is a door misbehaving about *this* answer, so it is
				// named and cached like any other refusal — in its own
				// sentence, and cooling off, never the excerpt cap's final one
				meter.say(hear::REPLY_TOO_BIG);
				return Asked::Pass;
			},
			Err(Ear::Broke(why)) => {
				warn!("The transcriber's answer broke off ({why}); the rest waits.");
				return Asked::Broke;
			},
		};
		// The door's own reading: a VTT body with cues, or the `{text}`
		// shape a whisper.cpp `/inference` answers. A body that is neither
		// is refused by name, never read as words.
		match hear::parse_reply(&text) {
			Ok(heard) => Asked::Reply(heard),
			Err(reason) => {
				meter.say(&reason);
				Asked::Pass
			},
		}
	}

	fn land(
		model: &str,
		heard: &hear::Heard,
		_snapshot: &(),
		now: u64,
	) -> Result<Judgment, String> {
		Ok(hear::judgment_of(model, heard, now))
	}

	/// The transcript and its plain-text projection land as versions of the
	/// recording, beside the head the row keeps. Empty words (a refusal)
	/// leave no artifact — there is nothing to hear is not a transcript.
	fn keep(
		env: &PassEnv,
		db: &LockedAtomic<DB>,
		b3: &B3,
		judgment: &Judgment,
		reply: &hear::Heard,
	) {
		let Some(text) = judgment.output.get("heard").and_then(Value::as_str) else {
			return;
		};
		if text.is_empty() {
			return;
		}
		// Read what is needed under a short guard, then drop it: landing an
		// artifact is file I/O and a spine write, and neither belongs under
		// the library's lock.
		let id = {
			let db = read_db(db);
			recording_id(&db, b3)
		};
		let (Some(media), Some(id)) = (&env.media, id) else {
			return;
		};
		land_listen(media, id, false, reply, 0, hear::EXCERPT_SECS, None);
	}
}

/// One transcriber call, as the fields its door reads, answering the raw
/// body. Shared by the excerpt's single call and every span of a whole
/// listen — whisper.cpp's `/inference` and OpenAI's `/v1/audio/transcriptions`
/// take the same multipart.
enum Ear {
	/// Nothing spoke: a refused connection, a timeout.
	Silence(String),
	/// It spoke, and this is its word on this request.
	Status(String, reqwest::StatusCode),
	/// The body was past [`REPLY_BYTES_MAX`].
	TooBig,
	/// The body broke off below the cap.
	Broke(String),
}

async fn post_hear(
	env: &PassEnv,
	door: &str,
	client: &reqwest::Client,
	b3: &B3,
	bytes: Vec<u8>,
) -> Result<String, Ear> {
	let part = reqwest::multipart::Part::bytes(bytes)
		.file_name(format!("{b3}.wav"))
		.mime_str("audio/wav")
		.expect("a fixed mime parses");
	// `vtt`, not `json`: the canonical artifact is WebVTT with cues, and
	// the door in force answers it.
	let mut form = reqwest::multipart::Form::new()
		.part("file", part)
		.text("response_format", "vtt");
	if let Some(m) = &env.hear_model {
		form = form.text("model", m.clone());
	}
	let mut req = client.post(door).multipart(form);
	if let Some(k) = &env.hear_key {
		req = req.bearer_auth(k);
	}
	let res = req.send().await.map_err(|err| Ear::Silence(why(&err)))?;
	let status = res.status();
	if !status.is_success() {
		return Err(Ear::Status(door.into(), status));
	}
	match body_within(res, REPLY_BYTES_MAX).await {
		Ok(bytes) => Ok(String::from_utf8_lossy(&bytes).into_owned()),
		Err(BodyErr::TooBig) => Err(Ear::TooBig),
		Err(BodyErr::Broke(why)) => Err(Ear::Broke(why)),
	}
}

// ── the artifacts a derivation owns (`docs/lanli_plan.md` §3) ────────────

/// A recording's transcript, as a **version of the recording**: the row
/// keeps the head ([`lanli::db::Facts::heard`]), and the words live in
/// the cache behind a key that names the **capability and its contract**
/// — never a `models.*` row, which is a mutable binding, and one that can
/// be empty. The contract says **which listen** it is ([`hear::version_of`]),
/// so the automatic ten-minute excerpt is never read as the whole
/// recording. Deleting the recording takes the words with it, and the
/// transcript counts against the cache budget like any other version.
pub(crate) fn transcript_key(full: bool) -> VersionString {
	VersionString::derived("hear", &hear::version_of(full))
}

/// The **plain-text projection** of a transcript: a version whose key
/// **inherits the base's contract** (`docs/transcription.md`), so it
/// carries no capability of its own and never parses as a media version.
/// Built once, off the read path — a read never re-projects.
pub(crate) fn text_key(full: bool) -> VersionString {
	VersionString::derived("hear-text", &hear::version_of(full))
}

/// **A recording's waveform, as numbers** (`derive::peaks`): one byte per
/// bucket (`peaks::buckets` of the record's own length), which a client draws
/// with. The key names the **recipe and its version** — `s1`
/// is the fold's own (rate, peak, sqrt, and the length's bucket rule), so
/// changing the maths invalidates rather than inherits (`peaks::RECIPE`).
pub(crate) fn peaks_key() -> VersionString {
	VersionString::derived("peaks", peaks::RECIPE)
}

/// The built-in embedder's artifact, keyed by **the embedded model's own
/// identity** (`smuni::embed::IDENTITY`) plus the recipe's version, which
/// constrains the floats too — never a `models.*` row name.
fn embed_key() -> VersionString {
	VersionString::derived(
		"embed",
		&format!("{}+{}", smuni::embed::IDENTITY, near::RECIPE_VERSION),
	)
}

/// The media record a content hash belongs to — the **base artifact** a
/// derived version hangs off. `None` where no fact names one: the loop
/// saw bytes this box holds no record for, and there is no record to
/// version against.
fn recording_id(db: &DB, b3: &B3) -> Option<MediaId> {
	let facts = db.get(b3)?;
	MediaId::from_quint(&facts.media).ok()
}

/// Lands a derived artifact where a version lives: write, sync, rename,
/// **then** the row. The `.part` name is the only thing that exists if
/// this dies mid-write — the boot sweep reaps it and nothing serves it,
/// because the version row lands only once the bytes are in place, and a
/// row is what every reader trusts (`docs/lanli.md`: never a made-up
/// answer).
fn land_artifact(
	media: &LockedAtomic<crate::db::DB>,
	id: MediaId,
	key: VersionString,
	bytes: &[u8],
	mime: &str,
	spans: Option<(u32, bool)>,
) {
	let path = VersionReference::from((id, key.clone())).path_out();
	if let Some(parent) = path.parent()
		&& let Err(err) = std::fs::create_dir_all(parent)
	{
		warn!("Couldn't make the cache folder for an artifact of {id} ({err}).");
		return;
	}
	let part = path.with_extension("part");
	let write = std::fs::write(&part, bytes)
		.and_then(|()| {
			std::fs::OpenOptions::new()
				.write(true)
				.open(&part)
				.and_then(|f| f.sync_all())
		})
		.and_then(|()| std::fs::rename(&part, &path));
	if let Err(err) = write {
		warn!("Couldn't land the artifact for {id} ({err}); it waits for the next pass.");
		std::fs::remove_file(&part).ok();
		return;
	}
	let evicted = match spans {
		Some((spans, complete)) => {
			media
				.rlock()
				.record_hear_span(id, key, bytes.len() as u64, spans, complete)
		},
		None => media
			.rlock()
			.record_derived(id, key, bytes.len() as u64, mime),
	};
	for gone in evicted {
		std::fs::remove_file(gone).ok();
	}
	// The record left while the bytes were being written (a delete raced
	// the pass): they are nobody's now, and a file no version names is an
	// orphan the boot sweep would only find later.
	if media.rlock().get(id).is_none() {
		std::fs::remove_file(&path).ok();
	}
}

/// The cues to land for one span: the door's own, placed at `offset_secs`
/// — or, when the door gave none (a json `{text}` body), one cue standing
/// over the span it answers for.
fn placed(heard: &hear::Heard, offset_secs: u32, secs: u32) -> Vec<hear::Cue> {
	let off = offset_secs as u64 * 1000;
	if heard.cues.is_empty() {
		vec![hear::Cue {
			start_ms: off,
			end_ms: off + secs as u64 * 1000,
			text: heard.text.clone(),
		}]
	} else {
		heard.cues.iter().map(|c| c.shifted(off)).collect()
	}
}

/// The words of a run of cues, one line — what the row's own head is
/// [`hear::head`]`ne` off, and what the recording's words are when the
/// listen is whole.
fn joined(cues: &[hear::Cue]) -> String {
	cues
		.iter()
		.map(|c| c.text.as_str())
		.collect::<Vec<_>>()
		.join(" ")
}

/// **Land one listen**: the canonical WebVTT artifact and its plain-text
/// projection, as versions of the recording. `spans` is `Some` only for a
/// span-wise whole listen, where the row's own progress rides with the
/// bytes ([`land_artifact`]).
fn land_listen(
	media: &LockedAtomic<crate::db::DB>,
	id: MediaId,
	full: bool,
	heard: &hear::Heard,
	offset_secs: u32,
	secs: u32,
	spans: Option<(u32, bool)>,
) {
	let cues = placed(heard, offset_secs, secs);
	land_artifact(
		media,
		id,
		transcript_key(full),
		hear::vtt(&cues).as_bytes(),
		"text/vtt",
		spans,
	);
	land_artifact(
		media,
		id,
		text_key(full),
		hear::text_of(&cues).as_bytes(),
		"text/plain",
		None,
	);
}

/// **The waveform, as numbers** (`derive::peaks`): one decode per recording,
/// folded into the bucket count the recording's own length asks for
/// ([`peaks::buckets`]) and landed as a version of the record
/// ([`land_artifact`]).
///
/// The rows it walks are the ones a door or a page's pre-warm asked for
/// ([`crate::db::DB::request_peaks`]) — **the row is the queue**, exactly as
/// the whole-listen ask's is — so nothing here decodes a recording nobody
/// asked about, and a second pass over a drawn one is a stat and no work.
///
/// No model and no network: the box's own ffmpeg over its own bytes, so it
/// answers to no household server's wakefulness (it rides beside the free
/// rungs, in the blocking tail, because a whole recording's decode must not
/// hold the async runtime). A recording the probe could not measure is left
/// owed for a later pass: the bucket edges *are* the duration, and drawing
/// against an invented one is a waveform that lies.
fn peaks_pass(media: &LockedAtomic<crate::db::DB>) -> u64 {
	let key = peaks_key();
	let owed = media.rlock().peaks_owed(&key);
	let mut drawn = 0;
	for request in owed {
		let Some(secs) = request.secs else { continue };
		match peaks::build(&request.path, secs) {
			Ok(bytes) => {
				land_artifact(
					media,
					request.id,
					key.clone(),
					&bytes,
					"application/json",
					None,
				);
				drawn += 1;
			},
			Err(why) => warn!(
				"Couldn't draw the waveform for {} ({why}); the next pass asks again.",
				request.id
			),
		}
	}
	drawn
}

/// The cues already landed in a whole listen's artifact, read back so a
/// resume appends instead of starting over. Empty when nothing landed yet.
fn landed_cues(id: MediaId, key: &VersionString) -> Vec<hear::Cue> {
	let path = VersionReference::from((id, key.clone())).path_out();
	match std::fs::read_to_string(&path) {
		Ok(body) => hear::parse_reply(&body).map(|h| h.cues).unwrap_or_default(),
		Err(_) => Vec::new(),
	}
}

/// **The whole recording, when a person asked for it.** A recording longer
/// than one request's worth is walked in spans — one model call each,
/// appended into one WebVTT artifact with running offsets. The **span
/// count lives in the version row** ([`crate::db::DB::record_hear_span`]),
/// so a failure at span 40 of 60 resumes at 40 instead of starting over:
/// the artifact the row names holds the spans already paid for.
///
/// Runs **before** the excerpt's own pass, so a person's ask never waits at
/// the back of the automatic queue. Any span failure ends this record's
/// walk for the sweep and leaves its progress standing — the next sweep
/// asks again from where it stopped. One span is one call against
/// `kurji.hearings_per_task`.
#[allow(clippy::too_many_arguments)]
async fn full_hear_pass(
	env: &PassEnv,
	source: &dyn Media,
	door: &str,
	client: &reqwest::Client,
	db: &LockedAtomic<DB>,
	stats: &mut PassStats,
) -> bool {
	let Some(media) = &env.media else {
		return false;
	};
	let key = transcript_key(true);
	let requests = media.rlock().full_hear_requests(&key);
	let model = env
		.hear_model
		.clone()
		.unwrap_or_else(|| "transcriber".into());
	let mut landed = false;
	for req in requests {
		if stats.hear_calls >= env.hear_budget {
			break;
		}
		let Ok(b3) = B3::parse(&req.hash.hex()) else {
			continue;
		};
		let total = req.duration.map(hear::span_count).unwrap_or(1);
		let mut cues = landed_cues(req.id, &key);
		let mut done = req.done.min(total);
		while done < total && stats.hear_calls < env.hear_budget {
			let offset = hear::span_offset(done);
			let bytes = match source.hear(&b3, offset, hear::SPAN_SECS).await {
				Fetch::Got { bytes, .. } => bytes,
				// The excerpt isn't there: nothing about the sound, so the
				// next sweep asks again from this span.
				_ => break,
			};
			stats.blob_bytes += bytes.len() as u64;
			stats.hear_calls += 1;
			let heard = match post_hear(env, door, client, &b3, bytes).await {
				Ok(text) => match hear::parse_reply(&text) {
					Ok(heard) => heard,
					Err(_) => break,
				},
				Err(_) => break,
			};
			cues.extend(placed(&heard, offset, hear::SPAN_SECS));
			done += 1;
			let complete = done >= total;
			let whole = hear::Heard {
				text: joined(&cues),
				cues: cues.clone(),
			};
			land_listen(media, req.id, true, &whole, 0, 0, Some((done, complete)));
			// The row's head widens with the listen — the same judgment the
			// excerpt writes, under the whole recording's key.
			write_db(db).remember(
				hear::input_hash(&b3, true),
				hear::judgment_of(&model, &whole, get_secs()),
			);
			landed = true;
			if complete {
				break;
			}
		}
	}
	landed && write_db(db).adopt_looks()
}

/// Send unheard sound to the transcriber: kurji's ten-minute WAV for
/// anything with a soundtrack — the words out, cached by content hash
/// forever. The order is the candidates' (nudged, spoken about, the
/// gallery, the newest); a kind the door won't excerpt (415) and an
/// excerpt with no words stand as refusals for good; an excerpt not there
/// yet (404) or a reply that isn't the shape cools off and is asked again.
/// Never sits on the DB lock across a call.
#[allow(clippy::too_many_arguments)]
async fn hear_pass(
	env: &PassEnv,
	source: &dyn Media,
	door: &str,
	client: &reqwest::Client,
	db: &LockedAtomic<DB>,
	nudged: &std::collections::HashSet<B3>,
	group_of: &std::collections::HashMap<B3, String>,
	settle: u64,
	stats: &mut PassStats,
) -> bool {
	spend_pass::<HearSpend>(
		env, source, door, client, db, nudged, group_of, settle, stats,
	)
	.await
}

// ── tier 3 ──────────────────────────────────────────────────────────────

/// The head of a document's own bytes, as [`lease_pass`] cached them.
/// `None` where the lease has not run yet, or refused.
pub fn leased_head(db: &DB, b3: &B3, max: u64) -> Option<String> {
	leased_head_ref(db, b3, max).map(str::to_string)
}

/// [`leased_head`] without the copy — what the streaming recipe walk
/// takes, since it composes each text once and drops it again.
pub fn leased_head_ref<'a>(db: &'a DB, b3: &B3, max: u64) -> Option<&'a str> {
	db.lease(b3, max)
		.map(|l| l.head.as_str())
		.filter(|h| !h.is_empty())
}

/// Pull the head of every text file's own bytes through kurji's
/// size-capped lease, once, and remember it by content hash.
///
/// The one narrow exception to "never holds a byte", and the reason it is
/// narrow: [`LEASE_HEAD`] characters, in a [`lanli::db::Lease`] row keyed
/// by the content hash and the cap it was asked at, so bytes that can't
/// change under their hash are never asked for twice. Over-cap contents
/// get a row too, carrying the named reason instead of a head; transport
/// failures just wait for the next sweep.
///
/// It used to sit inside the household embedding rung, which meant a box
/// with no `/v1/embeddings` never leased a byte and no rung could read a
/// document at all. It answers to kurji alone now.
async fn lease_pass(
	env: &PassEnv,
	source: &dyn Media,
	db: &LockedAtomic<DB>,
	nudges: &Nudges,
	stats: &mut PassStats,
) {
	let now = get_secs();
	let mut queue: Vec<B3> = {
		let db = read_db(db);
		db.facts_iter()
			.filter(|(b3, f)| {
				// content can't change under its hash: an answer is final —
				// and a door that wouldn't hand the bytes over is cooling
				// off, not an answer, so it steps out of the queue rather
				// than filling the batch every pass forever
				f.kind == "text"
					&& db.lease(b3, env.blob_max).is_none()
					&& !db
						.judgment(&lease_key(b3, env.blob_max))
						.is_some_and(|j| j.cooling(now, judgment::REFUSAL_TTL_SECS))
			})
			.map(|(b3, _)| *b3)
			.collect()
	};
	queue.sort_by_key(|b3| !nudges.b3s.contains(b3));
	queue.truncate(EMBED_BATCH);

	for b3 in queue {
		// One named, cooling row for a door that answered but not with
		// bytes — the alternative was remembering nothing and asking the
		// same wedged blobs again on every pass
		let cool = |db: &LockedAtomic<DB>| {
			write_db(db).remember(
				lease_key(&b3, env.blob_max),
				judgment::refusal("kurji", LEASE_NO_BYTES, now),
			);
		};
		let res = source.bytes(&b3, env.blob_max).await;
		if matches!(res, Fetch::TooBig) {
			// The lease said too big: a named skip, cached — not a silent
			// hole, and never a retry loop
			stats.embed_skipped += 1;
			write_db(db).remember_lease(b3, Lease {
				max: env.blob_max,
				why: LEASE_TOO_BIG.into(),
				..Default::default()
			});
			continue;
		}
		let bytes = match res {
			Fetch::Got { bytes, .. } => bytes,
			Fetch::Missing | Fetch::Wrong | Fetch::Failed(_) => {
				cool(db);
				continue;
			},
			// Handled above, and unreachable here: the same row rides the
			// branch that names it.
			Fetch::TooBig => continue,
		};
		stats.blob_bytes += bytes.len() as u64;
		stats.leased += 1;
		let text = String::from_utf8_lossy(&bytes).into_owned();
		write_db(db).remember_lease(b3, Lease {
			max: env.blob_max,
			head: text.chars().take(LEASE_HEAD).collect(),
			..Default::default()
		});
	}
}

/// **Tier 3, rung 1 — the built-in embedder** (`docs/smuni.md`, "What
/// wakes in lanli"). Every record whose vector is missing or stale gets
/// one, from the recipe [`lanli::near::record_text`] composes.
///
/// **It has no budget, on purpose.** Every other pass here is budgeted
/// because every other pass spends something a household can run out of:
/// tokens, somebody else's GPU, a rate limit. This spends none of those —
/// the weights are in the binary, there is no call to make, and the
/// embedder answers 50,000–130,000 texts a second, so the honest table's
/// whole 50k-record corpus is under a second of one core. A budget here
/// would buy nothing and cost something real: a record left unvectored is
/// a record `near` cannot find, for no reason a person could be told. The
/// cost that *is* real — 512 bytes a vector, ~26 MB at 50k — is noise
/// beside the looks.
///
/// A pass over an unchanged corpus embeds nothing: the recipe's stamp
/// says the vector on disk is still true of the evidence, and the walk
/// costs one string build and one blake3 per record.
fn embed_pass(env: &PassEnv, db: &LockedAtomic<DB>, stats: &mut PassStats) {
	let mut sidecar = match Sidecar::open(&env.vectors, near::SIDECAR) {
		Ok(sidecar) => sidecar,
		Err(err) => {
			warn!("Couldn't open the vector sidecar ({err}).");
			return;
		},
	};
	// How far the floats actually reach: an offset past it is a vector
	// this box no longer holds, whatever the map says.
	let reach = sidecar.reach();
	// The row and the file are made one generation before either is
	// read: a row naming a file the compaction replaced addresses rows
	// that moved, and an offset that still lands in range would read a
	// neighbour's floats as this record's.
	write_db(db).reconcile_sidecar(near::SIDECAR, sidecar.path(), reach);
	// One streaming walk, not a whole-corpus map: `recipes` composed every
	// record's recipe text at once — hundreds of megabytes on a full box,
	// under the read guard every door waits behind — to find the handful
	// whose mark had moved. Each text is composed, hashed and dropped
	// where nothing is going to embed it, so what comes back *is* the
	// queue (P12).
	let queue: Vec<(B3, String, u64)> = {
		let db = read_db(db);
		db.stale_recipes(near::SIDECAR, reach, |b3| {
			leased_head_ref(&db, b3, env.blob_max)
		})
	};
	for (b3, text, mark) in queue {
		let vector = embed(&text);
		let offset = match sidecar.append(&vector) {
			Err(err) => {
				warn!("Couldn't grow the vector sidecar ({err}).");
				break;
			},
			Ok(offset) => offset,
		};
		let added =
			write_db(db).add_vector(near::SIDECAR, vector.len() as u32, b3, offset, Some(mark));
		if let Err(err) = added {
			warn!("{err} — embedding stops until the mismatch is looked at.");
			break;
		}
		// The artifact the record owns: its own f16 row, a version of the
		// record. The shared sidecar above is the read index; this is what
		// the cache counts, keeps across a boot, and removes with the
		// record.
		if let Some(media) = &env.media
			&& let Some(id) = {
				let db = read_db(db);
				recording_id(&db, &b3)
			} {
			land_artifact(
				media,
				id,
				embed_key(),
				&smuni::vectors::encode(&vector),
				"application/octet-stream",
				None,
			);
		}
		stats.vectored += 1;
	}
	// **The floats are durable before the offsets are.** The savefile the
	// caller writes after this carries offsets into a file whose tail the
	// kernel may still be holding; on a power cut a `data=writeback`
	// filesystem can persist the length and zero the pages, and a zero row
	// is a *valid* vector ("nothing to say") that nothing could ever
	// detect afterwards. So: every exit from here syncs (R6).
	if let Err(err) = sidecar.sync() {
		warn!("Couldn't flush the vector sidecar ({err}); the offsets wait too.");
	}
}

/// **Tier 3, rung 2 — the household door** (the embedding row's own address,
/// `/v1/embeddings`), an optional upgrade over rung 1: a different model, a
/// different sidecar file, and where it is configured it embeds *in addition*,
/// so the rungs that want quality read it first.
///
/// It embeds the leased head [`lease_pass`] already cached — it no longer
/// leases anything itself, so a household that turns this off keeps its
/// documents' text.
async fn tier3_pass(
	env: &PassEnv,
	upstream: &str,
	client: &reqwest::Client,
	db: &LockedAtomic<DB>,
	nudges: &Nudges,
	stats: &mut PassStats,
) {
	let mut sidecar = match Sidecar::open(&env.vectors, &env.embed_model) {
		Ok(sidecar) => sidecar,
		Err(err) => {
			warn!("Couldn't open the vector sidecar ({err}).");
			return;
		},
	};
	let reach = sidecar.reach();
	write_db(db).reconcile_sidecar(&env.embed_model, sidecar.path(), reach);
	let mut queue = { read_db(db).text_candidates(&env.embed_model, reach) };
	queue.sort_by_key(|b3| !nudges.b3s.contains(b3));
	queue.truncate(EMBED_BATCH);

	for b3 in queue {
		let Some(text) = ({
			let db = read_db(db);
			leased_head(&db, &b3, env.blob_max)
		}) else {
			continue; // not leased yet, or refused: the lease's own answer
		};
		let vector = match embed_one(client, upstream, &env.embed_model, &text).await {
			Err(EmbedErr::NoDoor(url)) => {
				// Not a fault to retry every sweep: this box doesn't embed
				warn!("{url} answered 404 — no embeddings there; tier 3 is off until a restart.");
				write_db(db).patience.no_embeddings = true;
				break;
			},
			Err(EmbedErr::Other(err)) => {
				let room = give_room(db, get_secs());
				// The room is the big model's patience ([`give_room`]), which
				// is what actually waits: this rung stops and the next pass
				// tries it again. "tiers 3–4 wait" was never true — nothing
				// gates tier 3 on [`Patience::big_until`](lanli::db::Patience).
				warn!("The embeddings upstream said no ({err}); the judgments wait {room}s.");
				break;
			},
			Ok(v) if v.is_empty() => continue,
			Ok(v) => v,
		};
		let offset = match sidecar.append(&vector) {
			Err(err) => {
				warn!("Couldn't grow the vector sidecar ({err}).");
				break;
			},
			Ok(offset) => offset,
		};
		let added =
			write_db(db).add_vector(&env.embed_model, vector.len() as u32, b3, offset, None);
		if let Err(err) = added {
			warn!("{err} — embedding stops until the mismatch is looked at.");
			break;
		}
		stats.embedded += 1;
	}
	// Durable floats before durable offsets, same as rung 1's (R6)
	if let Err(err) = sidecar.sync() {
		warn!("Couldn't flush the vector sidecar ({err}); the offsets wait too.");
	}
}

/// One `/v1/embeddings` call, one input.
/// Why one embedding didn't come: the door isn't there at all (a 404 —
/// this box doesn't embed), or anything else (a timeout, a 5xx, a reply
/// with no vector in it).
enum EmbedErr {
	NoDoor(String),
	Other(String),
}

async fn embed_one(
	client: &reqwest::Client,
	base: &str,
	model: &str,
	text: &str,
) -> Result<Vec<f32>, EmbedErr> {
	let url = format!("{}/v1/embeddings", base.trim_end_matches('/'));
	let res = client
		.post(&url)
		.json(&json!({ "model": model, "input": text }))
		.send()
		.await
		.map_err(|err| EmbedErr::Other(err.to_string()))?;
	if res.status() == reqwest::StatusCode::NOT_FOUND {
		return Err(EmbedErr::NoDoor(url));
	}
	if !res.status().is_success() {
		return Err(EmbedErr::Other(format!("{url}: {}", res.status())));
	}
	let v: Value = reply_within(res).await.map_err(EmbedErr::Other)?;
	v["data"][0]["embedding"]
		.as_array()
		.map(|a| {
			a.iter()
				.filter_map(|x| x.as_f64().map(|x| x as f32))
				.collect()
		})
		.ok_or_else(|| EmbedErr::Other("the reply held no embedding".into()))
}

// ── the flat files' own tidying ──────────────────────────────────────────

/// How dead a sidecar has to be before a pass rewrites it: **half of
/// it**.
///
/// The file only ever appends, so every re-embed leaves the old row
/// behind and every content that leaves the corpus leaves its 512 bytes
/// there for good — "simply unread", which is true right up until it is
/// most of the disk (R7). Half is the classic bound and it earns its
/// place twice over: the file never grows past twice what it holds, and
/// each rewrite reclaims at least as many bytes as it copies, so the
/// copying is paid for once per byte over the life of the box however
/// often the corpus churns. A tighter share would rewrite the whole
/// corpus for a handful of departed photos.
const COMPACT_DEAD_SHARE: u64 = 2;

/// …and never for less than this, whatever the share says.
///
/// **A mebibyte**, about two thousand vectors. Below it the rewrite is
/// the expensive part: a young box embeds a hundred records, drops
/// ninety of them and would otherwise rewrite its sidecar every single
/// pass to save forty kilobytes nobody was ever going to notice.
const COMPACT_DEAD_MIN: u64 = 1024 * 1024;

/// Rewrite one model's sidecar without the rows nothing points at, and
/// answer whether it did.
///
/// **The crash ordering is: the new file durable, then the offsets.**
/// The floats and the map that addresses them are two files, written
/// separately, and only one of them is being replaced here — so the one
/// order that survives a power cut is: write every live row into a fresh
/// file, `sync` it, rename it into place, and let the offsets reach the
/// savefile *after* that. Backwards — offsets first — a crash leaves a
/// map naming rows in a file that never got them, and since a run of
/// zero bytes decodes to a *valid* vector ("nothing to say"), nothing
/// downstream could ever tell that from a text that had nothing to say.
/// [`smuni::vectors::Sidecar::reach`] catches a file cut short; it
/// cannot catch a long one full of holes. That is the whole of the fix,
/// and it is why the caller is told the pass moved something: the
/// savefile write is not optional after this.
///
/// **Never truncated in place.** The sidecar is mapped for reading, and
/// shortening a file under a live mapping is a SIGBUS on the next touch
/// — for this process and for any door mid-scan. A fresh file and a
/// rename leave every open mapping addressing the inode it was taken
/// from, which stays whole until the last reader lets go.
///
/// **The rename and the offsets land under one write guard.**
/// [`lanli::near::Vectors::open`] takes the map and the offset map
/// together and they have to be one generation: a door that mapped the
/// new file and addressed it with the old file's offsets would read
/// every record as some other record — in bounds, so nothing would
/// notice.
///
/// The offsets map is the compaction plan: what it names is what
/// survives, in the order the old file held it, so the read is one
/// forward pass. A row the old file cannot hand back does not reach the
/// new one — it simply re-embeds, at inference cost, which is the
/// sidecar's own promise.
fn compact_sidecar(env: &PassEnv, db: &LockedAtomic<DB>, model: &str) -> bool {
	if model.is_empty() {
		return false; // no model, no flat file to tidy
	}
	let Some(index) = ({ read_db(db).vec_index(model).cloned() }) else {
		return false;
	};
	if index.dim == 0 {
		return false;
	}
	let row = smuni::vectors::row_bytes(index.dim) as u64;
	let old = match Sidecar::open(&env.vectors, model) {
		Ok(sidecar) => sidecar,
		Err(err) => {
			warn!("Couldn't open the vector sidecar to tidy it ({err}).");
			return false;
		},
	};
	let reach = old.reach();
	// A file that is not the one these offsets were written against
	// addresses rows that moved: *every* offset in it is suspect, and
	// copying the ones that still land in range into a fresh file would
	// bake somebody else's vector in as this record's, permanently. The
	// pass re-embeds it before the next compaction
	// ([`VecIndex::reconcile_sidecar`]); this loop leaves it be.
	if !index.generation_stands(old.path()) {
		warn!(
			"The sidecar for {model} is not the one the offsets were written against; it waits for the next pass to re-embed it."
		);
		return false;
	}
	// Only the rows the file actually holds are live bytes — an offset
	// reaching past the end names nothing, and counting it as live would
	// make a short sidecar look full ([`lanli::db::VecIndex::wants`]).
	let mut live: Vec<(&B3, u64)> = index
		.offsets
		.iter()
		.filter(|(_, at)| at.saturating_add(row) <= reach)
		.map(|(b3, at)| (b3, *at))
		.collect();
	live.sort_unstable_by_key(|(_, at)| *at);
	let dead = reach.saturating_sub(live.len() as u64 * row);
	if dead < COMPACT_DEAD_MIN || dead.saturating_mul(COMPACT_DEAD_SHARE) < reach {
		return false;
	}

	// A name nothing else opens, in the sidecars' own folder so the rename
	// never crosses a filesystem
	let scratch = format!("{model}.compacting");
	let mut fresh = match Sidecar::open(&env.vectors, &scratch) {
		Ok(sidecar) => sidecar,
		Err(err) => {
			warn!("Couldn't open a fresh vector sidecar ({err}).");
			return false;
		},
	};
	let give_up = |fresh: Sidecar| {
		let path = fresh.path().to_path_buf();
		drop(fresh);
		std::fs::remove_file(&path).ok();
		false
	};
	if fresh.reach() > 0 {
		// A leftover from a compaction that died part-way: it is nobody's
		// vectors, and appending to it would address rows inside it
		return give_up(fresh);
	}
	let mut buf = vec![0f32; index.dim as usize];
	let mut moved: BTreeMap<B3, u64> = BTreeMap::new();
	for (b3, at) in live {
		if !old.get_into(at, &mut buf) {
			continue; // the file can't hand this one back: it re-embeds
		}
		match fresh.append(&buf) {
			Ok(landed) => {
				moved.insert(*b3, landed);
			},
			Err(err) => {
				warn!("Couldn't write the fresh vector sidecar ({err}); the old one stands.");
				return give_up(fresh);
			},
		}
	}
	// **Durable before anything names it.** Everything below this line
	// only makes sense once these bytes are on the disk.
	if let Err(err) = fresh.sync() {
		warn!("Couldn't flush the fresh vector sidecar ({err}); the old one stands.");
		return give_up(fresh);
	}
	let (from, onto) = (fresh.path().to_path_buf(), old.path().to_path_buf());
	// Both mappings let go before the swap: the old inode outlives the
	// rename for anyone still reading it, and this process has no reason
	// to be one of them.
	drop(fresh);
	drop(old);
	let mut db = write_db(db);
	// **The row names the file its offsets are true of, before the file
	// moves.** The row and the floats are two files written separately,
	// and a power cut between the two writes leaves one of two states —
	// the row naming the old file while the old file is still at the
	// path, or the row naming the new one after the swap. So the
	// identity goes down first: it is the one thing that can tell a
	// rewritten file from a truncated one afterwards
	// ([`VecIndex::generation_stands`], [`VecIndex::wants`]).
	db.set_gen(model, Gen::of(&onto, reach));
	if !db.persist_local() {
		warn!("Couldn't write the sidecar's generation down; the old file stands.");
		std::fs::remove_file(&from).ok();
		return false;
	}
	if let Err(err) = std::fs::rename(&from, &onto) {
		warn!("Couldn't swap the vector sidecar in ({err}); the old one stands.");
		std::fs::remove_file(&from).ok();
		return false;
	}
	let (was, now) = (reach, moved.len() as u64 * row);
	// The new offsets, under the same write guard the rename became
	// visible under, and **durably**: the pass future is dropped on a
	// shutdown while this closure runs on to the end, and a boot that
	// read a row still naming the old file would answer every
	// in-range offset with a neighbour's row. A crash between the
	// rename and this write leaves the row naming a file that is gone,
	// which every reader reads as "no vector" — never as a wrong one.
	db.set_offsets(model, moved, Gen::of(&onto, now));
	if !db.persist_local() {
		warn!(
			"The sidecar for {model} was swapped but its offsets didn't land; the next pass re-embeds it."
		);
	}
	log::info!("Tidied the vectors for {model}: {was} bytes down to {now}.");
	true
}

/// Unlink the sidecars of models nothing names any more, and answer how
/// many went.
///
/// A model is a household's choice, and swapping one leaves its whole
/// flat file on disk "simply unread" — hundreds of megabytes of floats
/// for a model this box will never ask again (R7). The keep list is
/// every model the offset maps name, plus the two this pass writes
/// itself, so a file is only ever removed once nothing at all addresses
/// it: the offsets went with the facts, or the model did.
fn forget_stale_sidecars(env: &PassEnv, db: &LockedAtomic<DB>) -> usize {
	// The sidecars' folder holds the models' flat files and the scratch a
	// compaction writes a fresh one into — every byte in it is derived — so
	// a name no model holds is nobody's vectors and goes.
	let dir = &env.vectors;
	// The names are the sidecar's own to compose, so they are asked for
	// rather than spelled out here — through
	// [`smuni::vectors::VectorFile::in_dir`] and never
	// [`Sidecar::open`], which *creates*: the two models this box writes
	// are on the keep list unconditionally, and one of them may never
	// have been embedded under at all. Composing a name must not bring a
	// file into being.
	let mut keep: BTreeSet<std::ffi::OsString> = BTreeSet::new();
	let models: BTreeSet<String> = {
		let db = read_db(db);
		db.vector_models()
			.chain([near::SIDECAR.to_string(), env.embed_model.clone()])
			.filter(|m| !m.is_empty())
			.collect()
	};
	for model in models {
		if let Some(name) = smuni::vectors::VectorFile::in_dir(dir, &model)
			.path
			.file_name()
		{
			keep.insert(name.to_owned());
		}
	}
	let Ok(entries) = std::fs::read_dir(dir) else {
		return 0;
	};
	let mut gone = 0;
	for entry in entries.flatten() {
		let name = entry.file_name();
		if keep.contains(&name) {
			continue;
		}
		match std::fs::remove_file(entry.path()) {
			Ok(()) => {
				log::info!(
					"Dropped {} — no model names it any more.",
					name.to_string_lossy()
				);
				gone += 1;
			},
			Err(err) => warn!("Couldn't drop {} ({err}).", name.to_string_lossy()),
		}
	}
	gone
}

/// The pass's tail over the flat files: rewrite what has gone mostly
/// dead and drop the sidecars of models nothing names.
///
/// Last in the pass, on purpose: the folds above read the sidecars, and
/// a compaction moves every offset that addresses them.
///
/// Answers whether anything must reach the savefile before the box may
/// crash: a compaction, and only a compaction.
fn tidy_the_files(env: &PassEnv, db: &LockedAtomic<DB>) -> bool {
	let mut compacted = false;
	for model in [near::SIDECAR.to_string(), env.embed_model.clone()] {
		compacted |= compact_sidecar(env, db, &model);
	}
	forget_stale_sidecars(env, db);
	compacted
}

// ── clusters ──────────────────────────────────────────────────────────────────

/// The ladder's pick, and the sidecar it stands on: a household door's
/// model where its sidecar holds anything, the built-in model otherwise —
/// 0.92 was tuned against MiniLM and means something else in a static
/// embedding's space (`lanli::near::NEAR_DUP_COSINE`, measured) — plus
/// how far the picked model's floats reach on disk right now. Everything
/// [`recluster`] derives its folds from besides the facts, in one answer,
/// so [`derive_free`]'s skip can ask whether any of it moved.
fn ladder_choice(env: &PassEnv, db: &LockedAtomic<DB>) -> (String, f32, u64) {
	let (model, threshold) = {
		let db = read_db(db);
		match db.vec_index(&env.embed_model) {
			Some(v) if !v.offsets.is_empty() => (env.embed_model.clone(), COSINE_THRESHOLD),
			_ => (near::SIDECAR.to_string(), near::NEAR_DUP_COSINE),
		}
	};
	let reach = Sidecar::open(&env.vectors, &model)
		.ok()
		.map(|s| s.reach())
		.unwrap_or(0);
	(model, threshold, reach)
}

/// Has anything the ladder folds from moved since it last ran, this boot?
///
/// The folds are a pure function of the facts, the model, the threshold
/// and how far the picked model's floats reach — [`ladder_choice`] is all
/// four but the facts, and the facts only move when a sweep lands them.
/// A `None` provenance is a restart: clusters never ride the savefile, so
/// a fresh boot always folds.
fn ladder_stale(env: &PassEnv, db: &LockedAtomic<DB>) -> bool {
	let current = Some(ladder_choice(env, db));
	read_db(db).clusters_from != current
}

/// The near-dup ladder over the current facts: stems always, cosine
/// wherever the sidecar answers. Runs on every pass — a box with no model
/// still gets the free rung.
fn recluster(env: &PassEnv, db: &LockedAtomic<DB>, stats: &mut PassStats) -> bool {
	let (model, threshold, reach) = ladder_choice(env, db);
	// A model nothing was embedded under yet has no floats, and the stem
	// rung stands alone — the same answer an empty file gives, since an
	// empty file has no rows either.
	let sidecar = Sidecar::open(&env.vectors, &model).ok();

	// Snapshot the projection, then cluster without the lock.
	//
	// The hash rides as its hex here and nowhere else: `smuni::clusters`
	// names members by `&str` and answers in `String`s, so the ladder is
	// spoken to in the door format. `B3::hex` is a stack value, so this
	// costs the row's sixty-four bytes inline rather than an allocation
	// per record — at a full corpus that difference is the whole reason
	// this projection exists.
	type Row = (
		lanli::db::Hex,
		String,
		String,
		u64,
		Option<u64>,
		BTreeSet<String>,
	);
	let (rows, index) = {
		let db = read_db(db);
		let rows: Vec<Row> = db
			.facts_iter()
			.map(|(b3, f)| {
				(
					b3.hex(),
					f.kind.clone(),
					f.name.clone(),
					f.size,
					f.phash,
					f.owners.clone(),
				)
			})
			.collect();
		(rows, db.vec_index(&model).cloned())
	};
	let members: Vec<Member> = rows
		.iter()
		.map(|(b3, kind, name, size, phash, owners)| Member {
			b3,
			kind,
			name,
			size: *size,
			phash: *phash,
			owners,
		})
		.collect();
	// A file the row's offsets were not written against is nobody's
	// vectors, the same as it is for a door and for the embed queue: a
	// fold over neighbour rows would stand as this corpus's answer.
	let owned = sidecar
		.as_ref()
		.zip(index.as_ref())
		.is_some_and(|(sidecar, index)| index.generation_stands(sidecar.path()));
	let lookup = |b3: &str| -> Option<Vec<f32>> {
		if !owned {
			return None;
		}
		let (sidecar, index) = (sidecar.as_ref()?, index.as_ref()?);
		let mut row = vec![0f32; index.dim as usize];
		sidecar
			.get_into(*index.offsets.get(&b3.parse().ok()?)?, &mut row)
			.then_some(row)
	};
	let groups: Vec<BTreeSet<B3>> = clusters::cluster(&members, lookup, threshold)
		.iter()
		.map(|group| group.iter().filter_map(|b3| b3.parse().ok()).collect())
		.collect();
	stats.clusters = groups.len() as u64;
	let mut db = write_db(db);
	// The folds' provenance — what a settled sweep checks before skipping
	// the re-derivation ([`derive_free`])
	db.clusters_from = Some((model, threshold, reach));
	db.set_clusters(groups)
}

#[cfg(test)]
mod tests {
	/// The typed answer wins; prose is the fallback; nothing is nothing.
	#[test]
	fn answer_text_reads_a_tool_call_before_prose() {
		let typed = json!({ "choices": [ { "message": {
			"content": null,
			"tool_calls": [ { "function": { "name": "record_look",
				"arguments": "{\"caption\": \"a goose\"}" } } ],
		} } ] });
		assert_eq!(
			answer_text(&typed).as_deref(),
			Some("{\"caption\": \"a goose\"}")
		);
		let object = json!({ "choices": [ { "message": {
			"tool_calls": [ { "function": { "arguments": { "caption": "a goose" } } } ],
		} } ] });
		assert_eq!(
			answer_text(&object).as_deref(),
			Some("{\"caption\":\"a goose\"}")
		);
		let prose = json!({ "choices": [ { "message": { "content": "{}" } } ] });
		assert_eq!(answer_text(&prose).as_deref(), Some("{}"));
		assert_eq!(answer_text(&json!({})), None);
	}

	/// A silent big model gets room, doubling to a cap; one answer clears
	/// it — and while it's owed, the judgments don't even knock (tier 3 has
	/// its own door and never waited on this room).
	/// **P14.** The prefix test `covers` does, without the two `format!`s
	/// it used to allocate per nudged path per candidate group — and it
	/// still stops at a directory boundary, so a nudge on `a/b` never
	/// reaches `a/bcd`.
	#[test]
	fn a_nudge_reaches_a_path_its_parents_and_its_children_and_nothing_else() {
		let nudges = Nudges {
			paths: vec!["hosts/a/proj".into()],
			..Default::default()
		};
		assert!(nudges.covers("hosts/a/proj"), "itself");
		assert!(nudges.covers("hosts/a/proj/src"), "beneath it");
		assert!(nudges.covers("hosts/a"), "and the way down to it");
		assert!(
			!nudges.covers("hosts/a/projector"),
			"a name is not a folder"
		);
		assert!(!nudges.covers("hosts/b"), "nor a sibling");
		assert!(!Nudges::default().covers("hosts/a"), "nobody asked");
	}

	#[test]
	fn room_doubles_and_one_answer_clears_it() {
		let db = std::sync::Arc::new(std::sync::RwLock::new(lanli::db::DB::default()));
		assert_eq!(give_room(&db, 1000), ROOM_MIN_SECS);
		assert_eq!(db.rlock().patience.big_until, 1000 + ROOM_MIN_SECS);
		assert_eq!(give_room(&db, 2000), ROOM_MIN_SECS * 2);
		for _ in 0..20 {
			give_room(&db, 3000);
		}
		assert_eq!(db.rlock().patience.big_backoff_secs, ROOM_MAX_SECS);
		room_taken(&db);
		assert_eq!(db.rlock().patience, lanli::db::Patience::default());
	}

	/// The journal's rule reads the *same* cooldown `cached` does, so a
	/// reason the kind holds for good can never be called a loop and a
	/// reason it asks again can ([`witness::word`]).
	///
	/// **Revert proof.** With `LookSpend::cooldown`'s
	/// `look::final_refusal` arm short-circuited to `false` — everything
	/// cooling, nothing held for good — the first assertion fails:
	/// `left: Some(3600), right: None`. Run.
	#[test]
	fn the_kinds_own_rule_says_which_refusals_will_be_asked_again() {
		assert_eq!(<LookSpend as SpendKind>::cooldown(look::TOO_BIG), None);
		assert_eq!(
			<LookSpend as SpendKind>::cooldown(look::NO_PICTURE),
			Some(NO_PICTURE_TTL_SECS)
		);
		assert_eq!(
			<LookSpend as SpendKind>::cooldown(look::NOT_A_PICTURE),
			Some(judgment::REFUSAL_TTL_SECS)
		);
		assert_eq!(
			<LookSpend as SpendKind>::cooldown("the reply wasn't JSON"),
			Some(judgment::REFUSAL_TTL_SECS)
		);
		assert_eq!(<HearSpend as SpendKind>::cooldown(hear::TOO_BIG), None);
		assert_eq!(
			<HearSpend as SpendKind>::cooldown(hear::NO_EXCERPT),
			Some(judgment::REFUSAL_TTL_SECS)
		);
	}

	/// **A listen's keys say which listen and which shape.** The automatic
	/// excerpt and the whole recording are two artifacts under two keys, and
	/// the projection inherits the base's contract. Each bump is a contract
	/// change: v2 was the ten-minute excerpt (an old `lanli-hear-v1` key is a
	/// 60-second artifact, re-asked rather than read as this one), and v3 is
	/// the door (whisper.cpp's `/inference` → a `tiny-asr` transcription door),
	/// so v2's words are re-asked rather than left standing.
	#[test]
	fn a_listens_keys_say_which_listen_and_which_shape() {
		assert_eq!(transcript_key(false).to_string(), "@hear:lanli-hear-v3");
		assert_eq!(transcript_key(true).to_string(), "@hear:lanli-hear-v3:full");
		assert_eq!(text_key(false).to_string(), "@hear-text:lanli-hear-v3");
		assert_eq!(text_key(true).to_string(), "@hear-text:lanli-hear-v3:full");
		assert_ne!(transcript_key(false), transcript_key(true));
		assert_ne!(
			transcript_key(false),
			VersionString::derived("hear", "lanli-hear-v1"),
			"the ten-minute contract is not the one-minute one"
		);
		// The excerpt WAV's key names the renderer's own recipe.
		assert!(
			VersionString::derived("hear", &format!("excerpt:{}:0:600", hear::EXCERPT_VERSION))
				.to_string()
				.contains(hear::EXCERPT_VERSION)
		);
	}

	/// The count above the spend table is about *this input*, and only
	/// while it keeps failing. Two bad passes with a good answer between
	/// them are two bad moments, so the third failure is still owed the
	/// benefit of the doubt — and a day later, so is the first.
	#[test]
	fn a_stumble_with_an_answer_after_it_is_forgotten() {
		let key = &b3("a key no pass in this file ever writes");
		assert!(!stumbled(key, 100), "one is a door restarting mid-answer");
		assert!(!stumbled(key, 200), "two is that and a deploy");
		steadied(key);
		assert!(!stumbled(key, 300), "the answer put it back to the first");
		assert!(!stumbled(key, 400));
		assert!(stumbled(key, 500), "three the same way is a pattern");
		assert!(
			!stumbled(key, 600),
			"and the count starts over: nothing is refused for good by this rule"
		);
		assert!(!stumbled(key, 700), "two of the new round");
		assert!(
			!stumbled(key, 700 + STUMBLE_TTL_SECS),
			"a day later is a different bad day: the two before it are forgotten"
		);
	}

	/// Every name the pass asks the box for is a name the box's table has.
	/// A typo would resolve to nothing at all — quietly, forever, with the
	/// librarian idling and nobody able to say why.
	#[test]
	fn every_setting_the_pass_asks_for_is_in_the_table() {
		let schema = common::knobs::schema();
		// The four jobs, each a binding — a job asks a binding and nothing else
		// (`common::models::ask`).
		for name in [models::JUDGE, models::QUICK, models::HEAR, models::EMBED] {
			let knob = schema
				.of(name)
				.unwrap_or_else(|| panic!("{name} isn't a setting"));
			assert_eq!(knob.kind, common::knobs::Kind::Binding, "{name}");
		}
		for name in [
			"kurji.judgments_per_task",
			"kurji.looks_per_task",
			"kurji.hearings_per_task",
		] {
			assert!(schema.of(name).is_some(), "{name} isn't a setting");
		}
	}

	/// **Every field comes from its own binding.** The judge's row is the
	/// judgment's address and name, the quick row is the look's, the hearing
	/// row is the listen's — name and key with it — and the embedding job dials
	/// **its own row's address**, which used to be the judge's box wearing the
	/// embedding model's name.
	#[test]
	fn every_job_fills_its_fields_from_its_own_row() {
		let row = |name: &str, url: &str, key: &str| models::Row {
			name: name.into(),
			url: url.into(),
			key: key.into(),
			caps: vec![],
		};
		let env = PassEnv::over(
			Some(row("judge-1", "http://judge:9000", "")),
			Some(row("quick-1", "http://quick:9000", "")),
			Some(row("whisper-1", "http://hear:8077/inference", "sk-hear")),
			Some(row("embed-1", "http://embed:9000", "")),
		);
		assert_eq!(env.upstream.as_deref(), Some("http://judge:9000"));
		assert_eq!(env.big_model, "judge-1");
		assert_eq!(env.chat.as_deref(), Some("http://quick:9000"));
		assert_eq!(env.small_model, "quick-1");
		assert_eq!(env.hear.as_deref(), Some("http://hear:8077/inference"));
		assert_eq!(env.hear_model.as_deref(), Some("whisper-1"));
		assert_eq!(env.hear_key.as_deref(), Some("sk-hear"));
		assert_eq!(env.embed_model, "embed-1", "the vectors' identity");
		assert_eq!(
			env.embed_url.as_deref(),
			Some("http://embed:9000"),
			"the embedding row's own address, never the judge's"
		);

		// A job that asks nobody: no address, no name, and nothing to dial —
		// `Asked::None` is the ordinary *no model, no problem*.
		let none = PassEnv::over(None, None, None, None);
		assert!(none.upstream.is_none() && none.chat.is_none());
		assert!(none.hear.is_none() && none.embed_url.is_none());
		assert!(none.big_model.is_empty() && none.small_model.is_empty());
		assert!(none.embed_model.is_empty());
		assert!(none.hear_model.is_none() && none.hear_key.is_none());

		// The budgets are the table's, not a model's: the same numbers whatever
		// is bound.
		assert_eq!(
			(none.judge_budget, none.look_budget, none.hear_budget),
			(8, 64, 32)
		);
	}

	/// A lease is an answer about one cap and one content, and nothing
	/// else: a raised cap is a new question, and another hash was never
	/// asked.
	#[test]
	fn a_lease_answers_for_one_cap_and_one_content() {
		let (b3, other) = (b3("aa"), b3("bb"));
		let mut db = DB::default();
		db.remember_lease(b3, Lease {
			max: 1024,
			head: "the head".into(),
			..Default::default()
		});
		assert_eq!(
			db.lease(&b3, 1024).map(|l| l.head.as_str()),
			Some("the head")
		);
		assert_eq!(db.lease(&b3, 2048), None, "a raised cap is a new question");
		assert_eq!(db.lease(&other, 1024), None);
	}

	use std::sync::{
		Arc, RwLock,
		atomic::{AtomicUsize, Ordering},
	};

	use axum::{
		Router,
		extract::{Path, State},
		http::StatusCode,
		response::IntoResponse,
		routing::{get, post},
	};
	use common::utils::LockRecover;
	use lanli::{
		db::{
			Card, DBData, DirInfo, Facts,
			spine::{Spine, load},
		},
		labels::UP_DECAY,
	};
	use serde_json::json;

	use super::*;
	use crate::test_env::b3;

	/// What the fake upstreams count and say — the wire, observable.
	#[derive(Default)]
	struct Upstream {
		chat_calls: AtomicUsize,
		lease_calls: AtomicUsize,
		/// The chat's canned reply body (the model's `content`).
		chat_reply: RwLock<String>,
		/// b3 → bytes; a missing hash answers 413 (the lease's "too big").
		blobs: RwLock<std::collections::HashMap<String, Vec<u8>>>,
		/// …unless it is named here, where the door answers 404 instead:
		/// a record mid-GC, bytes the media never stored.
		blobs_gone: RwLock<BTreeSet<String>>,
		/// b3 → JPEG bytes; a missing hash answers 415 (not a picture).
		thumbs: RwLock<std::collections::HashMap<String, Vec<u8>>>,
		/// Chat calls that carried a picture — the look's, split from tier
		/// 2's — and the model's canned look reply.
		look_calls: AtomicUsize,
		look_reply: RwLock<String>,
		/// b3 → WAV bytes; a missing hash answers 415 (nothing to hear).
		sounds: RwLock<std::collections::HashMap<String, Vec<u8>>>,
		/// The transcriber's calls and its canned `{text}` reply.
		hear_calls: AtomicUsize,
		hear_reply: RwLock<String>,
		/// The `group:` line of every judgment asked, in the order asked —
		/// the judge queue itself, observable.
		asked: RwLock<Vec<String>>,
		/// The whole user turn of every words-look — a text's head, a
		/// track's transcript — in the order asked. `asked` above keeps one
		/// line (a group id); this keeps the input, so a cell can say *which
		/// words* a read was shown (the look's own question, observable).
		reads: RwLock<Vec<String>>,
		/// Statuses answered instead of a reply, one popped per call — how
		/// a test poisons exactly the first N questions of a kind and then
		/// watches what the queue behind them does.
		chat_statuses: RwLock<std::collections::VecDeque<u16>>,
		look_statuses: RwLock<std::collections::VecDeque<u16>>,
		hear_statuses: RwLock<std::collections::VecDeque<u16>>,
	}

	/// The next poisoned status of a kind, if the test queued one. Counted
	/// as a call either way: the box *did* take the question.
	fn poisoned(queue: &RwLock<std::collections::VecDeque<u16>>) -> Option<StatusCode> {
		let code = queue.wlock().pop_front()?;
		Some(StatusCode::from_u16(code).expect("a real status"))
	}

	async fn excerpt(
		State(up): State<Arc<Upstream>>,
		Path(b3): Path<String>,
	) -> impl IntoResponse {
		match up.sounds.rlock().get(&b3) {
			Some(bytes) => (
				StatusCode::OK,
				[(axum::http::header::CONTENT_TYPE, "audio/wav")],
				bytes.clone(),
			),
			None => (
				StatusCode::UNSUPPORTED_MEDIA_TYPE,
				[(axum::http::header::CONTENT_TYPE, "text/plain")],
				Vec::new(),
			),
		}
	}

	/// whisper.cpp's door: a multipart in, `{text}` out. The form isn't
	/// read — the reply is canned, the call is what's observed.
	async fn inference(
		State(up): State<Arc<Upstream>>,
		_body: axum::body::Bytes,
	) -> impl IntoResponse {
		up.hear_calls.fetch_add(1, Ordering::SeqCst);
		if let Some(status) = poisoned(&up.hear_statuses) {
			return (
				status,
				[(axum::http::header::CONTENT_TYPE, "text/plain")],
				"no",
			)
				.into_response();
		}
		(
			[(axum::http::header::CONTENT_TYPE, "application/json")],
			up.hear_reply.rlock().clone(),
		)
			.into_response()
	}

	async fn chat(
		State(up): State<Arc<Upstream>>,
		body: axum::Json<Value>,
	) -> axum::response::Response {
		let looking = body["messages"][1]["content"].is_array();
		let (counter, queue) = if looking {
			(&up.look_calls, &up.look_statuses)
		} else {
			(&up.chat_calls, &up.chat_statuses)
		};
		counter.fetch_add(1, Ordering::SeqCst);
		if !looking && let Some(input) = body["messages"][1]["content"].as_str() {
			let head = input.lines().next().unwrap_or_default().to_string();
			up.asked.wlock().push(head);
			up.reads.wlock().push(input.to_string());
		}
		if let Some(status) = poisoned(queue) {
			return (
				status,
				[(axum::http::header::CONTENT_TYPE, "text/plain")],
				"no",
			)
				.into_response();
		}
		let content = if looking {
			up.look_reply.rlock().clone()
		} else {
			up.chat_reply.rlock().clone()
		};
		axum::Json(json!({
			"choices": [ { "message": { "content": content } } ],
			"usage": { "total_tokens": 42 },
		}))
		.into_response()
	}

	/// Fixture embeddings: a vector keyed off the text, so tests choose
	/// geometry by choosing content.
	async fn embeddings(body: axum::Json<Value>) -> impl IntoResponse {
		let text = body["input"].as_str().unwrap_or_default();
		let vector = if text.contains("resume") {
			vec![1.0, 0.02, 0.0]
		} else if text.contains("cv") {
			vec![0.99, 0.05, 0.01]
		} else {
			vec![0.0, 1.0, 0.0]
		};
		axum::Json(json!({ "data": [ { "embedding": vector, "index": 0 } ] }))
	}

	async fn lease(
		State(up): State<Arc<Upstream>>,
		Path(b3): Path<String>,
	) -> impl IntoResponse {
		up.lease_calls.fetch_add(1, Ordering::SeqCst);
		if up.blobs_gone.rlock().contains(&b3) {
			return (StatusCode::NOT_FOUND, Vec::new());
		}
		match up.blobs.rlock().get(&b3) {
			Some(bytes) => (StatusCode::OK, bytes.clone()),
			None => (StatusCode::PAYLOAD_TOO_LARGE, Vec::new()),
		}
	}

	async fn thumb(
		State(up): State<Arc<Upstream>>,
		Path(b3): Path<String>,
	) -> impl IntoResponse {
		match up.thumbs.rlock().get(&b3) {
			Some(bytes) => (
				StatusCode::OK,
				[(axum::http::header::CONTENT_TYPE, "image/jpeg")],
				bytes.clone(),
			),
			None => (
				StatusCode::UNSUPPORTED_MEDIA_TYPE,
				[(axum::http::header::CONTENT_TYPE, "text/plain")],
				Vec::new(),
			),
		}
	}

	/// One fake box serving all four doors on an ephemeral port.
	///
	/// Same OpenAI-shaped stub as `talebox/tests/it/lanli.rs`'s
	/// `stub_upstream` (docs/dedup_2026-08-30.md 3.8): sharing one copy needs
	/// a `test-util` feature on lanli; until the stub grows, keep the two
	/// aligned by hand.
	async fn fake_box(up: Arc<Upstream>) -> String {
		let app = Router::new()
			.route("/v1/chat/completions", post(chat))
			.route("/v1/embeddings", post(embeddings))
			.route("/librarian/blob/{b3}", get(lease))
			.route("/librarian/thumb/{b3}", get(thumb))
			.route("/librarian/hear/{b3}", get(excerpt))
			.route("/inference", post(inference))
			.with_state(up);
		let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
		let addr = listener.local_addr().unwrap();
		tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
		format!("http://{addr}")
	}

	fn env_at(base: &str, dir: &std::path::Path) -> PassEnv {
		PassEnv {
			chat: Some(base.to_string()),
			upstream: Some(base.to_string()),
			small_model: "fake-small".into(),
			embed_model: "fake-embed".into(),
			// The embedding job's own door: tier 3 dials this and never the
			// judge row's address (`PassEnv::embed_url`).
			embed_url: Some(base.to_string()),
			big_model: "fake-big".into(),
			// The table's own numbers, written out: a test that read the
			// knobs would be a test of whatever this box happens to be set
			// to (`config/knobs.toml`, the librarian's three budgets).
			judge_budget: 8,
			look_budget: 64,
			hear: Some(format!("{base}/inference")),
			hear_model: None,
			hear_key: None,
			hear_budget: 32,
			blob_max: DEFAULT_BLOB_MAX,
			vectors: dir.to_path_buf(),
			media: None,
		}
	}

	/// **The mind's own input, from the fake box's own store.** Before
	/// stage 3 the pass fetched these over HTTP from kurji's
	/// librarian-only doors — `/librarian/{blob,thumb,hear}` — and these
	/// cells drove a stub server for them. The doors retired with the
	/// listener; the same bytes live in [`Upstream`]'s maps, and this is
	/// them, with the same four answers the doors gave.
	struct FakeMedia(Arc<Upstream>);

	impl crate::derive::bytes::Media for FakeMedia {
		fn bytes<'a>(&'a self, b3: &'a B3, _max: u64) -> crate::derive::bytes::Fetching<'a> {
			let hex = b3.to_string();
			// The lease door's own counter, kept where the door moved to: the
			// cells below read "how many times was the byte asked for" off
			// it, and the ask is this call now.
			self.0.lease_calls.fetch_add(1, Ordering::SeqCst);
			Box::pin(async move {
				if self.0.blobs_gone.rlock().contains(&hex) {
					return Fetch::Missing;
				}
				match self.0.blobs.rlock().get(&hex) {
					Some(bytes) => Fetch::Got {
						bytes: bytes.clone(),
						mime: "application/octet-stream".into(),
					},
					// The stub's map is the answer to "is this over the
					// cap": an absent hash is the 413 the lease gave.
					None => Fetch::TooBig,
				}
			})
		}

		fn thumb<'a>(&'a self, b3: &'a B3, _max: u32) -> crate::derive::bytes::Fetching<'a> {
			let hex = b3.to_string();
			Box::pin(async move {
				match self.0.thumbs.rlock().get(&hex) {
					// The cap the door used to hold for us: past it there is no
					// picture to hand a model, and the kind names that refusal
					// ([`look::TOO_BIG`] — not "no picture", which is a
					// different fact about the content).
					Some(bytes) if bytes.len() > look::THUMB_BYTES_MAX => Fetch::TooBig,
					Some(bytes) => Fetch::Got {
						bytes: bytes.clone(),
						mime: "image/jpeg".into(),
					},
					None => Fetch::Wrong,
				}
			})
		}

		fn hear<'a>(
			&'a self,
			b3: &'a B3,
			_offset: u32,
			_secs: u32,
		) -> crate::derive::bytes::Fetching<'a> {
			let hex = b3.to_string();
			Box::pin(async move {
				match self.0.sounds.rlock().get(&hex) {
					Some(bytes) => Fetch::Got {
						bytes: bytes.clone(),
						mime: "audio/wav".into(),
					},
					None => Fetch::Wrong,
				}
			})
		}
	}

	/// [`FakeMedia`], ready to hand a pass.
	fn fake_media(up: &Arc<Upstream>) -> Arc<dyn crate::derive::bytes::Media> {
		Arc::new(FakeMedia(up.clone()))
	}

	const LOOKED: &str = r#"{"caption": "A paddle boat floats on a lake in front of a bridge in a park.", "tags": ["lake","bridge","paddle boat","park","trees","people","water","nature"], "people": 30, "text": null, "when": "1990s", "kind": "photo"}"#;

	fn scratch(name: &str) -> std::path::PathBuf {
		// This process's own home, emptied, before the first `knobs::record`:
		// the pass's dials land in `<home>/knobs.state.json`, and under
		// `cargo test` that home is the developer's dev lane unless the test
		// takes its own. The scratch folder below stays in the temp dir.
		common::test_env::own_home();
		let dir =
			std::env::temp_dir().join(format!("lanli_pass_{name}_{}", std::process::id()));
		std::fs::remove_dir_all(&dir).ok();
		std::fs::create_dir_all(&dir).unwrap();
		dir
	}

	fn fact(kind: &str, name: &str, size: u64) -> Facts {
		Facts {
			kind: kind.into(),
			name: name.into(),
			size,
			owners: ["anna".to_string()].into(),
			..Default::default()
		}
	}

	/// A dropped file: stamped, in the gallery, undated.
	fn dropped(kind: &str, name: &str, drop: &str, created: u64) -> Facts {
		Facts {
			created,
			arrived: "drop".into(),
			drop: drop.into(),
			..fact(kind, name, 100)
		}
	}

	/// An ambiguous dir: n unconfident (mtime-dated, unlabeled) text files.
	fn seeded_dir(prefix: &str, n: usize) -> (BTreeMap<B3, Facts>, DirInfo) {
		let mut facts = BTreeMap::new();
		let mut info = DirInfo {
			subdirs: 0,
			total_files: n as u64,
			..Default::default()
		};
		for i in 0..n {
			let b3 = b3(&format!("{prefix}{i:x}"));
			let name = format!("{prefix}_{i}.txt");
			facts.insert(b3, fact("text", &name, 100 + i as u64));
			info.files.insert(b3);
		}
		(facts, info)
	}

	/// The judgments are the question in most tests here; the embeddings
	/// would lease every text and muddy the counts, so they're off.
	fn no_embeddings(db: &LockedAtomic<DB>) { db.wlock().patience.no_embeddings = true; }

	fn db_with(dirs: Vec<(&str, usize)>) -> LockedAtomic<DB> {
		let mut db = DB::default();
		db.patience.no_embeddings = true;
		let mut all_facts = BTreeMap::new();
		let mut all_dirs = BTreeMap::new();
		for (path, n) in dirs {
			let prefix = path.rsplit('/').next().unwrap();
			let (facts, info) = seeded_dir(prefix, n);
			all_facts.extend(facts);
			all_dirs.insert(path.to_string(), info);
		}
		db.replace_facts(all_facts);
		db.set_dirs(all_dirs);
		Arc::new(RwLock::new(db))
	}

	/// The judgment a group stands on right now, by id.
	fn judgment_of_group(db: &DB, id: &str) -> Option<Judgment> {
		let g = db.groups().get(id)?;
		db.group_judgment(g).cloned()
	}

	const GOOD: &str = r#"{"what": "scans of tax letters", "shelf": "keep", "label": "home/taxes", "confidence": 0.9, "reason": "Scans of tax letters."}"#;

	const SYSTEM: &str = r#"{"what": "a Go project checkout", "shelf": "system", "confidence": 0.85, "reason": "A Go project checkout."}"#;

	/// No "ask" exists any more — an undated pile just describes itself
	/// humbly: a low confidence and an era guess, never a question.
	const LOW_CONFIDENCE: &str = r#"{"what": "a pile of scans with no date", "shelf": "keep", "when_guess": "1990s", "confidence": 0.3, "reason": "No date anywhere."}"#;

	#[tokio::test]
	async fn the_budget_stops_the_calls_and_the_next_sweep_resumes() {
		let up = Arc::new(Upstream {
			chat_reply: RwLock::new(GOOD.into()),
			..Default::default()
		});
		let base = fake_box(up.clone()).await;
		let source = fake_media(&up);
		let dir = scratch("budget");
		let mut env = env_at(&base, &dir);
		env.chat = None; // the judgments alone
		env.judge_budget = 2;
		let db = db_with(vec![
			("hosts/a/one", 3),
			("hosts/a/two", 4),
			("hosts/a/three", 5),
		]);
		let client = reqwest::Client::new();

		let (p, moved) = pass_once(&env, &*source, &client, &db, &Nudges::default()).await;
		assert_eq!(p.judge_calls, 2, "the budget is the wall: {p:?}");
		assert_eq!(p.judge_budget, 2, "…and status shows it");
		assert_eq!(up.chat_calls.load(Ordering::SeqCst), 2);
		assert!(moved, "two described dirs render as label facets");
		assert_eq!(db.rlock().judgments_len(), 2);

		// The next sweep's pass: the third dir gets its call, the first
		// two stand on what they were judged — zero tokens
		let (p, ..) = pass_once(&env, &*source, &client, &db, &Nudges::default()).await;
		assert_eq!(
			(p.judge_calls, p.judge_hits),
			(1, 2),
			"resumed, cached: {p:?}"
		);
		assert_eq!(up.chat_calls.load(Ordering::SeqCst), 3);
		assert_eq!(db.rlock().judgments_len(), 3);

		// A third pass re-derives nothing at all
		let (p, moved) = pass_once(&env, &*source, &client, &db, &Nudges::default()).await;
		assert_eq!((p.judge_calls, p.judge_hits), (0, 3));
		assert!(!moved, "same judgments, same facets");

		// …and the labels render, scoped to the owner
		let facets = db.rlock().facet("anna", "label/home/taxes").unwrap();
		assert_eq!(facets["files"].as_array().unwrap().len(), 12);
		let nobody = db.rlock().facet("bob", "label/home/taxes").unwrap();
		assert_eq!(nobody["files"].as_array().unwrap().len(), 0);
		std::fs::remove_dir_all(&dir).ok();
	}

	/// The rule: one new file re-asks nothing; a fifth more, or something
	/// told, does.
	#[tokio::test]
	async fn a_judged_group_stands_until_the_rule_says_otherwise() {
		let up = Arc::new(Upstream {
			chat_reply: RwLock::new(GOOD.into()),
			..Default::default()
		});
		let base = fake_box(up.clone()).await;
		let source = fake_media(&up);
		let dir = scratch("rule");
		let mut env = env_at(&base, &dir);
		env.chat = None;
		let db = db_with(vec![("hosts/a/taxes", 10)]);
		let client = reqwest::Client::new();
		let (p, ..) = pass_once(&env, &*source, &client, &db, &Nudges::default()).await;
		assert_eq!(p.judge_calls, 1);

		// One more file lands in the dir: the label covers it, no call
		let grow = |db: &LockedAtomic<DB>, n: usize| {
			let mut db = db.wlock();
			let mut facts: BTreeMap<B3, Facts> =
				db.facts_iter().map(|(b, f)| (*b, f.clone())).collect();
			let mut dirs = db.dirs().clone();
			let info = dirs.get_mut("hosts/a/taxes").unwrap();
			for i in 0..n {
				let b3 = b3(&format!("new{i:x}"));
				let name = format!("new_{i}.txt");
				facts.insert(b3, fact("text", &name, 500));
				info.files.insert(b3);
			}
			db.replace_facts(facts);
			db.set_dirs(dirs);
		};
		grow(&db, 1);
		let (p, ..) = pass_once(&env, &*source, &client, &db, &Nudges::default()).await;
		assert_eq!(
			(p.judge_calls, p.judge_hits),
			(0, 1),
			"one file is nothing: {p:?}"
		);
		assert_eq!(
			db.rlock().facet("anna", "label/home/taxes").unwrap()["files"]
				.as_array()
				.unwrap()
				.len(),
			11,
			"the standing label covers the newcomer"
		);
		// A fifth more: re-asked
		grow(&db, 2);
		let (p, ..) = pass_once(&env, &*source, &client, &db, &Nudges::default()).await;
		assert_eq!(p.judge_calls, 1, "a fifth more re-asks: {p:?}");
		// Someone said something: re-asked
		{
			let mut db = db.wlock();
			let b3 = *db.facts_iter().next().unwrap().0;
			db.tell("anna", &[b3], "these are the apartment papers", 5)
				.unwrap();
		}
		let (p, ..) = pass_once(&env, &*source, &client, &db, &Nudges::default()).await;
		assert_eq!(p.judge_calls, 1, "a told text re-asks: {p:?}");
		let (p, ..) = pass_once(&env, &*source, &client, &db, &Nudges::default()).await;
		assert_eq!(
			(p.judge_calls, p.judge_hits),
			(0, 1),
			"and then it stands again"
		);
		std::fs::remove_dir_all(&dir).ok();
	}

	#[tokio::test]
	async fn a_malformed_reply_is_a_named_refusal_cached_briefly() {
		let up = Arc::new(Upstream {
			chat_reply: RwLock::new("This looks like tax documents to me!".into()),
			..Default::default()
		});
		let base = fake_box(up.clone()).await;
		let source = fake_media(&up);
		let dir = scratch("refusal");
		let mut env = env_at(&base, &dir);
		env.chat = None;
		let db = db_with(vec![("hosts/a/mess", 3)]);
		let client = reqwest::Client::new();

		let (p, ..) = pass_once(&env, &*source, &client, &db, &Nudges::default()).await;
		assert_eq!((p.judge_calls, p.judge_refusals), (1, 1));
		{
			let db = db.rlock();
			assert_eq!(db.judgments_len(), 1, "the refusal is a cache row");
			let then = &db.judged()["hosts/a/mess"];
			let j = db.judgment(&then.answered().unwrap()).unwrap();
			assert_eq!(j.refused(), Some("the reply wasn't JSON"), "named");
			assert_eq!(j.topic(), None, "never a made-up label");
			assert!(judgment_of_group(&db, "hosts/a/mess").is_none());
		}

		// The next sweep doesn't re-ask — the refusal is fresh
		let (p, ..) = pass_once(&env, &*source, &client, &db, &Nudges::default()).await;
		assert_eq!((p.judge_calls, p.judge_refusals), (0, 0));
		assert_eq!(
			up.chat_calls.load(Ordering::SeqCst),
			1,
			"asked exactly once"
		);

		// …but a *stale* refusal is askable again (and the model has
		// meanwhile learned manners)
		{
			let mut db = db.wlock();
			let key = db.judged()["hosts/a/mess"].answered().unwrap();
			let mut stale = db.judgment(&key).unwrap().clone();
			stale.when = 1; // 1970 called
			db.remember(key, stale);
			*up.chat_reply.wlock() = GOOD.into();
		}
		let (p, ..) = pass_once(&env, &*source, &client, &db, &Nudges::default()).await;
		assert_eq!(
			p.judge_calls, 1,
			"stale refusals become questions again: {p:?}"
		);
		assert!(db.rlock().facet("anna", "label/home/taxes").is_ok());
		std::fs::remove_dir_all(&dir).ok();
	}

	/// **C7 — and P3's proof.** The queue's own order, pinned.
	///
	/// It used to sort nudged > churn > standing > *then* depth, which put
	/// a churny parent behind its own quiet children: a `shelf: system` on
	/// the parent then landed after the children had already been asked,
	/// and the cover it exists to give was worth nothing. Depth decides
	/// inside each partition now.
	///
	/// The same assertion is what says P3 changed nothing: computing the
	/// cheap marks before the expensive `canonical_input` moves *when*
	/// work is done, never *what* is queued or in which order.
	#[tokio::test]
	async fn the_queue_asks_parents_before_children_and_the_nudge_still_jumps_it() {
		let up = Arc::new(Upstream {
			chat_reply: RwLock::new(GOOD.into()),
			..Default::default()
		});
		let base = fake_box(up.clone()).await;
		let source = fake_media(&up);
		let dir = scratch("queue_order");
		let mut env = env_at(&base, &dir);
		env.chat = None;
		let db = db_with(vec![
			("hosts/a/proj", 2),
			("hosts/a/proj/src", 1),
			("hosts/a/proj/doc", 1),
			("hosts/b/notes", 1),
		]);
		// The parent is the busy one — a build rewriting its own output —
		// and used to sort behind both of its quiet children because of it
		db.wlock().mark_churn(get_secs());
		{
			let mut db = db.wlock();
			let mut dirs = db.dirs().clone();
			let proj = dirs.get_mut("hosts/a/proj").unwrap();
			let gone = proj.files.iter().next().cloned().unwrap();
			proj.files.remove(&gone);
			proj.total_files -= 1;
			db.set_dirs(dirs);
		}
		db.wlock().mark_churn(get_secs());

		let client = reqwest::Client::new();
		let (p, ..) = pass_once(&env, &*source, &client, &db, &Nudges::default()).await;
		assert_eq!(p.judge_calls, 4, "{p:?}");
		let heads = |up: &Upstream| -> Vec<String> {
			up.asked
				.rlock()
				.iter()
				.map(|line| {
					line
						.trim_start_matches("group: dir ")
						.split(' ')
						.next()
						.unwrap_or_default()
						.to_string()
				})
				.collect()
		};
		assert_eq!(
			heads(&up),
			[
				"hosts/b/notes",
				"hosts/a/proj",
				"hosts/a/proj/doc",
				"hosts/a/proj/src",
			],
			"every parent before any child, and inside one depth the quiet \
			 before the churny — the busy parent used to sort behind its own \
			 children, which is where the system cover went to waste"
		);

		// …and the nudge is still a partition of its own, ahead of depth:
		// what a person is looking at is asked first, parent or not.
		up.asked.wlock().clear();
		db.wlock().judged_mut().clear();
		let looking = Nudges {
			paths: vec!["hosts/a/proj/src".into()],
			..Default::default()
		};
		let (p, ..) = pass_once(&env, &*source, &client, &db, &looking).await;
		assert_eq!(p.judge_calls, 0, "every answer is cached: {p:?}");
		assert!(up.asked.rlock().is_empty());
		std::fs::remove_dir_all(&dir).ok();
	}

	/// **R1.** A household box answers 400 to a pile that overflows its
	/// context window — and the queue hands it the *biggest* pile first,
	/// so the one question it can never take used to be the one that
	/// poisoned every judgment behind it: nothing cached, `judged`
	/// untouched, the patience doubling to four hours, forever. A 4xx is
	/// the door saying *this question* is wrong, so it earns a named
	/// refusal of its own and the next pile gets asked in the same pass.
	#[tokio::test]
	async fn a_pile_the_big_model_wont_take_is_refused_and_the_next_one_is_judged() {
		let up = Arc::new(Upstream {
			chat_reply: RwLock::new(GOOD.into()),
			chat_statuses: RwLock::new([400].into()),
			..Default::default()
		});
		let base = fake_box(up.clone()).await;
		let source = fake_media(&up);
		let dir = scratch("judge_400");
		let mut env = env_at(&base, &dir);
		env.chat = None;
		// Eight files against three: the big one sorts first and 400s
		let db = db_with(vec![("hosts/a/huge", 8), ("hosts/a/small", 3)]);
		let client = reqwest::Client::new();

		let (p, ..) = pass_once(&env, &*source, &client, &db, &Nudges::default()).await;
		assert_eq!(
			(p.judge_calls, p.judge_refusals),
			(2, 1),
			"the refused pile costs one call and the next one still gets its turn: {p:?}"
		);
		{
			let db = db.rlock();
			let then = &db.judged()["hosts/a/huge"];
			let j = db.judgment(&then.answered().unwrap()).unwrap();
			assert_eq!(
				j.refused(),
				Some("the big model wouldn't take this one (400 Bad Request)"),
				"named, and a person can read which status it was"
			);
			assert!(
				judgment_of_group(&db, "hosts/a/small").is_some(),
				"the pile behind it was judged in the very same pass"
			);
			assert_eq!(
				db.patience.big_until, 0,
				"a 4xx is not the box being unwell: no room owed"
			);
		}

		// The refusal is fresh, so the next sweep asks neither of them
		let (p, ..) = pass_once(&env, &*source, &client, &db, &Nudges::default()).await;
		assert_eq!((p.judge_calls, p.judge_refusals), (0, 0), "{p:?}");
		std::fs::remove_dir_all(&dir).ok();
	}

	/// The other half of the same policy: a **5xx** is the door saying
	/// *it* is unwell, not that this pile is bad. Nothing is refused,
	/// room is owed, and the whole queue waits for the next sweep.
	#[tokio::test]
	async fn a_big_model_that_is_unwell_earns_room_and_refuses_nothing() {
		let up = Arc::new(Upstream {
			chat_reply: RwLock::new(GOOD.into()),
			chat_statuses: RwLock::new([500].into()),
			..Default::default()
		});
		let base = fake_box(up.clone()).await;
		let source = fake_media(&up);
		let dir = scratch("judge_500");
		let mut env = env_at(&base, &dir);
		env.chat = None;
		let db = db_with(vec![("hosts/a/huge", 8), ("hosts/a/small", 3)]);
		let client = reqwest::Client::new();

		let (p, ..) = pass_once(&env, &*source, &client, &db, &Nudges::default()).await;
		assert_eq!(
			(p.judge_calls, p.judge_refusals),
			(1, 0),
			"one try, then the queue waits: {p:?}"
		);
		{
			let db = db.rlock();
			assert_eq!(db.judgments_len(), 0, "an unwell door teaches nothing");
			assert!(db.judged().is_empty());
			assert!(db.patience.big_until > 0, "room owed, doubling");
		}
		std::fs::remove_dir_all(&dir).ok();
	}

	/// **R1's own 5xx half** — one policy, so the rule above the table
	/// holds at the big model's door too. A pile the box is unwell about
	/// *every single time* is not the box having a bad minute, and the
	/// queue hands back the biggest pile first, so it is exactly the one
	/// that poisons every judgment behind it. After [`STUMBLES_MAX`] tries
	/// it cools off by name and the pile behind it is finally asked.
	#[tokio::test]
	async fn a_pile_that_fails_every_time_cools_off_and_the_next_one_is_judged() {
		let up = Arc::new(Upstream {
			chat_reply: RwLock::new(GOOD.into()),
			chat_statuses: RwLock::new([500, 500, 500].into()),
			..Default::default()
		});
		let base = fake_box(up.clone()).await;
		let source = fake_media(&up);
		let dir = scratch("judge_500_stall");
		let mut env = env_at(&base, &dir);
		env.chat = None;
		// Six files against two: the stubborn one sorts first and 500s
		let db = db_with(vec![("hosts/a/stubborn", 6), ("hosts/a/quiet", 2)]);
		let client = reqwest::Client::new();

		for pass in 1..=2 {
			let (p, ..) = pass_once(&env, &*source, &client, &db, &Nudges::default()).await;
			assert_eq!(
				(p.judge_calls, p.judge_refusals),
				(1, 0),
				"pass {pass}: one try, then the queue waits: {p:?}"
			);
			assert_eq!(
				db.rlock().judgments_len(),
				0,
				"below the count, an unwell door still teaches nothing"
			);
			// The room the box asked for is the sweep's to wait out; a test
			// that slept it would be a test of `give_room`.
			db.wlock().patience.big_until = 0;
		}

		let (p, ..) = pass_once(&env, &*source, &client, &db, &Nudges::default()).await;
		assert_eq!(
			(p.judge_calls, p.judge_refusals),
			(2, 1),
			"the third try cools the pile off and the next one is asked: {p:?}"
		);
		{
			let db = db.rlock();
			let then = &db.judged()["hosts/a/stubborn"];
			assert_eq!(
				db.judgment(&then.answered().unwrap()).unwrap().refused(),
				Some("the big model kept failing on this one (500 Internal Server Error)"),
				"named, and a person can read which status it kept saying"
			);
			assert!(
				judgment_of_group(&db, "hosts/a/quiet").is_some(),
				"the pile behind it was judged in the very same pass"
			);
		}
		std::fs::remove_dir_all(&dir).ok();
	}

	/// **N5 — the same stall wearing a 200.** The spend table is written
	/// in status codes, so a door that answers *well* and hands back
	/// something that was never a reply falls off the end of it: nothing
	/// cached, no give-up counted, the pass abandoned — and the queue is
	/// deterministic, so the very same pile leads it again next sweep,
	/// forever. Counted like any other give-up, it cools off by name after
	/// [`STUMBLES_MAX`] and the pile behind it is finally asked.
	#[tokio::test]
	async fn a_pile_the_model_only_garbles_cools_off_and_the_next_one_is_judged() {
		let up = Arc::new(Upstream {
			chat_reply: RwLock::new(GOOD.into()),
			// 200s whose body is `no` — a status the table calls fine, and
			// an answer nothing can read
			chat_statuses: RwLock::new([200, 200, 200].into()),
			..Default::default()
		});
		let base = fake_box(up.clone()).await;
		let source = fake_media(&up);
		let dir = scratch("judge_garbled_stall");
		let mut env = env_at(&base, &dir);
		env.chat = None;
		// Six files against two: the garbling one sorts first
		let db = db_with(vec![("hosts/a/garbled", 6), ("hosts/a/plain", 2)]);
		let client = reqwest::Client::new();

		for pass in 1..=2 {
			let (p, ..) = pass_once(&env, &*source, &client, &db, &Nudges::default()).await;
			assert_eq!(
				(p.judge_calls, p.judge_refusals),
				(1, 0),
				"pass {pass}: one try, then the queue waits: {p:?}"
			);
			assert_eq!(
				db.rlock().judgments_len(),
				0,
				"below the count, a garbling door still teaches nothing"
			);
		}

		let (p, ..) = pass_once(&env, &*source, &client, &db, &Nudges::default()).await;
		assert_eq!(
			(p.judge_calls, p.judge_refusals),
			(2, 1),
			"the third try cools the pile off and the next one is asked: {p:?}"
		);
		{
			let db = db.rlock();
			let then = &db.judged()["hosts/a/garbled"];
			assert_eq!(
				db.judgment(&then.answered().unwrap()).unwrap().refused(),
				Some("the big model kept answering this one with nothing readable"),
				"named — and no status to blame, because the status was fine"
			);
			assert!(
				judgment_of_group(&db, "hosts/a/plain").is_some(),
				"the pile behind it was judged in the very same pass"
			);
		}
		std::fs::remove_dir_all(&dir).ok();
	}

	/// **C3.** "What a person already saw stays." A refusal used to be
	/// written into `judged.key` itself, and `group_judgment` wants an
	/// answer that isn't refused — so the description a person was
	/// looking at vanished from the facets for an hour and a budget,
	/// because a model had gone strange for one reply. The refusal rides
	/// beside the standing key now.
	#[tokio::test]
	async fn a_refusal_holds_the_asking_back_and_leaves_the_placard_standing() {
		let up = Arc::new(Upstream {
			chat_reply: RwLock::new(GOOD.into()),
			..Default::default()
		});
		let base = fake_box(up.clone()).await;
		let source = fake_media(&up);
		let dir = scratch("refusal_render");
		let mut env = env_at(&base, &dir);
		env.chat = None;
		let db = db_with(vec![("hosts/a/taxes", 3)]);
		let client = reqwest::Client::new();

		let (p, ..) = pass_once(&env, &*source, &client, &db, &Nudges::default()).await;
		assert_eq!(p.judge_calls, 1, "{p:?}");
		let good = db.rlock().judged()["hosts/a/taxes"].key.clone();
		assert!(db.rlock().facet("anna", "label/home/taxes").is_ok());

		// A person says something, which is a new question — and the model
		// answers it with prose
		db.wlock()
			.told_mut()
			.insert("t1".into(), lanli::told::Told {
				id: "t1".into(),
				group: Some("hosts/a/taxes".into()),
				text: "these are the 2019 letters".into(),
				by: "anna".into(),
				when: 500,
				..Default::default()
			});
		*up.chat_reply.wlock() = "Sure! Here you go.".into();
		let (p, ..) = pass_once(&env, &*source, &client, &db, &Nudges::default()).await;
		assert_eq!((p.judge_calls, p.judge_refusals), (1, 1), "{p:?}");
		{
			let db = db.rlock();
			let then = &db.judged()["hosts/a/taxes"];
			assert_eq!(then.key, good, "the standing key never moved");
			assert!(
				!then.refused_key.is_empty(),
				"and the refusal is remembered"
			);
			assert_eq!(
				db.judgment(&then.refusal().unwrap()).unwrap().refused(),
				Some("the reply wasn't JSON"),
				"named"
			);
			assert_eq!(
				judgment_of_group(&db, "hosts/a/taxes")
					.as_ref()
					.and_then(|j| j.topic().map(str::to_string))
					.as_deref(),
				Some("home/taxes"),
				"the description a person can see is still there"
			);
			assert!(
				db.facet("anna", "label/home/taxes").is_ok(),
				"and so is the facet it renders"
			);
		}

		// Fresh refusal: the question waits, and the placard keeps standing
		let (p, ..) = pass_once(&env, &*source, &client, &db, &Nudges::default()).await;
		assert_eq!((p.judge_calls, p.judge_refusals), (0, 0), "{p:?}");
		assert!(db.rlock().facet("anna", "label/home/taxes").is_ok());
		std::fs::remove_dir_all(&dir).ok();
	}

	/// **C1, end to end.** Five words about a pile fill
	/// [`judge::TOLD_CAP`]. The sixth used to be ignored *for good*: it
	/// displaced the oldest inside `canonical_input` — a different
	/// question, a different cache key — while the rule, comparing a
	/// capped count of five against a capped count of five, skipped the
	/// group before the cache was ever consulted. The mark sees it.
	#[tokio::test]
	async fn a_sixth_word_about_a_pile_is_judged_and_not_swallowed_by_the_cap() {
		let up = Arc::new(Upstream {
			chat_reply: RwLock::new(GOOD.into()),
			..Default::default()
		});
		let base = fake_box(up.clone()).await;
		let source = fake_media(&up);
		let dir = scratch("told_cap");
		let mut env = env_at(&base, &dir);
		env.chat = None;
		let db = db_with(vec![("hosts/a/mess", 3)]);
		let word = |id: &str, when: u64, text: &str| lanli::told::Told {
			id: id.into(),
			group: Some("hosts/a/mess".into()),
			text: text.into(),
			by: "anna".into(),
			when,
			..Default::default()
		};
		for i in 0..judge::TOLD_CAP {
			let id = format!("t{i}");
			let row = word(&id, 100 + i as u64, &format!("word {i}"));
			db.wlock().told_mut().insert(id, row);
		}
		let client = reqwest::Client::new();

		let (p, ..) = pass_once(&env, &*source, &client, &db, &Nudges::default()).await;
		assert_eq!(p.judge_calls, 1, "{p:?}");
		let (five, mark) = {
			let db = db.rlock();
			let then = &db.judged()["hosts/a/mess"];
			let g = db.groups().get("hosts/a/mess").unwrap();
			let texts = judge::told_texts(&db, &g.id, &g.members);
			assert_eq!(texts.len(), judge::TOLD_CAP, "the cap is full");
			assert_eq!(then.told, judge::TOLD_CAP as u64);
			(texts, then.told_mark)
		};
		assert_ne!(mark, 0, "the mark rode the judgment");

		// Nothing said: the same question, answered from the cache
		let (p, ..) = pass_once(&env, &*source, &client, &db, &Nudges::default()).await;
		assert_eq!((p.judge_calls, p.judge_hits), (0, 1), "{p:?}");

		// The sixth word — newest, so it displaces the oldest of the five.
		// The count cannot move; the words did.
		db.wlock().told_mut().insert(
			"t9".into(),
			word("t9", 999, "actually these are the lake trip receipts"),
		);
		{
			let db = db.rlock();
			let g = db.groups().get("hosts/a/mess").unwrap();
			let texts = judge::told_texts(&db, &g.id, &g.members);
			assert_eq!(texts.len(), judge::TOLD_CAP, "still five");
			assert_ne!(texts, five, "and a different five");
		}
		let (p, ..) = pass_once(&env, &*source, &client, &db, &Nudges::default()).await;
		assert_eq!(
			p.judge_calls, 1,
			"the person's words reach the librarian past the cap: {p:?}"
		);
		assert_eq!(up.chat_calls.load(Ordering::SeqCst), 2);
		assert_ne!(
			db.rlock().judged()["hosts/a/mess"].told_mark,
			mark,
			"and the memory moved with them"
		);
		std::fs::remove_dir_all(&dir).ok();
	}

	/// **An answer under an older version is not read.** A group whose
	/// canonical input was answered under `lanli-judge-v2` — and has no
	/// `Judged` memory of its own — is asked again like any other: the
	/// version bump is a clean cut, not a borrow.
	#[tokio::test]
	async fn a_v2_answer_is_not_borrowed_after_the_version_bump() {
		let up = Arc::new(Upstream {
			chat_reply: RwLock::new(GOOD.into()),
			..Default::default()
		});
		let base = fake_box(up.clone()).await;
		let source = fake_media(&up);
		let dir = scratch("v2_stands");
		let mut env = env_at(&base, &dir);
		env.chat = None;
		let db = db_with(vec![("hosts/a/taxes", 4)]);
		// Seed a v2-keyed answer for this exact group — with no `Judged`
		// entry, the only path that could find it was the version fallback.
		let key_v2 = {
			let db = db.rlock();
			let g = db.groups().get("hosts/a/taxes").unwrap().clone();
			let input = judge::canonical_input(&db, &g, None);
			judge::input_hash_versioned("lanli-judge-v2", &input)
		};
		db.wlock().remember(key_v2, Judgment {
			model: "old".into(),
			output: json!({
				"what": "an old description", "shelf": "keep",
				"label": "old/standing", "confidence": 0.9,
				"reason": "An old description.",
			}),
			tokens: 1,
			when: 5,
		});
		let client = reqwest::Client::new();

		let (p, ..) = pass_once(&env, &*source, &client, &db, &Nudges::default()).await;
		assert_eq!(
			p.judge_calls, 1,
			"the old key does not answer; the group is asked: {p:?}"
		);
		assert_eq!(
			up.chat_calls.load(Ordering::SeqCst),
			1,
			"the box was asked the current question"
		);
		{
			let db = db.rlock();
			let g = db.groups().get("hosts/a/taxes").unwrap();
			let j = db.group_judgment(g).expect("the fresh answer stands");
			assert_eq!(j.topic(), Some("home/taxes"), "the fresh answer, not v2's");
		}
		let facet = db.rlock().facet("anna", "label/home/taxes").unwrap();
		assert_eq!(
			facet["files"].as_array().unwrap().len(),
			4,
			"and it renders: {facet}"
		);
		assert!(
			db.rlock().facet("anna", "label/old/standing").is_err(),
			"the v2 answer's label is not read"
		);
		std::fs::remove_dir_all(&dir).ok();
	}

	/// The librarian may describe a pile as `shelf: system` — and that
	/// covers the place whole: nothing beneath is separately described,
	/// nothing beneath ever rides a label facet. The old root-leave guard
	/// retired with the pen it protected (`docs/lanli.md`, seam 2) — a
	/// system shelf at a machine's own root covers exactly as freely as
	/// one three folders deep; nothing needs a person's yes first.
	#[tokio::test]
	async fn a_system_shelf_covers_its_whole_subtree_with_nobody_asked() {
		let up = Arc::new(Upstream {
			chat_reply: RwLock::new(SYSTEM.into()),
			..Default::default()
		});
		let base = fake_box(up.clone()).await;
		let source = fake_media(&up);
		let dir = scratch("system_shelf");
		let mut env = env_at(&base, &dir);
		env.chat = None;
		// The machine's own root (depth 2 — exactly what used to trip the
		// root-leave guard) and a checkout two folders under it
		let db = db_with(vec![("hosts/a", 3), ("hosts/a/code/proj", 3)]);
		let client = reqwest::Client::new();

		let (p, ..) = pass_once(&env, &*source, &client, &db, &Nudges::default()).await;
		assert_eq!(
			p.judge_calls, 1,
			"the root's system shelf covers the checkout too, same pass: {p:?}"
		);
		{
			let db = db.rlock();
			let root = db.groups().get("hosts/a").unwrap();
			let j = db.group_judgment(root).unwrap();
			assert_eq!(j.shelf(), Some(judge::Shelf::System));
			assert!(
				judgment_of_group(&db, "hosts/a/code/proj").is_none(),
				"a dir inside a system place is never separately described"
			);
			assert!(db.facet("anna", "label/home/taxes").is_err());
		}

		// The next pass re-asks nothing: a system shelf is a cached,
		// named judgment, standing until the rule says otherwise
		let (p, ..) = pass_once(&env, &*source, &client, &db, &Nudges::default()).await;
		assert_eq!((p.judge_calls, p.judge_hits), (0, 1), "{p:?}");
		assert_eq!(up.chat_calls.load(Ordering::SeqCst), 1);
		std::fs::remove_dir_all(&dir).ok();
	}

	/// A drop of undated scans describes itself humbly — an era guess and a
	/// low confidence, never a question, never a card — and a drop of
	/// several things still splits into parts, each with its own placard.
	#[tokio::test]
	async fn a_drop_of_undated_scans_describes_itself_and_a_split_yields_parts() {
		let up = Arc::new(Upstream {
			chat_reply: RwLock::new(LOW_CONFIDENCE.into()),
			..Default::default()
		});
		let base = fake_box(up.clone()).await;
		let source = fake_media(&up);
		let dir = scratch("drop");
		let mut env = env_at(&base, &dir);
		env.chat = None;
		let mut db = DB::default();
		let mut facts = BTreeMap::new();
		for (i, name) in ["Scan-026.jpg", "Scan-027.jpg", "Scan-028.jpg"]
			.iter()
			.enumerate()
		{
			facts.insert(
				b3(&format!("{i}a")),
				dropped("image", name, "drop_one", 1000 + i as u64),
			);
		}
		facts.insert(b3("bb"), dropped("text", "notes.txt", "drop_two", 5000));
		facts.insert(b3("cc"), dropped("image", "IMG_1.jpg", "drop_two", 5001));
		db.replace_facts(facts);
		let db = Arc::new(RwLock::new(db));
		no_embeddings(&db);
		let client = reqwest::Client::new();

		let (p, ..) = pass_once(&env, &*source, &client, &db, &Nudges::default()).await;
		assert_eq!(p.judge_calls, 2, "one call per drop: {p:?}");
		{
			let db = db.rlock();
			let g = db.groups().get("drop/drop_one").unwrap();
			let j = db.group_judgment(g).unwrap();
			assert_eq!(j.when_guess(), Some("1990s"));
			assert_eq!(j.what().as_deref(), Some("a pile of scans with no date"));
			assert!(
				j.confidence().unwrap() < judge::LABEL_CONFIDENCE,
				"humble, not sure — and never a question"
			);
			assert!(
				db.facet("anna", "label/home/taxes").is_err(),
				"nothing filed anywhere"
			);
			for f in db.facts_iter().map(|(_, f)| f) {
				assert_eq!(
					f.source,
					smuni::rules::DateSource::Mtime,
					"a guess never dates"
				);
			}
		}

		// The second drop is two things: told so, the model splits it, each
		// part its own placard, claimed by row — the listing sorts by name,
		// so IMG_1.jpg is row 1 and notes.txt row 2 (a nudge alone re-asks
		// nothing — the same input has the same answer; a told text is a
		// new input)
		*up.chat_reply.wlock() = r#"{"what": "a note and a photo", "shelf": "keep", "confidence": 0.8, "reason": "", "parts": [{"rows": [2], "shelf": "keep", "label": "notes"}, {"rows": [1], "shelf": "keep"}]}"#.into();
		let nudges = Nudges {
			paths: vec!["drop/drop_two".into()],
			b3s: vec![],
		};
		let (p, ..) = pass_once(&env, &*source, &client, &db, &nudges).await;
		assert_eq!(p.judge_calls, 0, "a nudge alone re-asks nothing: {p:?}");
		db.wlock()
			.tell("anna", &[b3("bb")], "two different things", 9)
			.unwrap();
		let (p, ..) = pass_once(&env, &*source, &client, &db, &nudges).await;
		assert_eq!(
			p.judge_calls, 1,
			"a told text re-asks the second drop: {p:?}"
		);
		{
			let db = db.rlock();
			let g = db.groups().get("drop/drop_two").unwrap();
			let j = db.group_judgment(g).unwrap();
			let parts = j.parts();
			assert_eq!(parts.len(), 2, "{parts:?}");
			let photo = parts
				.iter()
				.find(|p| p.names.iter().any(|n| n == "IMG_1.jpg"))
				.unwrap();
			assert!(photo.label.is_empty(), "an undated photo is never filed");
			let facet = db.facet("anna", "label/notes").unwrap();
			assert_eq!(facet["files"].as_array().unwrap().len(), 1);
		}
		std::fs::remove_dir_all(&dir).ok();
	}

	/// lanli-bugs #12 / lanli-f7 #7: a part claims a **row**, not a name.
	/// Two members of one group share `IMG_0001.JPG`; the model claims row
	/// 1, and only that row's content is filed — the same-named sibling the
	/// model never saw keeps its own shelf.
	#[tokio::test]
	async fn a_part_claims_the_row_it_named_not_every_member_with_the_name() {
		let up = Arc::new(Upstream {
			chat_reply: RwLock::new(
				r#"{"what": "two views of one day", "shelf": "keep", "confidence": 0.8, "reason": "", "parts": [{"rows": [1], "shelf": "tuck"}]}"#
					.into(),
			),
			..Default::default()
		});
		let base = fake_box(up.clone()).await;
		let source = fake_media(&up);
		let dir = scratch("part_row");
		let mut env = env_at(&base, &dir);
		env.chat = None;
		let mut db = DB::default();
		let mut facts = BTreeMap::new();
		// One drop, two contents, one name: the listing prints two
		// `IMG_0001.JPG` rows, ordered by name and then by hash
		facts.insert(b3("1a"), dropped("image", "IMG_0001.JPG", "dupe", 1000));
		facts.insert(b3("2b"), dropped("image", "IMG_0001.JPG", "dupe", 2000));
		db.replace_facts(facts);
		let db = Arc::new(RwLock::new(db));
		no_embeddings(&db);
		let client = reqwest::Client::new();

		let (p, ..) = pass_once(&env, &*source, &client, &db, &Nudges::default()).await;
		assert_eq!(p.judge_calls, 1, "the one group is asked once: {p:?}");
		let db = db.rlock();
		let (first, second) = (b3("1a"), b3("2b"));
		assert!(first < second, "the fixture's row order");
		let shelved = db.shelved();
		assert_eq!(
			shelved.get(&first).map(|(s, _)| *s),
			Some(judge::Shelf::Tuck),
			"the claimed row is tucked"
		);
		assert!(
			!shelved.contains_key(&second),
			"the same-named row the model never claimed is not"
		);
		let facet = db.facet("anna", "label/tucked").unwrap();
		assert_eq!(
			facet["files"].as_array().unwrap().len(),
			1,
			"and the label facet holds exactly the claimed row: {facet}"
		);
		std::fs::remove_dir_all(&dir).ok();
	}

	/// The other half of the v6 shape change: a judgment cached under
	/// `lanli-judge-v5` — parts with names only — is not read. The group is
	/// asked again, and the fresh answer's own rows decide the claims; the
	/// old names claim nothing.
	#[tokio::test]
	async fn a_v5_answer_with_name_only_parts_is_not_borrowed() {
		let up = Arc::new(Upstream {
			chat_reply: RwLock::new(
				r#"{"what": "the receipts pile", "shelf": "keep", "label": "home/taxes", "confidence": 0.8, "reason": "", "parts": [{"rows": [1], "shelf": "tuck"}]}"#
					.into(),
			),
			..Default::default()
		});
		let base = fake_box(up.clone()).await;
		let source = fake_media(&up);
		let dir = scratch("v5_stands");
		let mut env = env_at(&base, &dir);
		env.chat = None;
		let mut db = DB::default();
		let mut facts = BTreeMap::new();
		facts.insert(b3("1a"), dropped("image", "IMG_0001.JPG", "dupe", 1000));
		facts.insert(b3("2b"), dropped("image", "IMG_0001.JPG", "dupe", 2000));
		db.replace_facts(facts);
		let db = Arc::new(RwLock::new(db));
		no_embeddings(&db);
		// Seed the v5-keyed answer for this exact group, with no `Judged`
		// row: the only path that could find it was the version fallback.
		let key_v5 = {
			let db = db.rlock();
			let g = db.groups().get("drop/dupe").unwrap().clone();
			let input = judge::canonical_input(&db, &g, None);
			judge::input_hash_versioned("lanli-judge-v5", &input)
		};
		db.wlock().remember(key_v5, Judgment {
			model: "old".into(),
			output: json!({
				"what": "two views of one day", "shelf": "keep", "confidence": 0.8,
				"reason": "", "parts": [{"names": ["IMG_0001.JPG"], "shelf": "tuck"}],
			}),
			tokens: 1,
			when: 5,
		});
		// Which row the current listing prints first — the row the fresh
		// answer's `[1]` claims
		let first = {
			let db = db.rlock();
			let g = db.groups().get("drop/dupe").unwrap();
			judge::listed(&db, g)[0].b3
		};
		let client = reqwest::Client::new();

		let (p, ..) = pass_once(&env, &*source, &client, &db, &Nudges::default()).await;
		assert_eq!(p.judge_calls, 1, "the v5 key does not answer: {p:?}");
		assert_eq!(
			up.chat_calls.load(Ordering::SeqCst),
			1,
			"the box was asked the current question"
		);
		let db = db.rlock();
		let g = db.groups().get("drop/dupe").unwrap();
		assert_eq!(
			db.group_judgment(g)
				.and_then(|j| j.topic().map(str::to_string)),
			Some("home/taxes".into()),
			"the fresh answer stands, not the v5 one"
		);
		let shelved = db.shelved();
		assert_eq!(
			shelved.get(&first).map(|(s, _)| *s),
			Some(judge::Shelf::Tuck),
			"the fresh row's own claim"
		);
		for other in [b3("1a"), b3("2b")].into_iter().filter(|b| *b != first) {
			assert!(
				!shelved.contains_key(&other),
				"the v5 row's names claim nothing"
			);
		}
		std::fs::remove_dir_all(&dir).ok();
	}

	/// **A row another contract wrote is not memory.** A `judged` row whose
	/// key was minted under an older `JUDGE_VERSION` — or that carries no
	/// version at all, a peer's older payload — does not skip the group: the
	/// answer it names is not read, and the group is asked again.
	#[tokio::test]
	async fn a_judged_row_from_another_contract_is_re_asked() {
		let up = Arc::new(Upstream {
			chat_reply: RwLock::new(GOOD.into()),
			..Default::default()
		});
		let base = fake_box(up.clone()).await;
		let source = fake_media(&up);
		let dir = scratch("judged_version");
		let mut env = env_at(&base, &dir);
		env.chat = None;
		let db = db_with(vec![("hosts/a/taxes", 4)]);
		// A good answer under the **old contract's** key, and a judged row
		// naming it — nothing stands under the current one
		let row = {
			let db_r = db.rlock();
			let g = db_r.groups().get("hosts/a/taxes").unwrap().clone();
			let input = judge::canonical_input(&db_r, &g, None);
			let key = judge::input_hash_versioned("lanli-judge-v5", &input);
			let mut then = judge::Marks::of(&db_r, &g).judged(&key, 5);
			then.version = "lanli-judge-v5".into();
			(key, then)
		};
		db.wlock().remember(row.0, Judgment {
			model: "old".into(),
			output: json!({
				"what": "an old description", "shelf": "keep", "confidence": 0.9,
				"reason": "",
			}),
			tokens: 1,
			when: 5,
		});
		db.wlock()
			.judged_mut()
			.insert("hosts/a/taxes".into(), row.1);
		let client = reqwest::Client::new();

		let (p, ..) = pass_once(&env, &*source, &client, &db, &Nudges::default()).await;
		assert_eq!(
			p.judge_calls, 1,
			"the old row does not skip the question: {p:?}"
		);
		assert_eq!(up.chat_calls.load(Ordering::SeqCst), 1);
		assert_eq!(
			judgment_of_group(&db.rlock(), "hosts/a/taxes").and_then(|j| j.what()),
			Some("scans of tax letters".into()),
			"and the fresh answer is what stands"
		);
		std::fs::remove_dir_all(&dir).ok();
	}

	#[tokio::test]
	async fn a_nudged_path_jumps_the_judgment_queue() {
		let up = Arc::new(Upstream {
			chat_reply: RwLock::new(GOOD.into()),
			..Default::default()
		});
		let base = fake_box(up.clone()).await;
		let source = fake_media(&up);
		let dir = scratch("nudge");
		let mut env = env_at(&base, &dir);
		env.chat = None;
		env.judge_budget = 1;
		// "big" would win on size; the nudge says the human is looking at
		// "small" right now
		let db = db_with(vec![("hosts/a/big", 8), ("hosts/a/small", 3)]);
		let client = reqwest::Client::new();
		let nudges = Nudges {
			paths: vec!["hosts/a/small".into()],
			b3s: vec![],
		};

		let (p, ..) = pass_once(&env, &*source, &client, &db, &nudges).await;
		assert_eq!(p.judge_calls, 1);
		let db_r = db.rlock();
		assert!(
			db_r.judged().contains_key("hosts/a/small")
				&& !db_r.judged().contains_key("hosts/a/big"),
			"the one budgeted call went to the nudged dir"
		);
		std::fs::remove_dir_all(&dir).ok();
	}

	#[tokio::test]
	async fn the_lease_413_is_a_named_skip_never_a_retry_loop() {
		let up = Arc::new(Upstream::default()); // no blobs: every lease answers 413
		let base = fake_box(up.clone()).await;
		let source = fake_media(&up);
		let dir = scratch("lease413");
		let mut env = env_at(&base, &dir);
		env.chat = None; // tier 3 alone
		let db = db_with(vec![("hosts/a/big", 1)]);
		db.wlock().patience.no_embeddings = false;
		let client = reqwest::Client::new();

		let (p, ..) = pass_once(&env, &*source, &client, &db, &Nudges::default()).await;
		assert_eq!((p.embedded, p.embed_skipped), (0, 1));
		assert_eq!(p.blob_bytes, 0, "a 413 carries no content");
		{
			let db = db.rlock();
			let b3 = db.text_candidates("other-model", 0)[0];
			// A named skip, cached where reads live — not among the
			// judgments, because no model saw it
			let l = db.lease(&b3, env.blob_max).unwrap();
			assert_eq!((l.head.as_str(), l.why.as_str()), ("", LEASE_TOO_BIG));
			assert_eq!(db.leases_len(), 1, "one row, one content");
		}
		// The next pass doesn't fetch again — content can't change under
		// its hash, so the skip is final at this cap
		let (p, ..) = pass_once(&env, &*source, &client, &db, &Nudges::default()).await;
		assert_eq!((p.embedded, p.embed_skipped), (0, 0));
		assert_eq!(
			up.lease_calls.load(Ordering::SeqCst),
			1,
			"asked exactly once"
		);

		// …but a raised cap is a new question
		env.blob_max *= 2;
		pass_once(&env, &*source, &client, &db, &Nudges::default()).await;
		assert_eq!(up.lease_calls.load(Ordering::SeqCst), 2);
		std::fs::remove_dir_all(&dir).ok();
	}

	/// **A raised read cap is a new question.** The look's read of a text
	/// goes through the byte lease, and its refusal is final only at the
	/// cap that produced it: the lease row that says "too big" rides the
	/// cap it was asked at, so raising `BLOB_MAX` re-asks the read
	/// instead of leaving the text unread for ever — and the sentence the
	/// person reads is the read's own, never the picture look's.
	#[tokio::test]
	async fn a_read_the_lease_refused_is_re_asked_when_the_blob_max_rises() {
		let up = Arc::new(Upstream::default()); // no blobs: every lease answers 413
		let base = fake_box(up.clone()).await;
		let source = fake_media(&up);
		let dir = scratch("read413");
		let mut env = env_at(&base, &dir);
		env.upstream = None; // the look's read alone
		let db = db_with(vec![("hosts/a/notes", 1)]);
		let client = reqwest::Client::new();

		let (p, ..) = pass_once(&env, &*source, &client, &db, &Nudges::default()).await;
		assert_eq!((p.look_calls, p.look_refusals), (0, 1), "{p:?}");
		assert_eq!(up.lease_calls.load(Ordering::SeqCst), 1, "the read fetched");
		let (key, why) = {
			let db = db.rlock();
			let b3 = *db.facts_iter().next().expect("one record").0;
			(
				look::key_of("text", &b3, ""),
				db.lease(&b3, env.blob_max).map(|l| l.why.clone()),
			)
		};
		assert_eq!(
			db.rlock().judgment(&key).unwrap().refused(),
			Some(look::READ_TOO_BIG),
			"the read's own sentence, not the picture look's"
		);
		assert_eq!(
			why.as_deref(),
			Some(LEASE_TOO_BIG),
			"and the lease row that answers for it carries the cap"
		);

		// The next pass at the same cap doesn't fetch again…
		let (p, ..) = pass_once(&env, &*source, &client, &db, &Nudges::default()).await;
		assert_eq!((p.look_calls, p.look_refusals), (0, 0), "{p:?}");
		assert_eq!(
			up.lease_calls.load(Ordering::SeqCst),
			1,
			"asked exactly once"
		);

		// …but a raised cap is a new question
		env.blob_max *= 2;
		pass_once(&env, &*source, &client, &db, &Nudges::default()).await;
		assert_eq!(up.lease_calls.load(Ordering::SeqCst), 2);
		std::fs::remove_dir_all(&dir).ok();
	}

	/// **A box with nothing configured embeds anyway** — the whole of
	/// `docs/smuni.md`'s seam 4. No chat, no household box, no
	/// transcriber, and every record still gets a vector, from a model
	/// that is fifteen megabytes of this binary.
	#[tokio::test]
	async fn the_built_in_model_needs_no_door() {
		let up = Arc::new(Upstream::default());
		let base = fake_box(up.clone()).await;
		let source = fake_media(&up);
		let dir = scratch("builtin");
		let mut env = env_at(&base, &dir);
		(env.chat, env.upstream, env.hear) = (None, None, None);
		let mut db = DB::default();
		let mut facts = BTreeMap::new();
		facts.insert(b3("aa"), fact("image", "IMG_4021.JPG", 1000));
		facts.insert(b3("bb"), fact("image", "beach-sunset.jpg", 1100));
		db.replace_facts(facts);
		let db = Arc::new(RwLock::new(db));
		let client = reqwest::Client::new();

		let (p, ..) = pass_once(&env, &*source, &client, &db, &Nudges::default()).await;
		assert_eq!((p.vectored, p.embedded), (2, 0), "rung 1 alone: {p:?}");
		assert_eq!(up.chat_calls.load(Ordering::SeqCst), 0, "nothing was asked");
		assert_eq!(
			db.rlock().vec_index(near::SIDECAR).unwrap().offsets.len(),
			2
		);

		// A second pass re-embeds nothing: the recipe's stamp says the
		// vectors on disk are still true of the evidence behind them
		let (p, ..) = pass_once(&env, &*source, &client, &db, &Nudges::default()).await;
		assert_eq!(p.vectored, 0, "an unchanged corpus embeds nothing");

		// …and a person's own word is new evidence, for exactly one record
		db.wlock()
			.tell("anna", &[b3("aa")], "the beach at Vourvourou", 7)
			.unwrap();
		let (p, ..) = pass_once(&env, &*source, &client, &db, &Nudges::default()).await;
		assert_eq!(p.vectored, 1, "the one whose evidence changed: {p:?}");
		std::fs::remove_dir_all(&dir).ok();
	}

	/// **A settled sweep skips the ladder; a reload never does.** The
	/// ladder is a pure function of the facts, the model and its sidecar,
	/// so a sweep whose diff said "nothing changed" — and that embedded
	/// nothing — would only recompute the folds it already holds. But
	/// clusters never ride the savefile: a box that just loaded holds
	/// facts and vectors with no folds at all, and a skip that stood on
	/// the savefile's word alone would leave its shelves unfolded forever.
	#[test]
	fn a_settled_sweep_skips_the_ladder_and_a_reload_never_does() {
		let dir = scratch("settled");
		let env = PassEnv {
			vectors: dir.clone(),
			..Default::default()
		};
		let mut db = DB::default();
		let mut facts = BTreeMap::new();
		facts.insert(b3("aa"), fact("document", "resume_final.docx", 9_000));
		facts.insert(b3("bb"), fact("document", "resume (1).docx", 9_100));
		db.replace_facts(facts);
		let db = Arc::new(RwLock::new(db));

		let (vectored, moved) = derive_free(&env, &db, false);
		assert_eq!(vectored, 2, "rung 1 embedded the pair");
		assert!(moved, "…and the stem rung folded it");

		// Settled, nothing newly vectored, same ladder inputs: the same
		// answer, not recomputed — and the folds stand
		assert_eq!(derive_free(&env, &db, true), (0, false));
		let dups = db.rlock().facet("anna", "dups").unwrap();
		assert_eq!(dups["dirs"].as_array().unwrap().len(), 1, "{dups}");

		// The savefile round-trip: facts, stamps and vector offsets ride,
		// clusters don't — the very state a naive skip would freeze
		let json = serde_json::to_string(&*db.rlock()).unwrap();
		let reloaded: DB = serde_json::from_str(&json).unwrap();
		let reloaded = Arc::new(RwLock::new(reloaded));
		let (vectored, moved) = derive_free(&env, &reloaded, true);
		assert_eq!(vectored, 0, "the sidecar and its stamps rode the savefile");
		assert!(moved, "a fresh boot re-derives its folds, settled or not");
		let dups = reloaded.rlock().facet("anna", "dups").unwrap();
		assert_eq!(dups["dirs"].as_array().unwrap().len(), 1, "{dups}");
		std::fs::remove_dir_all(&dir).ok();
	}

	/// **D7.** The ladder used to run whole-corpus **twice** a cycle: the
	/// sweep's tail folds the facts it just landed, and then the pass's
	/// tail folded the very same ones again. Nothing between them moves
	/// what a fold is made of — a pass adopts captions and judgments, and
	/// the ladder reads kind, name, size, phash and owners — so unless
	/// something was appended to a sidecar, the second run recomputes the
	/// answer the box is already holding.
	#[tokio::test]
	async fn the_ladder_folds_once_a_cycle_and_not_again_for_nothing() {
		let up = Arc::new(Upstream::default());
		let base = fake_box(up.clone()).await;
		let source = fake_media(&up);
		let dir = scratch("one_fold");
		let mut env = env_at(&base, &dir);
		(env.chat, env.upstream, env.hear) = (None, None, None);
		let (a, b) = (b3("aa"), b3("bb"));
		let mut db = DB::default();
		let mut facts = BTreeMap::new();
		facts.insert(a, fact("image", "IMG_4021.JPG", 1000));
		facts.insert(b, fact("image", "beach-sunset.jpg", 1100));
		db.replace_facts(facts);
		let db = Arc::new(RwLock::new(db));
		let client = reqwest::Client::new();

		let (p, ..) = pass_once(&env, &*source, &client, &db, &Nudges::default()).await;
		assert_eq!(p.vectored, 2, "{p:?}");

		// A cut nothing derived, planted where a re-fold would sweep it away
		let bogus: BTreeSet<B3> = [a, b].into();
		assert!(db.wlock().set_clusters(vec![bogus]));

		// Nothing embedded, no facts swapped: the standing fold is the
		// answer, and the pass says so rather than deriving it again
		let (p, ..) = pass_once(&env, &*source, &client, &db, &Nudges::default()).await;
		assert_eq!(
			(p.vectored, p.clusters),
			(0, 1),
			"the whole-corpus ladder did not run a second time: {p:?}"
		);
		assert!(
			db.rlock().dups_of(&a).next().is_some(),
			"the planted cut is still standing"
		);

		// One new record appends a vector, the reach moves, and the ladder
		// is stale again — the made-up cut goes with the re-derivation
		{
			let mut db_w = db.wlock();
			let mut again: BTreeMap<B3, Facts> =
				db_w.facts_iter().map(|(b3, f)| (*b3, f.clone())).collect();
			again.insert(b3("cc"), fact("image", "kitchen.png", 900));
			db_w.replace_facts(again);
		}
		let (p, ..) = pass_once(&env, &*source, &client, &db, &Nudges::default()).await;
		assert_eq!(p.vectored, 1, "{p:?}");
		assert!(
			db.rlock().dups_of(&a).next().is_none(),
			"folded again, from the facts"
		);
		std::fs::remove_dir_all(&dir).ok();
	}

	/// **Losing the floats is a rebuild, never a loss** (`smuni::vectors`),
	/// wired end to end. The offset map rides the savefile; the floats are
	/// a file beside it that nothing backs up, so a box can wake holding
	/// the map and not them. The stamps still say every vector stands —
	/// and said so forever, leaving the records silently unfindable.
	#[tokio::test]
	async fn a_sidecar_that_went_missing_is_embedded_again() {
		let up = Arc::new(Upstream::default());
		let base = fake_box(up.clone()).await;
		let source = fake_media(&up);
		let dir = scratch("lostvec");
		let mut env = env_at(&base, &dir);
		(env.chat, env.upstream, env.hear) = (None, None, None);
		let mut db = DB::default();
		let mut facts = BTreeMap::new();
		facts.insert(b3("aa"), fact("image", "IMG_4021.JPG", 1000));
		facts.insert(b3("bb"), fact("image", "beach-sunset.jpg", 1100));
		db.replace_facts(facts);
		let db = Arc::new(RwLock::new(db));
		let client = reqwest::Client::new();
		let sidecar = Sidecar::open(&env.vectors, near::SIDECAR)
			.unwrap()
			.path()
			.to_path_buf();

		let (p, ..) = pass_once(&env, &*source, &client, &db, &Nudges::default()).await;
		assert_eq!(p.vectored, 2);
		let whole = std::fs::metadata(&sidecar).unwrap().len();

		// A crash mid-append: the last row is short, and only that one
		// record is asked for again
		std::fs::OpenOptions::new()
			.write(true)
			.open(&sidecar)
			.unwrap()
			.set_len(whole - 1)
			.unwrap();
		let (p, ..) = pass_once(&env, &*source, &client, &db, &Nudges::default()).await;
		assert_eq!(p.vectored, 1, "the one row the file no longer holds: {p:?}");

		// …and a savefile that arrived without its sidecar at all
		std::fs::remove_file(&sidecar).unwrap();
		let (p, ..) = pass_once(&env, &*source, &client, &db, &Nudges::default()).await;
		assert_eq!(p.vectored, 2, "both, from nothing: {p:?}");
		let db_r = db.rlock();
		let index = db_r.vec_index(near::SIDECAR).unwrap();
		let reader = Sidecar::open(&env.vectors, near::SIDECAR).unwrap();
		let mut row = vec![0f32; index.dim as usize];
		for b3 in index.offsets.keys() {
			assert!(
				reader.get_into(index.offsets[b3], &mut row),
				"{b3} points at floats that are actually there"
			);
		}
		drop(db_r);
		std::fs::remove_dir_all(&dir).ok();
	}

	/// **A compaction whose durable half never landed is re-embedded, not
	/// believed.** The row names the file its offsets were written
	/// against; a power cut between the swap and the row's own write
	/// leaves the path holding a *different* file, and every offset in the
	/// row lands in somebody else's row — in bounds, so nothing downstream
	/// could tell. The pass reconciles the two before it reads or appends
	/// anything, so the whole index goes and is embedded again: losing the
	/// floats is a rebuild, never a wrong answer.
	#[tokio::test]
	async fn a_row_that_names_another_file_is_embedded_again() {
		let up = Arc::new(Upstream::default());
		let base = fake_box(up.clone()).await;
		let source = fake_media(&up);
		let dir = scratch("stale_generation");
		let mut env = env_at(&base, &dir);
		(env.chat, env.upstream, env.hear) = (None, None, None);
		let mut db = DB::default();
		let mut facts = BTreeMap::new();
		facts.insert(b3("aa"), fact("image", "IMG_4021.JPG", 1000));
		facts.insert(b3("bb"), fact("image", "beach-sunset.jpg", 1100));
		db.replace_facts(facts);
		let db = Arc::new(RwLock::new(db));
		let client = reqwest::Client::new();

		let (p, ..) = pass_once(&env, &*source, &client, &db, &Nudges::default()).await;
		assert_eq!(p.vectored, 2, "{p:?}");
		let file = smuni::vectors::VectorFile::in_dir(&env.vectors, near::SIDECAR).path;
		let ino = Gen::of(&file, 0).ino;
		if ino == 0 {
			return; // a platform that cannot name a file writes no mark to lose
		}

		// Exactly the state a crash in the compaction's window leaves: the
		// row names the file its offsets were written against (here, a file
		// that is not the one at the path), and the path holds a new one.
		let other = dir.join("old-sidecar");
		std::fs::write(&other, b"the file the offsets were written against").unwrap();
		let len = std::fs::metadata(&file).map(|meta| meta.len()).unwrap_or(0);
		write_db(&db).set_gen(near::SIDECAR, Gen::of(&other, len));
		let (p, ..) = pass_once(&env, &*source, &client, &db, &Nudges::default()).await;
		assert_eq!(p.vectored, 2, "the whole index, from nothing: {p:?}");
		assert_eq!(
			write_db(&db)
				.vec_index(near::SIDECAR)
				.and_then(|index| index.generation)
				.map(|mark| mark.ino),
			Some(ino),
			"…and the row names the file that is there again"
		);
		std::fs::remove_dir_all(&dir).ok();
	}

	/// A sidecar with `n` vectors in it and only the first `keep` of them
	/// still in the facts — the shape every compaction test wants, and
	/// the one thing about it that costs anything is the embedding.
	fn dead_sidecar(name: &str, live_rows: usize) -> (PassEnv, LockedAtomic<DB>, u64) {
		let dir = scratch(name);
		let env = PassEnv {
			vectors: dir.clone(),
			..Default::default()
		};
		let row = smuni::vectors::row_bytes(embed("a").len() as u32) as u64;
		let mut facts = BTreeMap::new();
		for i in 0..live_rows * 3 {
			facts.insert(
				format!("{i:064x}").parse().unwrap(),
				fact("text", &format!("note_{i}.txt"), 100 + i as u64),
			);
		}
		let mut db = DB::default();
		db.replace_facts(facts.clone());
		let db: LockedAtomic<DB> = Arc::new(RwLock::new(db));
		let mut stats = PassStats::default();
		embed_pass(&env, &db, &mut stats);
		assert_eq!(
			stats.vectored,
			live_rows as u64 * 3,
			"every record embedded"
		);
		// Two thirds of them leave: past a mebibyte of dead bytes, and
		// past half the file
		facts.retain(|b3, _| {
			usize::from_str_radix(b3.hex().trim_start_matches('0'), 16).unwrap_or(0) < live_rows
		});
		assert_eq!(facts.len(), live_rows);
		write_db(&db).replace_facts(facts);
		(env, db, row)
	}

	/// **R7's files half.** The sidecar only ever appends, so a record
	/// that leaves the corpus leaves its 512 bytes behind for the life of
	/// the box — "simply unread", right up until it is most of the disk.
	/// The offsets map is the compaction plan: what it names is copied
	/// into a fresh file, and every one of those vectors still reads back
	/// exactly as it was.
	#[test]
	fn a_sidecar_gone_mostly_dead_is_rewritten_and_every_vector_still_reads() {
		let live_rows = (COMPACT_DEAD_MIN / 512 + 1) as usize;
		let (env, db, row) = dead_sidecar("compact", live_rows);
		let path = Sidecar::open(&env.vectors, near::SIDECAR)
			.unwrap()
			.path()
			.to_path_buf();
		let before = std::fs::metadata(&path).unwrap().len();

		// What every surviving record's vector says, before the rewrite
		let was: BTreeMap<B3, Vec<f32>> = {
			let db = read_db(&db);
			let index = db.vec_index(near::SIDECAR).unwrap();
			let sidecar = Sidecar::open(&env.vectors, near::SIDECAR).unwrap();
			let mut buf = vec![0f32; index.dim as usize];
			index
				.offsets
				.iter()
				.map(|(b3, at)| {
					assert!(sidecar.get_into(*at, &mut buf), "{b3} is really there");
					(*b3, buf.clone())
				})
				.collect()
		};
		assert_eq!(was.len(), live_rows, "the departed took their offsets");

		assert!(compact_sidecar(&env, &db, near::SIDECAR), "worth doing");
		let after = std::fs::metadata(&path).unwrap().len();
		assert_eq!(after, live_rows as u64 * row, "only the live rows are left");
		assert!(after < before);
		let left: Vec<String> = std::fs::read_dir(&env.vectors)
			.unwrap()
			.map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
			.collect();
		assert_eq!(left.len(), 1, "one sidecar, nothing half-written: {left:?}");
		{
			let db_r = read_db(&db);
			let index = db_r.vec_index(near::SIDECAR).unwrap();
			let sidecar = Sidecar::open(&env.vectors, near::SIDECAR).unwrap();
			let mut buf = vec![0f32; index.dim as usize];
			assert_eq!(index.offsets.len(), live_rows);
			for (b3, at) in index.offsets.iter() {
				assert!(
					sidecar.get_into(*at, &mut buf),
					"{b3} still points at floats"
				);
				assert_eq!(
					&buf, &was[b3],
					"{b3} kept its own vector, not a neighbour's"
				);
			}
			assert_eq!(
				index.stamps.len(),
				live_rows,
				"the marks came down with them"
			);
		}

		// …and the queue agrees: nothing re-embeds, so the offsets that
		// landed are true of the evidence they were made from
		let mut stats = PassStats::default();
		embed_pass(&env, &db, &mut stats);
		assert_eq!(
			stats.vectored, 0,
			"the compaction cost no inference: {stats:?}"
		);
		// A tidy file is not worth tidying again
		assert!(!compact_sidecar(&env, &db, near::SIDECAR));
		std::fs::remove_dir_all(&env.vectors).ok();
	}

	/// **The offsets reach the durable row in the step the rename does.**
	/// The row is what a boot believes; a compaction that only set the new
	/// offsets in memory leaves a boot naming rows that moved — the
	/// neighbours now at those offsets would answer as if they were this
	/// record's, in bounds, forever. The pass's own tail write
	/// (`pass_once`'s `persist_local`) is exactly what a shutdown race
	/// drops, so the compaction writes its offsets down itself, and this
	/// is that write read back: no pass tail, no second `persist_local`.
	#[test]
	fn a_compaction_makes_its_offsets_durable_before_the_pass_ends() {
		let dir = scratch("compact_durable");
		let env = PassEnv {
			vectors: dir.clone(),
			..Default::default()
		};
		let spine_path = dir.join("lanli.spine.redb");
		let spine = Spine::open(&spine_path).unwrap();
		spine.import(&DBData::default()).unwrap();
		let mut db = DB::default();
		db.spine = Some(Arc::new(spine));

		let live = (COMPACT_DEAD_MIN / 512 + 1) as usize;
		let row = smuni::vectors::row_bytes(embed("a").len() as u32) as u64;
		let mut facts = BTreeMap::new();
		for i in 0..live * 3 {
			facts.insert(
				format!("{i:064x}").parse().unwrap(),
				fact("text", &format!("note_{i}.txt"), 100 + i as u64),
			);
		}
		db.replace_facts(facts.clone());
		let db: LockedAtomic<DB> = Arc::new(RwLock::new(db));
		let mut stats = PassStats::default();
		embed_pass(&env, &db, &mut stats);
		assert_eq!(stats.vectored, live as u64 * 3, "every record embedded");

		// The last third stays: the survivors sit past the file's middle,
		// so the rewrite has to re-base every offset it keeps.
		facts.retain(|b3, _| {
			usize::from_str_radix(b3.hex().trim_start_matches('0'), 16).unwrap_or(0) >= live * 2
		});
		assert_eq!(facts.len(), live);
		write_db(&db).replace_facts(facts);
		let before: BTreeMap<B3, u64> = {
			let db = read_db(&db);
			let index = db.vec_index(near::SIDECAR).unwrap();
			index.offsets.as_ref().clone()
		};
		assert_eq!(before.len(), live);
		assert!(
			before.values().min().copied().unwrap() >= live as u64 * 2 * row,
			"the survivors are the file's tail"
		);
		// The row a boot would read if the pass stopped here
		assert!(write_db(&db).persist_local(), "the old offsets are durable");

		let mut ordered: Vec<(B3, u64)> = before.iter().map(|(b3, at)| (*b3, *at)).collect();
		ordered.sort_by_key(|(_, at)| *at);
		let expected: BTreeMap<B3, u64> = ordered
			.iter()
			.enumerate()
			.map(|(i, (b3, _))| (*b3, i as u64 * row))
			.collect();
		assert!(
			expected.values().max().unwrap() < before.values().min().unwrap(),
			"the rewrite moves every offset it keeps"
		);

		assert!(compact_sidecar(&env, &db, near::SIDECAR), "worth doing");
		drop(db);

		// The durable row alone: nothing else wrote after the compaction
		let again = load(Spine::open(&spine_path).unwrap());
		let index = again
			.vec_index(near::SIDECAR)
			.expect("the offsets rode the spine");
		assert_eq!(
			*index.offsets, expected,
			"the compacted offsets reached the durable row"
		);
		let mark = index
			.generation
			.expect("the row carries the file's generation");
		assert_eq!(
			mark.len,
			live as u64 * row,
			"written down at the new length"
		);
		let file = smuni::vectors::VectorFile::in_dir(&env.vectors, near::SIDECAR).path;
		assert!(
			index.generation_stands(&file),
			"and the file at the path is the one it names"
		);
		std::fs::remove_dir_all(&dir).ok();
	}

	/// The rewrite is not free, so a file that is only a little dead is
	/// left exactly as it is — the share and the floor both have to say
	/// yes.
	#[test]
	fn a_sidecar_with_a_little_dead_in_it_is_left_alone() {
		// A hundredth of the mebibyte floor: two thirds of it is dead and
		// the share says yes, but there is nothing there worth the copy
		let (env, db, _) =
			dead_sidecar("compact_small", (COMPACT_DEAD_MIN / 512 / 100) as usize);
		let path = Sidecar::open(&env.vectors, near::SIDECAR)
			.unwrap()
			.path()
			.to_path_buf();
		let before = std::fs::metadata(&path).unwrap().len();
		assert!(
			!compact_sidecar(&env, &db, near::SIDECAR),
			"not worth it yet"
		);
		assert_eq!(std::fs::metadata(&path).unwrap().len(), before);
		std::fs::remove_dir_all(&env.vectors).ok();
	}

	/// A model is a household's choice, and swapping one used to leave its
	/// whole flat file on disk for good. It goes once nothing names it —
	/// and only then: an offset map still pointing into it is a name.
	#[test]
	fn a_sidecar_no_model_names_any_more_is_dropped() {
		let dir = scratch("stale_vec");
		let env = PassEnv {
			vectors: dir.clone(),
			embed_model: "fake-embed".into(),
			..Default::default()
		};
		let db: LockedAtomic<DB> = Arc::new(RwLock::new(DB::default()));
		let file_of = |model: &str| {
			Sidecar::open(&env.vectors, model)
				.unwrap()
				.path()
				.to_path_buf()
		};
		let (mine, theirs, last_month) = (
			file_of(near::SIDECAR),
			file_of("fake-embed"),
			file_of("last-months-model"),
		);

		// While the offsets still name it, it stays — whatever the
		// settings now say the box embeds with
		write_db(&db)
			.add_vector("last-months-model", 4, b3("aa"), 0, None)
			.unwrap();
		assert_eq!(forget_stale_sidecars(&env, &db), 0);
		assert!(last_month.exists(), "an offset pointing into it is a name");

		// The facts leave, the offsets go with them (`retain_live`), and
		// now nothing addresses those floats at all
		write_db(&db).set_offsets("last-months-model", BTreeMap::new(), Gen::default());
		assert_eq!(forget_stale_sidecars(&env, &db), 1);
		assert!(!last_month.exists());
		assert!(mine.exists() && theirs.exists(), "the two this box writes");
		std::fs::remove_dir_all(&dir).ok();
	}

	/// **The numbers behind R7 and P12, measured rather than argued.**
	///
	/// Every claim about what the tidying is worth — and what the pass
	/// pays for it — is arithmetic until somebody runs it, so this is the
	/// place that runs it. Not a gate: it builds a household's worth of
	/// corpus and embeds all of it, which is seconds rather than
	/// milliseconds, and it asserts only the *directions* (smaller after
	/// than before). Read the numbers with
	///
	/// ```text
	/// cargo test -p lanli the_tidying_measured -- --ignored --nocapture
	/// ```
	///
	/// The four it prints, in the order the plan asks for them: the read
	/// guard `embed_pass` holds while it composes the queue (P12's gate —
	/// the hold an `Arc` would buy back), what an `Arc<BTreeMap<B3,
	/// Facts>>` costs the moment a writer has to `make_mut`, the savefile
	/// before and after R7's pruning, and the sidecar before and after
	/// the compaction.
	#[test]
	#[ignore = "a measurement, not a gate — run it with --ignored --nocapture"]
	fn the_tidying_measured() {
		use std::time::Instant;

		// A household that held sixty thousand things and now holds
		// twenty: the shape every one of these numbers is about
		const HELD: usize = 60_000;
		const LIVE: usize = 20_000;
		let dir = scratch("measured");
		let env = PassEnv {
			vectors: dir.clone(),
			blob_max: DEFAULT_BLOB_MAX,
			..Default::default()
		};
		let mut facts = BTreeMap::new();
		for i in 0..HELD {
			facts.insert(
				format!("{i:064x}").parse().unwrap(),
				fact("text", &format!("note_{i}.txt"), 100 + i as u64),
			);
		}
		let mut db = DB::default();
		db.replace_facts(facts.clone());
		// One look and one leased head apiece — what a box that has been
		// running a while is actually carrying
		let looked = look::parse_reply(LOOKED).expect("the fixture parses");
		for b3 in facts.keys() {
			db.remember(
				look::key_of("text", b3, ""),
				look::judgment_of("fake-small", &looked, 42, 1000),
			);
			db.remember_lease(*b3, Lease {
				max: env.blob_max,
				head: "The head of a document, as the lease kept it.".into(),
				..Default::default()
			});
		}
		let db: LockedAtomic<DB> = Arc::new(RwLock::new(db));
		let mut stats = PassStats::default();
		embed_pass(&env, &db, &mut stats);
		assert_eq!(stats.vectored, HELD as u64);

		// P12's gate: the read guard the queue is composed under
		let reach = Sidecar::open(&env.vectors, near::SIDECAR).unwrap().reach();
		let at = Instant::now();
		let queued = {
			let db = read_db(&db);
			db.stale_recipes(near::SIDECAR, reach, |b3| {
				leased_head_ref(&db, b3, env.blob_max)
			})
			.len()
		};
		let hold = at.elapsed();
		assert_eq!(queued, 0, "an unchanged corpus queues nothing");

		let sidecar = Sidecar::open(&env.vectors, near::SIDECAR)
			.unwrap()
			.path()
			.to_path_buf();
		let grown_save = serde_json::to_string(&*read_db(&db)).unwrap().len();
		let grown_vec = std::fs::metadata(&sidecar).unwrap().len();

		// P12's other side: what an `Arc<BTreeMap<B3, Facts>>` costs the
		// moment a writer has to `make_mut` while a reader holds it
		let at = Instant::now();
		let copy = facts.clone();
		let make_mut = at.elapsed();
		drop(copy);

		// Two thirds of it leaves
		facts.retain(|b3, _| {
			usize::from_str_radix(b3.hex().trim_start_matches('0'), 16).unwrap_or(0) < LIVE
		});
		write_db(&db).replace_facts(facts);
		let pruned_save = serde_json::to_string(&*read_db(&db)).unwrap().len();

		let at = Instant::now();
		assert!(compact_sidecar(&env, &db, near::SIDECAR));
		let compacted = at.elapsed();
		let pruned_vec = std::fs::metadata(&sidecar).unwrap().len();

		assert!(pruned_save < grown_save && pruned_vec < grown_vec);
		println!("\n  {HELD} records held, {LIVE} still there\n");
		println!("  embed_pass read-guard hold    {hold:?}  (P12's gate)");
		println!("  one facts clone (make_mut)    {make_mut:?}  (P12's price)");
		println!("  compact_sidecar               {compacted:?}");
		println!("  savefile   {grown_save} -> {pruned_save} bytes");
		println!("  sidecar    {grown_vec} -> {pruned_vec} bytes\n");
		std::fs::remove_dir_all(&dir).ok();
	}

	#[tokio::test]
	async fn embeddings_flow_into_clusters_and_the_dups_view() {
		let up = Arc::new(Upstream::default());
		let base = fake_box(up.clone()).await;
		let source = fake_media(&up);
		let dir = scratch("clusters");
		let mut env = env_at(&base, &dir);
		env.chat = None;
		let client = reqwest::Client::new();

		// Three texts: a document, its renamed re-export, and notes —
		// dissimilar stems, similar sizes, geometry decided by the fake
		// embeddings (resume ≈ cv, notes ⊥ both)
		let mut db = DB::default();
		let rows = [
			(b3("aa"), "my resume 2021.txt", 1000u64, "resume text"),
			(b3("bb"), "exported.txt", 1100, "cv text"),
			(b3("cc"), "notes.txt", 1050, "notes text"),
		];
		let mut facts = BTreeMap::new();
		for (b3, name, size, content) in &rows {
			facts.insert(*b3, fact("text", name, *size));
			up.blobs
				.wlock()
				.insert(b3.to_string(), content.as_bytes().to_vec());
		}
		db.replace_facts(facts);
		let db = Arc::new(RwLock::new(db));

		let (p, moved) = pass_once(&env, &*source, &client, &db, &Nudges::default()).await;
		assert_eq!(
			p.embedded, 3,
			"all three fetched through the lease and embedded"
		);
		assert!(
			p.blob_bytes > 0,
			"…and the lease bytes are counted honestly"
		);
		assert_eq!(p.clusters, 1);
		assert!(moved);

		let db_r = db.rlock();
		assert_eq!(
			db_r.vec_index("fake-embed").unwrap().offsets.len(),
			3,
			"the household door's own offsets ride the DB"
		);
		assert_eq!(
			db_r.vec_index(near::SIDECAR).unwrap().offsets.len(),
			3,
			"…beside the built-in model's, which needs no door at all"
		);
		// The facet: the root lists `dups` now that it holds something…
		let facets = db_r.facets("anna");
		assert!(
			facets
				.as_array()
				.unwrap()
				.iter()
				.any(|f| f["facet"] == "dups"),
			"{facets}"
		);
		// …one group, both members, scoped to the asker
		let groups = db_r.facet("anna", "dups").unwrap();
		let dirs_l = groups["dirs"].as_array().unwrap();
		assert_eq!(dirs_l.len(), 1, "{groups}");
		assert_eq!(dirs_l[0]["count"], 2);
		let name = dirs_l[0]["name"].as_str().unwrap();
		let leaves = db_r.facet("anna", &format!("dups/{name}")).unwrap();
		let names: Vec<&str> = leaves["files"]
			.as_array()
			.unwrap()
			.iter()
			.map(|f| f["name"].as_str().unwrap())
			.collect();
		assert_eq!(names, ["exported.txt", "my resume 2021.txt"]);
		assert_eq!(
			db_r.facet("bob", "dups").unwrap()["dirs"],
			json!([]),
			"one household index, per-user visibility"
		);
		std::fs::remove_dir_all(&dir).ok();
	}

	#[tokio::test]
	async fn no_upstream_means_zero_calls_and_the_free_rung_still_runs() {
		let dir = scratch("idle");
		let env = PassEnv {
			vectors: dir.clone(),
			..Default::default()
		};
		// A stem family: fourteen renames of one resume, different bytes
		let mut db = DB::default();
		let mut facts = BTreeMap::new();
		for i in 0..14 {
			facts.insert(
				b3(&format!("{i:02}")),
				fact("document", &format!("resume_final_v{i}.docx"), 20_000 + i),
			);
		}
		db.replace_facts(facts);
		let db = Arc::new(RwLock::new(db));
		let client = reqwest::Client::new();
		// No model bound and nothing to look at: the store is never asked
		// for a byte either, which is the point of the cell.
		let source = fake_media(&Arc::new(Upstream::default()));

		let (p, moved) = pass_once(&env, &*source, &client, &db, &Nudges::default()).await;
		assert_eq!(
			(p.judge_calls, p.look_calls, p.embedded, p.blob_bytes),
			(0, 0, 0, 0),
			"no model configured, no wire touched"
		);
		assert_eq!(p.clusters, 1, "the stem rung is free and deterministic");
		assert!(moved);
		let db_r = db.rlock();
		assert_eq!(db_r.judgments_len(), 0, "zero tokens, zero cache rows");
		let groups = db_r.facet("anna", "dups").unwrap();
		assert_eq!(groups["dirs"][0]["count"], 14, "{groups}");
		std::fs::remove_dir_all(&dir).ok();
	}

	// ── the listen ──────────────────────────────────────────────────────────────

	#[tokio::test]
	async fn the_listen_hears_sound_once_and_its_words_reach_the_facts() {
		let up = Arc::new(Upstream {
			hear_reply: RwLock::new(
				r#"{"text":" Our next case is Google versus Singular.\n May it please the court.\n"}"#
					.into(),
			),
			..Default::default()
		});
		let base = fake_box(up.clone()).await;
		let source = fake_media(&up);
		let dir = scratch("hear");
		let mut env = env_at(&base, &dir);
		env.upstream = None;
		env.chat = None;

		// A hearing with an excerpt behind kurji's door, a track media has
		// nothing to hear in, and a picture — which isn't sound at all
		let (b_talk, b_mute, b_pic) = (b3("44"), b3("55"), b3("66"));
		let mut db = DB::default();
		let mut facts = BTreeMap::new();
		facts.insert(b_talk, fact("audio", "hearing.mp3", 1000));
		facts.insert(b_mute, fact("audio", "tone.flac", 1000));
		facts.insert(b_pic, fact("image", "lake.jpg", 100));
		db.replace_facts(facts);
		let db = Arc::new(RwLock::new(db));
		up.sounds
			.wlock()
			.insert(b_talk.to_string(), b"RIFF....WAVEfmt ".to_vec());
		let client = reqwest::Client::new();

		let (p, moved) = pass_once(&env, &*source, &client, &db, &Nudges::default()).await;
		assert_eq!((p.hear_calls, p.hear_refusals, p.hear_hits), (1, 1, 0));
		assert_eq!(up.hear_calls.load(Ordering::SeqCst), 1);
		assert!(moved, "the words landed on a facet leaf");
		{
			let db = db.rlock();
			assert_eq!(
				db.get(&b_talk).unwrap().heard,
				"Our next case is Google versus Singular. May it please the court."
			);
			assert_eq!(db.get(&b_mute).unwrap().heard, "");
			assert_eq!(
				db.judgment(&hear::input_hash(&b_mute, false))
					.unwrap()
					.refused(),
				Some(hear::NO_SOUND)
			);
			assert_eq!(
				db.about("anna", &b_talk).unwrap()["heard"],
				"Our next case is Google versus Singular. May it please the court."
			);
			let hits = db.search("anna", "singular", 5);
			assert_eq!(hits[0]["name"], "hearing.mp3", "{hits:?}");
		}

		// Again: heard once is no candidate again, the final refusal stays
		// quiet — no call
		let (p, _) = pass_once(&env, &*source, &client, &db, &Nudges::default()).await;
		assert_eq!((p.hear_calls, p.hear_refusals, p.hear_hits), (0, 0, 0));
		assert_eq!(up.hear_calls.load(Ordering::SeqCst), 1);

		// The words read: the small model captions and tags the track off
		// its transcript, one call, cached like any look
		env.chat = Some(base.clone());
		*up.chat_reply.wlock() = r#"{"caption": "A court hearing, Google versus Singular Computing.", "tags": ["hearing","patent","google"], "kind": "other"}"#.into();
		let (p, _) = pass_once(&env, &*source, &client, &db, &Nudges::default()).await;
		assert_eq!((p.look_calls, p.hear_calls), (1, 0));
		assert_eq!(
			up.chat_calls.load(Ordering::SeqCst),
			1,
			"the words go as text, not a picture"
		);
		{
			let db = db.rlock();
			let f = db.get(&b_talk).unwrap();
			assert_eq!(
				f.caption,
				"A court hearing, Google versus Singular Computing."
			);
			assert_eq!(f.tags, ["hearing", "patent", "google"]);
			assert_eq!(
				db.get(&b_mute).unwrap().caption,
				"",
				"unheard sound isn't read"
			);
		}
		env.chat = None;

		// No words in the minute is a refusal for good — no made-up line
		let b_hum = b3("77");
		{
			let mut db = db.wlock();
			let mut facts: BTreeMap<B3, Facts> =
				db.facts_iter().map(|(b3, f)| (*b3, f.clone())).collect();
			facts.insert(b_hum, fact("audio", "hum.ogg", 1000));
			db.replace_facts(facts);
		}
		up.sounds
			.wlock()
			.insert(b_hum.to_string(), b"RIFF....WAVEfmt ".to_vec());
		*up.hear_reply.wlock() = r#"{"text":"[BLANK_AUDIO]"}"#.into();
		let (p, _) = pass_once(&env, &*source, &client, &db, &Nudges::default()).await;
		assert_eq!((p.hear_calls, p.hear_refusals), (1, 1));
		assert_eq!(
			db.rlock()
				.judgment(&hear::input_hash(&b_hum, false))
				.unwrap()
				.refused(),
			Some(hear::NOTHING_HEARD)
		);
		std::fs::remove_dir_all(&dir).ok();
	}

	/// **A re-heard track is read again, with its new words.** The read of
	/// sound is keyed by the transcript it read ([`look::key_of`]), so a
	/// listen that lands different words — a hear contract's bump, or a
	/// full recording widening the excerpt's ten minutes — makes the caption
	/// the old words earned a miss rather than an answer. This is the cell
	/// for the 2026-11-02 report: the right lyrics under "Heard as",
	/// whisper.cpp's hallucination still under "Read as", because the
	/// read's key had never held a word.
	#[tokio::test]
	async fn a_reheard_track_is_read_again_with_its_new_words() {
		let up = Arc::new(Upstream::default());
		let base = fake_box(up.clone()).await;
		let source = fake_media(&up);
		let dir = scratch("reheard");
		let mut env = env_at(&base, &dir);
		(env.upstream, env.hear) = (None, None); // the read alone
		let track = b3("44");
		let old = "I'm gonna go to the next step, let me help you tie the rope";
		let new = "This is the real lyric, and its words are its own";
		let mut db = DB::default();
		db.replace_facts(BTreeMap::from([(
			track,
			fact("audio", "Mudvayne - Dig.flac", 1000),
		)]));
		// The excerpt's words, and the read they earned.
		db.remember(
			hear::input_hash(&track, false),
			hear::judgment_of(
				"fake-ears",
				&hear::Heard {
					text: old.into(),
					cues: vec![],
				},
				1,
			),
		);
		db.remember(
			look::key_of("audio", &track, old),
			look::judgment_of(
				&env.small_model,
				&look::Look {
					caption: "the hallucination's caption".into(),
					..Default::default()
				},
				1,
				1,
			),
		);
		assert!(
			db.adopt_looks(),
			"the derive fills the row's words and look"
		);
		assert_eq!(db.get(&track).unwrap().heard, old);
		// **The words land first and the read follows on the next derive**
		// — one `adopt_looks` fills `heard` from the listen's cache, and the
		// look is refilled from a key that now has the words in it.
		assert!(db.adopt_looks());
		assert_eq!(
			db.get(&track).unwrap().caption,
			"the hallucination's caption"
		);
		let db = Arc::new(RwLock::new(db));
		let client = reqwest::Client::new();

		// Nothing to ask: the words haven't moved.
		let (p, _) = pass_once(&env, &*source, &client, &db, &Nudges::default()).await;
		assert_eq!(p.look_calls, 0, "read already: {p:?}");
		assert_eq!(up.chat_calls.load(Ordering::SeqCst), 0);

		// The full listen lands where the excerpt stood: `heard_of` prefers
		// the whole recording, so the row's words widen under the *same*
		// hear contract — the exact case a version-only lever would miss.
		{
			let mut db = db.wlock();
			db.remember(
				hear::input_hash(&track, true),
				hear::judgment_of(
					"fake-ears",
					&hear::Heard {
						text: new.into(),
						cues: vec![],
					},
					2,
				),
			);
			assert!(
				db.adopt_looks(),
				"the next derive refreshes the row's words"
			);
			assert_eq!(db.get(&track).unwrap().heard, new);
			assert_eq!(
				db.get(&track).unwrap().caption,
				"the hallucination's caption",
				"and the old words' caption is still standing — the bug's own shape"
			);
		}

		// The read is asked again, and asked with the new words.
		*up.chat_reply.wlock() = r#"{"caption": "Mudvayne's Dig, off The End of All Things to Come", "tags": ["metal", "mudvayne"], "text": "This is the real lyric", "kind": "other"}"#.into();
		let (p, _) = pass_once(&env, &*source, &client, &db, &Nudges::default()).await;
		assert_eq!((p.look_calls, p.look_hits), (1, 0), "{p:?}");
		{
			let reads = up.reads.rlock().clone();
			assert_eq!(reads.len(), 1, "one read of sound, and it went as text");
			assert!(
				reads[0].contains(new),
				"asked with the new words: {reads:?}"
			);
			assert!(
				!reads[0].contains(old),
				"and never with the old ones: {reads:?}"
			);
		}
		{
			let db = db.rlock();
			let f = db.get(&track).unwrap();
			assert_eq!(
				f.caption,
				"Mudvayne's Dig, off The End of All Things to Come"
			);
			assert_eq!(f.tags, ["metal", "mudvayne"]);
			assert_eq!(f.seen_text, "", "a track has no readable text");
		}

		// And once read, the new answer stands: no third call.
		let (p, _) = pass_once(&env, &*source, &client, &db, &Nudges::default()).await;
		assert_eq!(p.look_calls, 0, "the new words are read once: {p:?}");
		std::fs::remove_dir_all(&dir).ok();
	}

	/// **The reply's cap is not the excerpt's.** A transcriber that answers
	/// a minute of sound with a body past [`REPLY_BYTES_MAX`] is refused by
	/// name — and the name is the reply's own, cooling off, not the excerpt
	/// cap's final sentence: the door gets another go rather than the sound
	/// being written off for ever.
	#[tokio::test]
	async fn an_oversized_transcriber_reply_is_refused_by_its_own_name() {
		let up = Arc::new(Upstream {
			hear_reply: RwLock::new("x".repeat(REPLY_BYTES_MAX as usize + 1)),
			..Default::default()
		});
		let base = fake_box(up.clone()).await;
		let source = fake_media(&up);
		let dir = scratch("hear_reply_big");
		let mut env = env_at(&base, &dir);
		(env.upstream, env.chat) = (None, None);
		let b_talk = b3("44");
		let mut db = DB::default();
		let mut facts = BTreeMap::new();
		facts.insert(b_talk, fact("audio", "hearing.mp3", 1000));
		db.replace_facts(facts);
		let db = Arc::new(RwLock::new(db));
		up.sounds
			.wlock()
			.insert(b_talk.to_string(), b"RIFF....WAVEfmt ".to_vec());
		let client = reqwest::Client::new();

		let (p, ..) = pass_once(&env, &*source, &client, &db, &Nudges::default()).await;
		assert_eq!((p.hear_calls, p.hear_refusals), (1, 1), "{p:?}");
		let why = db
			.rlock()
			.judgment(&hear::input_hash(&b_talk, false))
			.unwrap()
			.refused()
			.map(str::to_string);
		assert_eq!(
			why.as_deref(),
			Some(hear::REPLY_TOO_BIG),
			"the reply's own sentence"
		);
		assert_ne!(why.as_deref(), Some(hear::TOO_BIG), "never the excerpt's");
		assert!(
			!hear::final_refusal(why.as_deref().unwrap()),
			"…and it cools off, so the door may answer better next time"
		);
		std::fs::remove_dir_all(&dir).ok();
	}

	/// **R3.** The same policy at the transcriber's door. A minute of
	/// sound it won't take is about *that* sound; a 500 is about the
	/// door, and everything queued behind it deserves the same wait
	/// rather than a refusal each.
	#[tokio::test]
	async fn a_sound_the_transcriber_wont_take_is_refused_and_the_listen_carries_on() {
		let up = Arc::new(Upstream {
			hear_reply: RwLock::new(r#"{"text":"The minutes of the meeting."}"#.into()),
			hear_statuses: RwLock::new([400].into()),
			..Default::default()
		});
		let base = fake_box(up.clone()).await;
		let source = fake_media(&up);
		let dir = scratch("hear_400");
		let mut env = env_at(&base, &dir);
		env.upstream = None;
		env.chat = None;
		let (b_bad, b_good) = (b3("44"), b3("55"));
		let mut db = DB::default();
		let mut facts = BTreeMap::new();
		facts.insert(b_bad, fact("audio", "odd.wav", 1000));
		facts.insert(b_good, fact("audio", "meeting.mp3", 1000));
		db.replace_facts(facts);
		let db = Arc::new(RwLock::new(db));
		for b3 in [&b_bad, &b_good] {
			up.sounds
				.wlock()
				.insert(b3.to_string(), b"RIFF....WAVEfmt ".to_vec());
		}
		let client = reqwest::Client::new();
		// The nudge names the head of the queue: the minute of sound the
		// transcriber won't take is the one the rest waits behind
		let first = Nudges {
			b3s: vec![b_bad],
			..Default::default()
		};

		let (p, ..) = pass_once(&env, &*source, &client, &db, &first).await;
		assert_eq!(
			(p.hear_calls, p.hear_refusals),
			(2, 1),
			"the refused minute costs one call and the next one is still sent: {p:?}"
		);
		{
			let db = db.rlock();
			assert_eq!(
				db.judgment(&hear::input_hash(&b_bad, false))
					.unwrap()
					.refused(),
				Some("the transcriber wouldn't take this one (400 Bad Request)"),
			);
			assert_eq!(db.get(&b_bad).unwrap().heard, "", "never made up");
			assert_eq!(
				db.get(&b_good).unwrap().heard,
				"The minutes of the meeting.",
				"the sound behind it was heard in the very same pass"
			);
		}
		std::fs::remove_dir_all(&dir).ok();
	}

	/// A transcriber that is unwell says so about itself, not about the
	/// sound: nothing is refused and the whole queue waits for the next
	/// sweep. That is the right answer to the *first* 5xx — a door having a
	/// bad minute must not leave a verdict on every file in the corpus.
	/// What happens when the same minute of sound fails every time is the
	/// rule above the table ([`Spend`], [`stumbled`]), and it is the test
	/// below.
	#[tokio::test]
	async fn a_transcriber_that_is_unwell_refuses_nothing_and_the_queue_waits() {
		let up = Arc::new(Upstream {
			hear_reply: RwLock::new(r#"{"text":"The minutes of the meeting."}"#.into()),
			hear_statuses: RwLock::new([500].into()),
			..Default::default()
		});
		let base = fake_box(up.clone()).await;
		let source = fake_media(&up);
		let dir = scratch("hear_500");
		let mut env = env_at(&base, &dir);
		env.upstream = None;
		env.chat = None;
		let (b_first, b_second) = (b3("44"), b3("55"));
		let mut db = DB::default();
		let mut facts = BTreeMap::new();
		facts.insert(b_first, fact("audio", "odd.wav", 1000));
		facts.insert(b_second, fact("audio", "meeting.mp3", 1000));
		db.replace_facts(facts);
		let db = Arc::new(RwLock::new(db));
		for b3 in [&b_first, &b_second] {
			up.sounds
				.wlock()
				.insert(b3.to_string(), b"RIFF....WAVEfmt ".to_vec());
		}
		let client = reqwest::Client::new();

		let (p, ..) = pass_once(&env, &*source, &client, &db, &Nudges::default()).await;
		assert_eq!((p.hear_calls, p.hear_refusals), (1, 0), "{p:?}");
		assert_eq!(
			db.rlock().judgments_len(),
			0,
			"an unwell door teaches nothing about the sound"
		);
		std::fs::remove_dir_all(&dir).ok();
	}

	/// **R3, the half the status table can't close.** One pass at a time, a
	/// minute of sound the transcriber is *unwell* about looks exactly like
	/// a transcriber having a bad minute — and the hear queue is
	/// deterministic, so that same file leads it again next sweep, and the
	/// one behind it is never heard at all. What tells them apart is how
	/// the failures arrive: this one fails on every single attempt. After
	/// [`STUMBLES_MAX`] of them it cools off by name and the listen carries
	/// on.
	#[tokio::test]
	async fn a_sound_that_fails_every_time_cools_off_and_the_listen_carries_on() {
		let up = Arc::new(Upstream {
			hear_reply: RwLock::new(r#"{"text":"The minutes of the meeting."}"#.into()),
			hear_statuses: RwLock::new([500, 500, 500].into()),
			..Default::default()
		});
		let base = fake_box(up.clone()).await;
		let source = fake_media(&up);
		let dir = scratch("hear_500_stall");
		let mut env = env_at(&base, &dir);
		env.upstream = None;
		env.chat = None;
		let (b_stuck, b_good) = (b3("88"), b3("99"));
		let mut db = DB::default();
		let mut facts = BTreeMap::new();
		facts.insert(b_stuck, fact("audio", "odd.wav", 1000));
		facts.insert(b_good, fact("audio", "meeting.mp3", 1000));
		db.replace_facts(facts);
		let db = Arc::new(RwLock::new(db));
		for b3 in [&b_stuck, &b_good] {
			up.sounds
				.wlock()
				.insert(b3.to_string(), b"RIFF....WAVEfmt ".to_vec());
		}
		let client = reqwest::Client::new();
		// The nudge names the head of the queue: the minute of sound the
		// transcriber is unwell about is the one the rest waits behind
		let first = Nudges {
			b3s: vec![b_stuck],
			..Default::default()
		};

		for pass in 1..=2 {
			let (p, ..) = pass_once(&env, &*source, &client, &db, &first).await;
			assert_eq!(
				(p.hear_calls, p.hear_refusals),
				(1, 0),
				"pass {pass}: one try, then the whole queue waits: {p:?}"
			);
			assert_eq!(
				db.rlock().judgments_len(),
				0,
				"below the count, an unwell door still teaches nothing"
			);
		}

		let (p, ..) = pass_once(&env, &*source, &client, &db, &first).await;
		assert_eq!(
			(p.hear_calls, p.hear_refusals),
			(2, 1),
			"the third try cools it off and the next sound is still sent: {p:?}"
		);
		{
			let db = db.rlock();
			assert_eq!(
				db.judgment(&hear::input_hash(&b_stuck, false))
					.unwrap()
					.refused(),
				Some("the transcriber kept failing on this one (500 Internal Server Error)"),
				"named, and a person can read which status it kept saying"
			);
			assert_eq!(db.get(&b_stuck).unwrap().heard, "", "never made up");
			assert_eq!(
				db.get(&b_good).unwrap().heard,
				"The minutes of the meeting.",
				"the sound behind it is finally heard"
			);
		}
		std::fs::remove_dir_all(&dir).ok();
	}

	// ── the look ────────────────────────────────────────────────────────────────

	#[tokio::test]
	async fn the_look_captions_within_the_budget_and_never_twice() {
		let up = Arc::new(Upstream {
			look_reply: RwLock::new(LOOKED.into()),
			..Default::default()
		});
		let base = fake_box(up.clone()).await;
		let source = fake_media(&up);
		let dir = scratch("look");
		let mut env = env_at(&base, &dir);
		env.upstream = None;
		env.look_budget = 1;

		// Three images: a kept old one, a curated new one, a curated older
		// one — and only two have a thumb behind kurji's door
		let (b_kept, b_new, b_old) = (b3("11"), b3("22"), b3("33"));
		let mut db = DB::default();
		let mut facts = BTreeMap::new();
		let mut kept = fact("image", "attic.jpg", 100);
		kept.kept = true;
		kept.created = 900;
		let mut newest = fact("image", "lake.jpg", 100);
		newest.created = 500;
		let mut older = fact("image", "scan.jpg", 100);
		older.created = 100;
		facts.insert(b_kept, kept);
		facts.insert(b_new, newest);
		facts.insert(b_old, older);
		db.replace_facts(facts);
		let db = Arc::new(RwLock::new(db));
		for b3 in [&b_kept, &b_new] {
			up.thumbs
				.wlock()
				.insert(b3.to_string(), b"\xFF\xD8\xFFjpeg".to_vec());
		}
		let client = reqwest::Client::new();

		// Budget one: the curated newest goes first, kept last
		let (p, moved) = pass_once(&env, &*source, &client, &db, &Nudges::default()).await;
		assert_eq!((p.look_calls, p.look_budget), (1, 1));
		assert_eq!(up.look_calls.load(Ordering::SeqCst), 1);
		assert!(moved, "a caption landed on a facet leaf");
		{
			let db = db.rlock();
			let f = db.get(&b_new).unwrap();
			assert!(f.caption.starts_with("A paddle boat"), "{f:?}");
			assert_eq!(f.tags.len(), 8);
			assert_eq!((f.people, f.when_guess.as_str()), (Some(30), "1990s"));
			assert_eq!(f.look_kind, "photo");
			assert!(db.get(&b_old).unwrap().caption.is_empty(), "budget held");
			let leaf = &db.facet("anna", "kind/image").unwrap()["files"][1];
			assert_eq!(leaf["name"], "lake.jpg");
			assert!(leaf["caption"].as_str().unwrap().contains("lake"));
		}

		// Next sweep: the older curated one has no picture — a named,
		// final refusal, no call spent — so the kept one gets the call
		let (p, ..) = pass_once(&env, &*source, &client, &db, &Nudges::default()).await;
		assert_eq!((p.look_calls, p.look_refusals), (1, 1));
		assert_eq!(up.look_calls.load(Ordering::SeqCst), 2);
		{
			let db = db.rlock();
			let j = db.judgment(&look::input_hash(&b_old)).unwrap();
			assert_eq!(j.refused(), Some(look::NO_PICTURE));
			assert!(!db.get(&b_kept).unwrap().caption.is_empty());
		}

		// A third pass spends nothing: seen once, cached forever
		let (p, moved) = pass_once(&env, &*source, &client, &db, &Nudges::default()).await;
		assert_eq!((p.look_calls, p.look_refusals, p.look_hits), (0, 0, 0));
		assert_eq!(up.look_calls.load(Ordering::SeqCst), 2);
		assert!(!moved);

		// …and a re-derive (a fresh sweep, a dropped savefile) refills the
		// captions from the cache: same facts, no change counted
		{
			let mut db = db.wlock();
			let mut again = BTreeMap::new();
			for (b3, f) in db.facts_iter() {
				let mut bare = f.clone();
				bare.set_look(None);
				again.insert(*b3, bare);
			}
			db.fill_looks(&mut again);
			assert_eq!(db.replace_facts(again), 0, "regenerable, exactly");
		}
		// Search finds it in the model's words — the small model's; no
		// judgment call was ever made
		let hits = db.rlock().search("anna", "paddle", 10);
		let names: Vec<&str> = hits.iter().map(|h| h["name"].as_str().unwrap()).collect();
		assert_eq!(
			names,
			["attic.jpg", "lake.jpg"],
			"the two the model saw, same words, name as the tie"
		);
		assert_eq!(up.chat_calls.load(Ordering::SeqCst), 0);
		std::fs::remove_dir_all(&dir).ok();
	}

	#[tokio::test]
	async fn a_rambling_look_is_refused_briefly_and_a_missing_thumb_is_retried() {
		let up = Arc::new(Upstream {
			look_reply: RwLock::new("What a lovely lake!".into()),
			..Default::default()
		});
		let base = fake_box(up.clone()).await;
		let source = fake_media(&up);
		let dir = scratch("look_refuse");
		let mut env = env_at(&base, &dir);
		env.upstream = None;
		let b3 = b3("44");
		let mut db = DB::default();
		let mut facts = BTreeMap::new();
		facts.insert(b3, fact("image", "lake.jpg", 100));
		db.replace_facts(facts);
		let db = Arc::new(RwLock::new(db));
		up.thumbs.wlock().insert(b3.to_string(), b"jpeg".to_vec());
		let client = reqwest::Client::new();

		let (p, ..) = pass_once(&env, &*source, &client, &db, &Nudges::default()).await;
		assert_eq!((p.look_calls, p.look_refusals), (1, 1));
		{
			let db = db.rlock();
			let j = db.judgment(&look::input_hash(&b3)).unwrap();
			assert_eq!(j.refused(), Some("the reply wasn't JSON"));
			assert!(db.get(&b3).unwrap().caption.is_empty(), "never made up");
		}
		// Fresh: not re-asked
		let (p, ..) = pass_once(&env, &*source, &client, &db, &Nudges::default()).await;
		assert_eq!((p.look_calls, p.look_refusals), (0, 0));
		// Stale, and the model has learned manners: asked again, captioned
		{
			let mut db = db.wlock();
			let key = look::input_hash(&b3);
			let mut stale = db.judgment(&key).unwrap().clone();
			stale.when = 1;
			db.remember(key, stale);
			*up.look_reply.wlock() = LOOKED.into();
		}
		let (p, ..) = pass_once(&env, &*source, &client, &db, &Nudges::default()).await;
		assert_eq!(p.look_calls, 1);
		assert!(!db.rlock().get(&b3).unwrap().caption.is_empty());
		std::fs::remove_dir_all(&dir).ok();
	}

	/// **R18.** Two things the byte door used to get wrong.
	///
	/// A text whose bytes aren't there was refused as "media had no thumb
	/// for it" — true of a photo, nonsense about a note, and the wrong
	/// sentence for the person reading why it was never read. And
	/// `lease_pass` answered a persistent failure with a bare `continue`,
	/// remembering nothing, so the same wedged blobs filled its whole
	/// batch on every pass and nothing behind them was ever leased.
	#[tokio::test]
	async fn a_byte_door_with_no_bytes_says_so_once_and_cools_off() {
		let up = Arc::new(Upstream {
			look_reply: RwLock::new(LOOKED.into()),
			..Default::default()
		});
		let base = fake_box(up.clone()).await;
		let source = fake_media(&up);
		let dir = scratch("no_bytes");
		let mut env = env_at(&base, &dir);
		env.upstream = None;
		let mut db = DB::default();
		let mut facts = BTreeMap::new();
		let gone: Vec<B3> = (0..3u8).map(|i| b3(&format!("{i:02x}"))).collect();
		for (i, b3) in gone.iter().enumerate() {
			facts.insert(*b3, fact("text", &format!("note_{i}.md"), 100));
		}
		db.replace_facts(facts);
		let db = Arc::new(RwLock::new(db));
		up.blobs_gone.wlock().extend(gone.iter().map(B3::to_string));
		let client = reqwest::Client::new();

		let (p, ..) = pass_once(&env, &*source, &client, &db, &Nudges::default()).await;
		assert!(p.leased == 0 && p.look_calls == 0, "{p:?}");
		{
			let db = db.rlock();
			assert_eq!(
				db.judgment(&look::key_of("text", &gone[0], ""))
					.unwrap()
					.refused(),
				Some(NO_BYTES),
				"the read says what is actually missing"
			);
		}
		let asked = up.lease_calls.load(Ordering::SeqCst);
		assert!(asked > 0, "the door was asked");

		// Again: nothing is asked twice — the read's refusal is cooling and
		// so is the lease's, so the batch is free for whatever is behind it
		let (p, ..) = pass_once(&env, &*source, &client, &db, &Nudges::default()).await;
		assert_eq!(
			(p.leased, p.look_calls, p.look_refusals),
			(0, 0, 0),
			"{p:?}"
		);
		assert_eq!(
			up.lease_calls.load(Ordering::SeqCst),
			asked,
			"a wedged blob steps out of the queue instead of filling it forever"
		);
		std::fs::remove_dir_all(&dir).ok();
	}

	/// **P13.** A thumb that isn't there yet costs a round trip and a
	/// refusal row and no model call at all, so the look budget never saw
	/// it: a fresh box whose thumbs are still rendering walked its whole
	/// queue every pass, one sequential GET per image, and did it again
	/// an hour later when the refusals cooled off. Fetches are budgeted
	/// now — the queue's order still decides who goes first.
	#[tokio::test]
	async fn fetches_that_only_ever_refuse_are_budgeted_like_the_calls_are() {
		let up = Arc::new(Upstream {
			look_reply: RwLock::new(LOOKED.into()),
			..Default::default()
		});
		let base = fake_box(up.clone()).await;
		let source = fake_media(&up);
		let dir = scratch("look_fetch_cap");
		let mut env = env_at(&base, &dir);
		env.upstream = None;
		env.look_budget = 1;
		// Twelve pictures and not one thumb behind kurji's door yet
		let mut db = DB::default();
		let mut facts = BTreeMap::new();
		for i in 0..12u8 {
			let b3 = b3(&format!("{i:02x}"));
			facts.insert(b3, fact("image", &format!("shot_{i}.jpg"), 100));
		}
		db.replace_facts(facts);
		let db = Arc::new(RwLock::new(db));
		let client = reqwest::Client::new();

		let (p, ..) = pass_once(&env, &*source, &client, &db, &Nudges::default()).await;
		assert_eq!(
			(p.look_calls, p.look_refusals),
			(0, env.look_budget * FETCH_BUDGET_FACTOR),
			"four fetches, four refusals, no model: {p:?}"
		);
		assert_eq!(
			db.rlock().judgments_len() as u64,
			env.look_budget * FETCH_BUDGET_FACTOR,
			"and only four rows written"
		);
		std::fs::remove_dir_all(&dir).ok();
	}

	/// **R4.** The thumb cap decides *before* the bytes are held. It used
	/// to be checked after `res.bytes()` had the whole answer in memory,
	/// which is no cap at all against a door that answers a gigabyte —
	/// and the landlord clause means these URLs are a household's own
	/// choice and may point anywhere.
	#[tokio::test]
	async fn a_thumb_past_the_cap_is_refused_by_name_and_never_held_whole() {
		let up = Arc::new(Upstream {
			look_reply: RwLock::new(LOOKED.into()),
			..Default::default()
		});
		let base = fake_box(up.clone()).await;
		let source = fake_media(&up);
		let dir = scratch("look_toobig");
		let mut env = env_at(&base, &dir);
		env.upstream = None;
		let b3 = b3("11");
		let mut db = DB::default();
		let mut facts = BTreeMap::new();
		facts.insert(b3, fact("image", "huge.jpg", 100));
		db.replace_facts(facts);
		let db = Arc::new(RwLock::new(db));
		let mut whopper = b"\xFF\xD8\xFF".to_vec();
		whopper.resize(look::THUMB_BYTES_MAX + 1, b'x');
		up.thumbs.wlock().insert(b3.to_string(), whopper);
		let client = reqwest::Client::new();

		let (p, ..) = pass_once(&env, &*source, &client, &db, &Nudges::default()).await;
		assert_eq!(
			(p.look_calls, p.look_refusals, p.blob_bytes),
			(0, 1, 0),
			"no model call, no bytes counted: {p:?}"
		);
		assert_eq!(up.look_calls.load(Ordering::SeqCst), 0);
		assert_eq!(
			db.rlock()
				.judgment(&look::input_hash(&b3))
				.unwrap()
				.refused(),
			Some(look::TOO_BIG),
			"named, and final — a thumb that outweighs the cap always will"
		);
		std::fs::remove_dir_all(&dir).ok();
	}

	/// **R2.** One picture the small model 4xxes on used to abort the
	/// whole pass: nothing cached, a budget unit burned — and because the
	/// look queue is deterministic, the same picture came back to the
	/// front of it next sweep and blocked everything behind it for as
	/// long as the box ran. A 4xx is about *this* picture, so it earns a
	/// named refusal and the look carries on down the queue.
	#[tokio::test]
	async fn a_picture_the_model_wont_take_is_refused_and_the_look_carries_on() {
		let up = Arc::new(Upstream {
			look_reply: RwLock::new(LOOKED.into()),
			look_statuses: RwLock::new([415].into()),
			..Default::default()
		});
		let base = fake_box(up.clone()).await;
		let source = fake_media(&up);
		let dir = scratch("look_415");
		let mut env = env_at(&base, &dir);
		env.upstream = None;
		let (b_bad, b_good) = (b3("11"), b3("22"));
		let mut db = DB::default();
		let mut facts = BTreeMap::new();
		facts.insert(b_bad, fact("image", "odd.jpg", 100));
		facts.insert(b_good, fact("image", "lake.jpg", 100));
		db.replace_facts(facts);
		let db = Arc::new(RwLock::new(db));
		for b3 in [&b_bad, &b_good] {
			up.thumbs
				.wlock()
				.insert(b3.to_string(), b"\xFF\xD8\xFFjpeg".to_vec());
		}
		let client = reqwest::Client::new();
		// The nudge names the head of the queue, so the picture the model
		// won't take is the one everything else waits behind
		let first = Nudges {
			b3s: vec![b_bad],
			..Default::default()
		};

		let (p, ..) = pass_once(&env, &*source, &client, &db, &first).await;
		assert_eq!(
			(p.look_calls, p.look_refusals),
			(2, 1),
			"the refused picture costs one call and the next one is still looked at: {p:?}"
		);
		{
			let db = db.rlock();
			assert_eq!(
				db.judgment(&look::input_hash(&b_bad)).unwrap().refused(),
				Some("the quick model wouldn't take this one (415 Unsupported Media Type)"),
			);
			assert!(db.get(&b_bad).unwrap().caption.is_empty(), "never made up");
			assert!(
				db.get(&b_good)
					.unwrap()
					.caption
					.starts_with("A paddle boat"),
				"the picture behind it was looked at in the very same pass"
			);
		}

		// The refusal cools off like any other: no second try this soon
		let (p, ..) = pass_once(&env, &*source, &client, &db, &first).await;
		assert_eq!((p.look_calls, p.look_refusals), (0, 0), "{p:?}");
		std::fs::remove_dir_all(&dir).ok();
	}

	/// **N5, the look's half.** `ChatErr::Body` is a door answering 200
	/// with something that was never a reply, and the policy above it is
	/// status-shaped, so it used to fall straight through to the `break`:
	/// no caption, no refusal, no give-up counted — and the look queue
	/// hands the same picture back first every sweep. Counted like a 5xx,
	/// it cools off by name and the picture behind it gets its turn.
	#[tokio::test]
	async fn a_picture_the_model_only_garbles_cools_off_and_the_look_carries_on() {
		let up = Arc::new(Upstream {
			look_reply: RwLock::new(LOOKED.into()),
			// A status the table calls fine, and a body nothing can read
			look_statuses: RwLock::new([200, 200, 200].into()),
			..Default::default()
		});
		let base = fake_box(up.clone()).await;
		let source = fake_media(&up);
		let dir = scratch("look_garbled");
		let mut env = env_at(&base, &dir);
		env.upstream = None;
		let (b_bad, b_good) = (b3("ab"), b3("cd"));
		let mut db = DB::default();
		let mut facts = BTreeMap::new();
		facts.insert(b_bad, fact("image", "odd.jpg", 100));
		facts.insert(b_good, fact("image", "lake.jpg", 100));
		db.replace_facts(facts);
		let db = Arc::new(RwLock::new(db));
		for b3 in [&b_bad, &b_good] {
			up.thumbs
				.wlock()
				.insert(b3.to_string(), b"\xFF\xD8\xFFjpeg".to_vec());
		}
		let client = reqwest::Client::new();
		// The nudge names the head of the queue, so the garbled picture is
		// the one everything else waits behind
		let first = Nudges {
			b3s: vec![b_bad],
			..Default::default()
		};

		for pass in 1..=2 {
			let (p, ..) = pass_once(&env, &*source, &client, &db, &first).await;
			assert_eq!(
				(p.look_calls, p.look_refusals),
				(1, 0),
				"pass {pass}: one try, then the rest of the queue waits: {p:?}"
			);
			assert!(
				db.rlock().get(&b_good).unwrap().caption.is_empty(),
				"pass {pass}: below the count the whole queue still waits"
			);
		}

		let (p, ..) = pass_once(&env, &*source, &client, &db, &first).await;
		assert_eq!(
			(p.look_calls, p.look_refusals),
			(2, 1),
			"the third try cools the picture off and the next one is looked at: {p:?}"
		);
		{
			let db = db.rlock();
			assert_eq!(
				db.judgment(&look::input_hash(&b_bad)).unwrap().refused(),
				Some("the quick model kept answering this one with nothing readable"),
				"named — and no status to blame, because the status was fine"
			);
			assert!(db.get(&b_bad).unwrap().caption.is_empty(), "never made up");
			assert!(
				db.get(&b_good)
					.unwrap()
					.caption
					.starts_with("A paddle boat"),
				"the picture behind it was looked at in the very same pass"
			);
		}
		std::fs::remove_dir_all(&dir).ok();
	}

	/// A dropped text is read — its head through the lease, to the small
	/// model — and the read is a caption like any look's.
	#[tokio::test]
	async fn a_text_is_read_by_its_head() {
		// (The stub answers `chat_reply` to a text-only request — a read
		// carries no picture, so that's the one it reads.)
		let up = Arc::new(Upstream {
			chat_reply: RwLock::new(r#"{"caption": "A rental contract for Hauptstr. 5.", "tags": ["contract","rent"], "kind": "document"}"#.into()),
			..Default::default()
		});
		let base = fake_box(up.clone()).await;
		let source = fake_media(&up);
		let dir = scratch("read");
		let mut env = env_at(&base, &dir);
		env.upstream = None;
		let b3 = b3("55");
		let mut db = DB::default();
		let mut facts = BTreeMap::new();
		facts.insert(b3, fact("text", "Mietvertrag.txt", 100));
		db.replace_facts(facts);
		let db = Arc::new(RwLock::new(db));
		up.blobs
			.wlock()
			.insert(b3.to_string(), b"Mietvertrag, Hauptstr. 5".to_vec());
		let client = reqwest::Client::new();

		let (p, ..) = pass_once(&env, &*source, &client, &db, &Nudges::default()).await;
		assert_eq!(p.look_calls, 1, "{p:?}");
		assert_eq!(up.lease_calls.load(Ordering::SeqCst), 1);
		assert_eq!(
			up.look_calls.load(Ordering::SeqCst),
			0,
			"no picture rode the request"
		);
		assert_eq!(up.chat_calls.load(Ordering::SeqCst), 1);
		let db = db.rlock();
		let f = db.get(&b3).unwrap();
		assert_eq!(f.caption, "A rental contract for Hauptstr. 5.");
		assert_eq!(f.look_kind, "document");
		std::fs::remove_dir_all(&dir).ok();
	}

	// ── seam 7: watch discipline ─────────────────────────────────────────

	/// **A broken clock is not youth.** An mtime ahead of this box's own
	/// clock — a camera set to 2050, a FAT drive read in the wrong zone —
	/// can never age past `SETTLE_SECS` by waiting, and `judge_pass` asks
	/// this of *every* member of a group: one such file would hold its
	/// whole directory's judgment for as many years as the stamp is wrong.
	#[test]
	fn a_stamp_ahead_of_the_clock_is_settled_never_forever_young() {
		let now = 1_600_000_000u64;
		let at = |secs: u64| Facts {
			mtime: secs * 1_000_000_000,
			..Default::default()
		};
		let window = lanli::arrivals::settle_secs();
		assert!(
			settled(&at(now + 10 * 365 * 24 * 3600), now, window),
			"a 2050 camera"
		);
		assert!(
			settled(&at(now + 1), now, window),
			"one second ahead is not youth"
		);
		// …and the gate it was built for still holds
		assert!(
			!settled(&at(now), now, window),
			"just written: still landing"
		);
		assert!(
			!settled(&at(now - window / 2), now, window),
			"halfway: still landing"
		);
		assert!(settled(&at(now - window), now, window), "quiet long enough");
		assert!(
			settled(&Facts::default(), now, window),
			"no mtime, never gated"
		);
	}

	/// **Seam 7's gate, the look half** (`docs/kurji.md`, "The watched
	/// home"): a hash younger than `SETTLE_SECS` — a build's own output,
	/// still being rewritten — spends no look at all; the same content
	/// once its mtime goes quiet is looked at on the very next pass.
	#[tokio::test]
	async fn a_look_waits_for_a_young_mtime_to_settle() {
		let up = Arc::new(Upstream {
			look_reply: RwLock::new(LOOKED.into()),
			..Default::default()
		});
		let base = fake_box(up.clone()).await;
		let source = fake_media(&up);
		let dir = scratch("settle_look");
		let mut env = env_at(&base, &dir);
		env.upstream = None; // the look alone
		let client = reqwest::Client::new();

		let b3 = b3("aa");
		let mut db = DB::default();
		let mut facts = BTreeMap::new();
		let now = get_secs();
		facts.insert(b3, Facts {
			kind: "image".into(),
			name: "shot.jpg".into(),
			media: "id_a".into(),
			owners: ["anna".to_string()].into(),
			mtime: now * 1_000_000_000, // just written — the desk, not the library
			..Default::default()
		});
		db.replace_facts(facts);
		let db = Arc::new(RwLock::new(db));
		up.thumbs
			.wlock()
			.insert(b3.to_string(), b"\xFF\xD8\xFFjpeg".to_vec());

		let (p, ..) = pass_once(&env, &*source, &client, &db, &Nudges::default()).await;
		assert_eq!(p.look_calls, 0, "too young to spend a look on: {p:?}");
		assert_eq!(up.look_calls.load(Ordering::SeqCst), 0);

		// The same hash, quiet for a while now — it's looked at like anything
		// else, no different call, no second stamp
		let mut facts = BTreeMap::new();
		facts.insert(b3, Facts {
			kind: "image".into(),
			name: "shot.jpg".into(),
			media: "id_a".into(),
			owners: ["anna".to_string()].into(),
			mtime: (now.saturating_sub(lanli::arrivals::settle_secs() + 10)) * 1_000_000_000,
			..Default::default()
		});
		db.wlock().replace_facts(facts);
		let (p2, ..) = pass_once(&env, &*source, &client, &db, &Nudges::default()).await;
		assert_eq!(p2.look_calls, 1, "{p2:?}");
		assert_eq!(up.look_calls.load(Ordering::SeqCst), 1);
	}

	/// A fact with no mtime at all (a drop with nothing to report, or a
	/// fixture with no clock) is never gated — only real evidence of youth
	/// can make something too young.
	#[tokio::test]
	async fn a_hash_with_no_mtime_is_never_gated() {
		let up = Arc::new(Upstream {
			look_reply: RwLock::new(LOOKED.into()),
			..Default::default()
		});
		let base = fake_box(up.clone()).await;
		let source = fake_media(&up);
		let dir = scratch("settle_no_mtime");
		let mut env = env_at(&base, &dir);
		env.upstream = None;
		let client = reqwest::Client::new();

		let b3 = b3("aa");
		let mut db = DB::default();
		let mut facts = BTreeMap::new();
		facts.insert(b3, fact("image", "shot.jpg", 10));
		db.replace_facts(facts);
		let db = Arc::new(RwLock::new(db));
		up.thumbs
			.wlock()
			.insert(b3.to_string(), b"\xFF\xD8\xFFjpeg".to_vec());

		let (p, ..) = pass_once(&env, &*source, &client, &db, &Nudges::default()).await;
		assert_eq!(p.look_calls, 1, "no mtime, no gate: {p:?}");
	}

	/// **Seam 7's gate, the judgment half**: one member still landing holds
	/// the whole group back — the pile isn't finished arriving — and the
	/// same group judges on schedule the moment every member has gone
	/// quiet.
	#[tokio::test]
	async fn a_group_with_one_young_member_waits_to_be_judged() {
		let up = Arc::new(Upstream {
			chat_reply: RwLock::new(GOOD.into()),
			..Default::default()
		});
		let base = fake_box(up.clone()).await;
		let source = fake_media(&up);
		let dir = scratch("settle_judge");
		let mut env = env_at(&base, &dir);
		env.chat = None; // the judgment alone
		let db = db_with(vec![("hosts/a/taxes", 4)]);
		let client = reqwest::Client::new();

		let age_all_but_one = |db: &LockedAtomic<DB>, young: bool| {
			let mut db = db.wlock();
			let now = get_secs();
			let old = now.saturating_sub(lanli::arrivals::settle_secs() + 10) * 1_000_000_000;
			let mut facts: BTreeMap<B3, Facts> =
				db.facts_iter().map(|(b, f)| (*b, f.clone())).collect();
			for (i, f) in facts.values_mut().enumerate() {
				f.mtime = if young && i == 0 {
					now * 1_000_000_000
				} else {
					old
				};
			}
			db.replace_facts(facts);
		};
		age_all_but_one(&db, true);

		let (p, ..) = pass_once(&env, &*source, &client, &db, &Nudges::default()).await;
		assert_eq!(p.judge_calls, 0, "one young member holds the pile: {p:?}");

		age_all_but_one(&db, false);
		let (p2, ..) = pass_once(&env, &*source, &client, &db, &Nudges::default()).await;
		assert_eq!(p2.judge_calls, 1, "{p2:?}");
	}

	/// **Churn queues last**: a directory whose own member set keeps
	/// changing sorts behind a quiet one, even though it would win on size
	/// alone — the desk, not the library, gets the back of the budget.
	#[tokio::test]
	async fn a_churny_group_queues_behind_a_quiet_one_even_though_it_would_win_on_size() {
		let up = Arc::new(Upstream {
			chat_reply: RwLock::new(GOOD.into()),
			..Default::default()
		});
		let base = fake_box(up.clone()).await;
		let source = fake_media(&up);
		let dir = scratch("churn");
		let mut env = env_at(&base, &dir);
		env.chat = None; // the judgment alone
		env.judge_budget = 1;
		let db = db_with(vec![("hosts/a/big", 8), ("hosts/a/small", 3)]);

		// First observation: both seen once today, neither churny yet. Real
		// time on purpose — `pass_once` marks churn itself on every call
		// (with `get_secs()`), and a mismatched day would reset these counts
		// out from under the test the moment it runs.
		db.wlock().mark_churn(get_secs());

		// "big" loses a member under our nose — a build rewriting its own
		// output, say — while "small" sits still
		{
			let mut db = db.wlock();
			let mut dirs = db.dirs().clone();
			let big = dirs.get_mut("hosts/a/big").unwrap();
			let gone = big.files.iter().next().cloned().unwrap();
			big.files.remove(&gone);
			big.total_files -= 1;
			db.set_dirs(dirs);
		}
		db.wlock().mark_churn(get_secs()); // same day: bumps "big" to 2

		let client = reqwest::Client::new();
		let (p, ..) = pass_once(&env, &*source, &client, &db, &Nudges::default()).await;
		assert_eq!(p.judge_calls, 1);
		let db_r = db.rlock();
		assert!(
			db_r.judged().contains_key("hosts/a/small")
				&& !db_r.judged().contains_key("hosts/a/big"),
			"the churny one queues behind the quiet one, size be damned"
		);
	}

	/// Attach a judgment to a group the way the pass does — under its own
	/// input's key, with the `Judged` memory that names it. The render
	/// tests need a group's placard without running a pass (and without a
	/// model), which is what the retired directory prompt's fallback used
	/// to lend them.
	fn judge_group_now(db: &mut DB, id: &str, when: u64, output: serde_json::Value) {
		let g = db.groups().get(id).expect("the group").clone();
		let input = judge::canonical_input(db, &g, None);
		let key = judge::input_hash(&input);
		db.remember(key, Judgment {
			model: "big".into(),
			output,
			tokens: 1,
			when,
		});
		let memory = judge::Marks::of(db, &g).judged(&key, when);
		db.judged_mut().insert(id.to_string(), memory);
	}

	/// **Item 8's decay.** A label inherited down a tree gets weaker with
	/// every directory it falls through — the number `docs/kurji.md` has
	/// been describing all along and the render carried as a bare string.
	/// Two directories down is `0.85²` of the ancestor's own confidence,
	/// and around there it slips under the floor and stops answering the
	/// default question, which is the honest end of a guess that was never
	/// about this folder.
	#[test]
	fn an_inherited_label_weakens_one_directory_at_a_time() {
		let db = db_with(vec![
			("hosts/a/proj", 1),
			("hosts/a/proj/src", 1),
			("hosts/a/proj/src/deep", 1),
		]);
		judge_group_now(
			&mut db.wlock(),
			"hosts/a/proj",
			1,
			json!({ "what": "a checkout", "shelf": "keep",
				"label": "code", "confidence": 0.8, "reason": "" }),
		);
		let (labels, _) = render_labels(&db.rlock());
		let code = labels.get("code").expect("the ancestor filed one");
		let score = |dir: &str| {
			let db = db.rlock();
			let b3 = db.groups().get(dir).unwrap().members[0];
			*code
				.get(&b3)
				.unwrap_or_else(|| panic!("{dir} carries none"))
		};
		assert_eq!(score("hosts/a/proj"), 0.8, "the judgment's own word");
		assert_eq!(score("hosts/a/proj/src"), 0.8 * UP_DECAY, "one down");
		assert_eq!(
			score("hosts/a/proj/src/deep"),
			0.8 * UP_DECAY * UP_DECAY,
			"two down"
		);

		// The default question stops where the guess does — and the widest
		// detent still finds it, because the index kept it
		let mut db_w = db.wlock();
		db_w.set_labels_events(labels.clone(), BTreeMap::new());
		let facet = db_w.facet("anna", "label/code").unwrap();
		assert_eq!(
			facet["files"].as_array().unwrap().len(),
			2,
			"0.578 is under the floor: {facet}"
		);
		assert_eq!(
			db_w
				.resolve(
					"anna",
					&[lanli::resolve::Filter {
						label: Some("code".into()),
						min: Some(0.01),
						..Default::default()
					}],
					&lanli::near::Vectors::default()
				)
				.0
				.len(),
			3,
			"kept, not shown — a looser ask reaches the whole tree"
		);
	}

	/// **C7.** A member a part names wears that part's placard, not the
	/// group's — and that used to hold for the label and not the event.
	/// The group's occasion was filed on every member *before* the parts
	/// had populated `named`, so a part-named member ended up under two
	/// occasions while its label loop, filtering the very same set, gave
	/// it one.
	#[test]
	fn a_part_named_member_wears_the_parts_occasion_and_not_the_groups() {
		let db = db_with(vec![("hosts/a/scans", 3)]);
		let named = {
			let db = db.rlock();
			let g = db.groups().get("hosts/a/scans").unwrap();
			*g.members
				.iter()
				.find(|b3| db.get(b3).unwrap().name == "scans_0.txt")
				.expect("the part names one of them")
		};
		judge_group_now(
			&mut db.wlock(),
			"hosts/a/scans",
			1,
			json!({ "what": "the lake trip", "shelf": "keep",
				"event": "the lake trip", "confidence": 0.9, "reason": "",
				"parts": [ { "b3s": [named.to_string()], "what": "the receipts",
					"shelf": "keep", "label": "finances", "event": "tax season" } ] }),
		);
		let db_r = db.rlock();
		let (_, events) = render_labels(&db_r);
		assert!(
			events["tax season"].contains_key(&named),
			"the part's own occasion: {events:?}"
		);
		assert!(
			!events["the lake trip"].contains_key(&named),
			"and not the group's on top of it: {events:?}"
		);
		assert_eq!(
			events["the lake trip"].len(),
			2,
			"the two the part said nothing about: {events:?}"
		);
	}

	/// An event and a part's own label used to file with no confidence
	/// check at all — they behaved as if the model were certain. They
	/// carry the judgment's real confidence now, like every other thing it
	/// said in the same breath.
	#[test]
	fn an_event_and_a_parts_label_are_worth_what_the_judgment_was_worth() {
		let db = db_with(vec![("hosts/a/scans", 2)]);
		let named = {
			let db = db.rlock();
			let g = db.groups().get("hosts/a/scans").unwrap();
			*g.members
				.iter()
				.find(|b3| db.get(b3).unwrap().name == "scans_0.txt")
				.expect("the part names one of them")
		};
		judge_group_now(
			&mut db.wlock(),
			"hosts/a/scans",
			1,
			json!({ "what": "a lake trip, maybe", "shelf": "keep",
				"event": "the lake trip", "confidence": 0.45, "reason": "",
				"parts": [ { "b3s": [named.to_string()], "what": "the receipts",
					"shelf": "keep", "label": "finances" } ] }),
		);
		let (labels, events) = render_labels(&db.rlock());
		assert!(
			events["the lake trip"].values().all(|s| *s == 0.45),
			"{events:?}"
		);
		assert!(
			labels["finances"].values().all(|s| *s == 0.45),
			"a part carries no confidence of its own: {labels:?}"
		);
	}

	/// **A model the keeper swapped invalidates, never inherits.** The two
	/// spends whose cache row *is* the derivation's own input — the look and
	/// the listen — ask under a key that names the capability and never the
	/// row behind it, so the old answer is found under the very same key
	/// after a swap: not an answer, and the spend asks again rather than
	/// serving words another model wrote.
	#[test]
	fn a_look_and_a_listen_another_model_answered_are_asked_again() {
		let mut db = DB::default();
		let env = PassEnv::default();
		let content = b3("aa");
		let look_key = look::key_of("image", &content, "");
		db.remember(
			look_key,
			look::judgment_of(
				"small-a",
				&look::Look {
					caption: "a lake".into(),
					..Default::default()
				},
				1,
				7,
			),
		);
		let heard_key = hear::input_hash(&content, false);
		db.remember(
			heard_key,
			hear::judgment_of(
				"ears-a",
				&hear::Heard {
					text: "may it please the court".into(),
					cues: vec![],
				},
				7,
			),
		);

		// The models that answered are the ones in force: free answers.
		db.set_in_force(lanli::db::InForce {
			quick: "small-a".into(),
			hear: "ears-a".into(),
			..Default::default()
		});
		assert!(matches!(
			LookSpend::cached(&env, &db, &content, &look_key, 8),
			Cached::Hit
		));
		assert!(matches!(
			HearSpend::cached(&env, &db, &content, &heard_key, 8),
			Cached::Hit
		));

		// Swapped: the same keys, and no answer behind either.
		db.set_in_force(lanli::db::InForce {
			quick: "small-b".into(),
			hear: "ears-b".into(),
			..Default::default()
		});
		assert!(
			matches!(
				LookSpend::cached(&env, &db, &content, &look_key, 8),
				Cached::Ask
			),
			"a swapped look model re-asks"
		);
		assert!(
			matches!(
				HearSpend::cached(&env, &db, &content, &heard_key, 8),
				Cached::Ask
			),
			"a swapped transcriber re-asks"
		);

		// Bound back to what answered, the very same rows stand again — and
		// the keys never moved with the binding.
		db.set_in_force(lanli::db::InForce {
			quick: "small-a".into(),
			hear: "ears-a".into(),
			..Default::default()
		});
		assert!(matches!(
			LookSpend::cached(&env, &db, &content, &look_key, 8),
			Cached::Hit
		));
		assert!(matches!(
			HearSpend::cached(&env, &db, &content, &heard_key, 8),
			Cached::Hit
		));

		// **A refusal keeps its own TTL semantics.** The guard decides whose
		// row it is; the cooling decides when the question may be asked, and
		// that is unchanged.
		db.remember(
			heard_key,
			judgment::refusal("ears-a", "the reply wasn't the shape", 100),
		);
		assert!(matches!(
			HearSpend::cached(&env, &db, &content, &heard_key, 120),
			Cached::Held
		));
		assert!(matches!(
			HearSpend::cached(
				&env,
				&db,
				&content,
				&heard_key,
				100 + judgment::REFUSAL_TTL_SECS
			),
			Cached::Ask
		));
	}
}
