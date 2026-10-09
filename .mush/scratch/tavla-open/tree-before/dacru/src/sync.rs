//! The wire half: one connection home, the same views the app eats.
//!
//! Reads are `client::cache` + the tree; freshness arrives as resource
//! pings and the answer is always "re-request the view", exactly like the
//! app's stores (`maybe_request_views`). Writes arrive from the fs side
//! as [`Action`]s through the [`Outbox`] — already on disk, the fs side
//! nudges — and leave through the client core's verbs: the journal for
//! value edits, plus the one delete, which is
//! [`client::chunk::delete_notes`]'s (nothing here spells a wire shape).
//! Nothing about any of it is dacru-special — `views/notes`,
//! `chunks/<id>`, `chunks/<id>/value`, and the same `DELETE /chunk/chunks`
//! the app uses.
//!
//! The other rooms' wire is the [`Courier`]'s, on this same runtime
//! (D9): the syncer hands it every fresh token and pokes it when the node
//! comes back; the rooms themselves never dial. An outbox line leaves
//! only once its write is in the core's journal — the ack never outruns
//! the disk — and a delete is a write too: nobody answering keeps the
//! line and tries again, the node's final no drops it and the resync
//! shows what stood.

use std::{
	collections::{HashMap, HashSet},
	path::PathBuf,
	sync::{Arc, Mutex},
	time::{Duration, Instant},
};

use client::{
	cache::Cache,
	chunk::{Deleted, delete_notes},
	conn::{Config, Event, Handle, Status},
	journal::Outcome,
	secret::TokenStore,
};
use log::{info, warn};
use serde::Deserialize;
use tokio::sync::mpsc::UnboundedReceiver;

use crate::{
	clock,
	courier::{Backoff, Courier},
	lock::LockOk,
	outbox::Outbox,
	paths, status,
	tree::{Id, Note},
	world::{Action, World},
};

/// How often the mount looks at the token file: `dacru login` (and
/// `logout`) write it from another process, and a mount that's up should
/// notice on its own, not at the next remount.
const TOKEN_POLL: Duration = Duration::from_secs(15);

/// The poll cadence in force: [`TOKEN_POLL`], unless `DACRU_TOKEN_POLL_MS`
/// names a positive count of milliseconds. That env var is a test's knob,
/// never a mount's setting — a suite that writes a token file shouldn't wait
/// out the shipped quarter-minute.
fn token_poll() -> Duration {
	std::env::var("DACRU_TOKEN_POLL_MS")
		.ok()
		.and_then(|v| v.parse().ok())
		.filter(|ms| *ms > 0)
		.map_or(TOKEN_POLL, Duration::from_millis)
}

/// Where the mount keeps its own index in the cache: the ids it knew at
/// last sync, so a cold start serves yesterday's tree before the wire
/// answers.
pub(crate) const IDS: &str = "dacru/ids";

/// Where the mount keeps the notes it can't see past the second of
/// ([`Running::note_the_second`]) — beside the tree it doubts, because
/// the window it covers is the one where nothing is mounted.
const UNSURE: &str = "dacru/unsure";

/// How many notes a resync asks about at once (P8).
///
/// One socket, several asks in flight: the reply ids keep the answers apart
/// (`common::socket`), so a cold reconnect with M stale notes costs about
/// M/4 waits instead of 2M. This is *not* a fan-out of fresh dials — those
/// meet a real per-IP rate limit — it is the send lane's `in_flight()` wave,
/// on the connection the mount already holds.
const RESYNC_WINDOW: usize = 4;

/// How many lines may fail in one pass of the outbox before it gives up on
/// the rest of the queue.
///
/// A line that can't leave no longer holds the ones behind it — but the
/// only line here that costs a round trip is a delete (a value write lands
/// in the core's own journal, which is local and never "offline"), and
/// after a few of those in a row the honest reading is that the wire is
/// down rather than that a few particular notes are unwelcome. Asking
/// about the rest of the queue then buys one connection attempt each to
/// learn the same thing. The ones stepped over lose nothing: they are
/// queued, and the next pass starts from the head.
const STUMBLES: usize = 4;

/// How long the cache may go unwritten, and how many turns of the loop
/// (P2).
///
/// The cache is a **projection**: the notes' journal and the outbox are the
/// durable truth, and everything in here is re-fetchable from `views/notes`.
/// Its one job is serving yesterday's tree before the wire answers, so
/// losing the last few seconds of it costs a colder start and nothing else —
/// while writing it per event serialized and fsync'd every note's value on
/// every ping. A stale entry is self-correcting too: the resync's freshness
/// check re-asks for anything whose `modified` moved, and its sweep drops
/// anything the node no longer lists.
const CACHE_INTERVAL: Duration = Duration::from_secs(5);
const CACHE_TURNS: usize = 64;

/// Whether the cache is written down now: a full-ish batch of events, or the
/// interval, whichever comes first. Nothing is ever *lost* by saying no —
/// the flush is a no-op when nothing changed, and the loop always writes it
/// down on the way out.
fn write_down(turns: usize, since: Duration) -> bool {
	turns >= CACHE_TURNS || since >= CACHE_INTERVAL
}

/// One row of `views/notes` — only what staleness needs
#[derive(Deserialize)]
struct NoteRow {
	id: String,
	#[serde(default)]
	modified: Option<u64>,
}

/// Primes the world from the cache: last-known views, served instantly.
pub fn prime(world: &Arc<Mutex<World>>, cache: &Cache) {
	let ids: Vec<String> = cache
		.get(IDS)
		.and_then(|v| serde_json::from_str(v).ok())
		.unwrap_or_default();
	let mut world = world.lock_ok();
	for id in &ids {
		let Some(view) = cache.get(&format!("chunks/{id}")) else {
			continue;
		};
		let value = cached_value(cache, id).unwrap_or_default();
		if let Some(note) = Note::from_view(view, value) {
			world.tree.upsert(note);
		}
	}
	world.rebuild();
	if !ids.is_empty() {
		info!("Serving {} notes from the cache.", world.tree.len());
	}
}

/// The value resource's reply is a JSON string; the cache holds it raw
fn cached_value(cache: &Cache, id: &str) -> Option<String> {
	serde_json::from_str(cache.get(&format!("chunks/{id}/value"))?).ok()
}

/// What carrying out an outbox line came to.
enum Carried {
	/// The line can leave the outbox.
	Done,
	/// Nobody answered (or nobody could take it): the line stays, and
	/// goes again later.
	Later,
}

pub struct Syncer {
	pub handle: Handle,
	pub cache: Cache,
	pub world: Arc<Mutex<World>>,
	/// For the one delete verb, same door as the stream
	pub cfg: Config,
	pub token: Option<String>,
	/// The other rooms' wire: it dials with the token we hand it, and
	/// drains the tree room's queue when we poke it
	pub courier: Courier,
	/// The data dir, for the signed-out marker `dacru status` reads
	pub data: PathBuf,
	/// Since when the node stopped knowing us, while it does
	pub signed_out_since: Option<u64>,
	/// This device's own writes still waiting for the owner
	pub waiting: usize,
	/// The fs side's saves, on disk already; the nudge says there's news
	pub outbox: Outbox,
	/// When the outbox goes again after nobody answered
	pub retry_at: Option<Instant>,
}

/// The retry ladders of the lines that couldn't leave — **one per line,
/// not one for the queue**.
///
/// The outbox is FIFO and the syncer is its one reader, so a line nobody
/// can take holds up what is behind it. What made that worse was one flat
/// thirty-second wait for the whole queue, whatever had failed and however
/// often: a blip cost half a minute, and a node that had been down for an
/// hour was asked exactly as often as one that stumbled once. Now the line
/// that failed carries its own ladder — [`Backoff`], the drainers' — so a
/// blip costs seconds, a line that keeps failing stops hammering, and the
/// *next* line to fail starts fresh rather than inheriting the patience its
/// neighbour earned.
#[derive(Default)]
struct Ladders(HashMap<String, Backoff>);

impl Ladders {
	/// How long this line waits before it goes again.
	fn again(&mut self, op: &str) -> Duration {
		self.0.entry(op.to_owned()).or_default().again()
	}

	/// It left the outbox: its ladder goes with it.
	fn done(&mut self, op: &str) { self.0.remove(op); }

	/// The queue emptied, or the node came back: everybody starts over.
	fn reset(&mut self) { self.0.clear(); }
}

/// The syncer, running — the wiring it was handed plus what it has
/// learned since.
///
/// [`Syncer`] is what the mount *hands over*: `main.rs` builds it field by
/// field and so does the it-suite, and every one of those fields is
/// something a caller can know before the first event. None of what is
/// below is. Keeping the two apart lets the loop grow a memory without
/// every construction site having to name it — and the [`Deref`] means the
/// loop still reads as one thing.
///
/// [`Deref`]: std::ops::Deref
struct Running {
	syncer: Syncer,
	/// The notes this mount is holding — every one it has taken from the
	/// owner and not since let go of. A note **missing** from the tree that
	/// is in here is one the fs side unlinked, and the owner's copy of it
	/// must not go back in the folder ([`Running::land`]).
	holding: HashSet<Id>,
	/// The notes whose delete is on the wire right now — what the owner
	/// still says about them is news about something this device has
	/// already let go of ([`Running::land`]).
	deleting: HashSet<Id>,
	/// The notes we landed inside their own `modified` second, and so
	/// cannot see past ([`Running::note_the_second`]). Kept in the cache
	/// too, because the window is the one where nothing is mounted.
	unsure: HashSet<Id>,
	/// One retry ladder per outbox line that couldn't leave.
	ladders: Ladders,
}

impl std::ops::Deref for Running {
	type Target = Syncer;

	fn deref(&self) -> &Syncer { &self.syncer }
}

impl std::ops::DerefMut for Running {
	fn deref_mut(&mut self) -> &mut Syncer { &mut self.syncer }
}

impl Syncer {
	/// Consumes the event stream and the fs's outbox until the core
	/// stops. What the last mount left in the outbox goes first.
	pub async fn run(
		self,
		events: UnboundedReceiver<Event>,
		nudges: UnboundedReceiver<()>,
		token_store: impl TokenStore,
	) {
		Running::new(self).turn(events, nudges, token_store).await
	}
}

impl Running {
	fn new(syncer: Syncer) -> Self {
		// What the last mount was unsure about is still true: nothing has
		// been watching this tree in between
		let unsure: HashSet<Id> = syncer
			.cache
			.get(UNSURE)
			.and_then(|v| serde_json::from_str::<Vec<Id>>(v).ok())
			.unwrap_or_default()
			.into_iter()
			.collect();
		// …and what the cold start already put in the tree is already ours
		let holding = syncer
			.world
			.lock_ok()
			.tree
			.ids()
			.cloned()
			.collect::<HashSet<Id>>();
		Self {
			syncer,
			holding,
			deleting: HashSet::new(),
			unsure,
			ladders: Ladders::default(),
		}
	}

	async fn turn(
		mut self,
		mut events: UnboundedReceiver<Event>,
		mut nudges: UnboundedReceiver<()>,
		token_store: impl TokenStore,
	) {
		let mut token_at = tokio::time::interval(token_poll());
		token_at.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
		self.carry_out().await;
		let mut written_at = Instant::now();
		let mut turns = 0usize;
		loop {
			tokio::select! {
				ev = events.recv() => {
					let Some(ev) = ev else { break };
					self.on_event(ev, &token_store).await;
				},
				n = nudges.recv() => {
					let Some(()) = n else { break };
					self.carry_out().await;
				},
				_ = async {
					match self.retry_at {
						Some(at) => tokio::time::sleep_until(at.into()).await,
						None => std::future::pending::<()>().await,
					}
				} => {
					self.carry_out().await;
				},
				_ = token_at.tick() => {
					// A `dacru login` (or `logout`) from another terminal: the
					// mount picks it up here, and the core reconnects with it.
					// The core's own renewals land in the file first, so they
					// never read as news.
					let stored = token_store.get();
					if stored != self.token {
						info!("The token changed on disk; reconnecting with it.");
						self.token = stored.clone();
						self.courier.set_token(stored.clone());
						self.handle.set_token(stored);
					}
				},
			}
			turns += 1;
			if write_down(turns, written_at.elapsed()) {
				self.cache.flush().ok();
				written_at = Instant::now();
				turns = 0;
			}
		}
		// The way out is the one time it isn't a throttle question
		self.cache.flush().ok();
	}

	/// The node stopped knowing us — badged on the root, marked for
	/// `dacru status`, and said once on the terminal when it is news: a
	/// token we held and the door wouldn't renew. No token at all is a
	/// logout the person did themselves (or a mount that said so at start).
	/// The mount serves on; nothing else changes.
	fn on_signed_out(&mut self) {
		if self.signed_out_since.is_some() {
			return;
		}
		let now = clock::now_secs();
		self.signed_out_since = Some(now);
		self.world.lock_ok().signed_out = Some(now);
		std::fs::write(paths::signed_out(&self.data), now.to_string()).ok();
		if self.token.is_some() {
			eprintln!(
				"Signed out — your edits stay here until you're back ({}). `dacru login <user>` to reconnect.",
				waiting(self.waiting + self.outbox.pending_count())
			);
		}
	}

	/// Somebody again, after a stretch as nobody.
	fn on_signed_in(&mut self) {
		if self.signed_out_since.take().is_none() {
			return;
		}
		self.world.lock_ok().signed_out = None;
		std::fs::remove_file(paths::signed_out(&self.data)).ok();
		if self.waiting > 0 {
			eprintln!("Signed in again — sending {}.", edits(self.waiting));
		} else {
			eprintln!("Signed in again.");
		}
	}

	async fn on_event(&mut self, ev: Event, token_store: &impl TokenStore) {
		match ev {
			Event::Status(Status::Online) => {
				self.on_signed_in();
				// The node is back: every queue goes now — the tree's, the
				// dock's, and whatever the outbox was waiting to retry. None
				// of their backoffs mean anything any more.
				self.courier.poke();
				self.retry_at = None;
				self.ladders.reset();
				self.resync().await;
				self.carry_out().await;
			},
			Event::Status(Status::SignedOut) => self.on_signed_out(),
			Event::Status(_) => {},
			Event::Message(m) => self.on_message(m.resource, m.value).await,
			Event::Pending { resources, count } => {
				self.waiting = count;
				let cleared = self.on_pending(resources);
				// The owner answered: converge on its truth (and its
				// `value_hash`, the base the next edit rides under)
				self.refresh_many(&cleared).await;
				self.world.lock_ok().rebuild();
			},
			// A fresh session, renewed by the core. Saved before anything else,
			// so a restart keeps it — and the other rooms dial with it too.
			Event::Token(token) => {
				self.token = Some(token.clone());
				if let Err(err) = token_store.set(&token) {
					warn!("Couldn't save the renewed session ({err}); it lives in memory only.");
				}
				self.courier.set_token(Some(token));
			},
			Event::Acked {
				op, outcome, id, ..
			} => {
				if outcome == Outcome::Conflict {
					// The copy lands beside the original by the usual pings
					info!("A write conflicted; the owner kept both ({op}).");
				}
				if let Some(id) = id {
					self.world.lock_ok().clear_dirty(std::slice::from_ref(&id));
					self.refresh(&id, None).await;
					self.world.lock_ok().rebuild();
				}
			},
			Event::Refused {
				resource, reason, ..
			} => {
				// It stays in the journal, and stays visible: silently
				// dropping someone's note is the one thing this whole
				// design exists to prevent
				warn!("The owner refused a write to {resource}: {reason}");
			},
			Event::Reminted { from, to } => self.on_reminted(&from, &to).await,
		}
	}

	/// Everything the outbox holds, oldest first; each line leaves once
	/// it's been carried out — a write once the core's journal has it (its
	/// journal retries from there), a delete once the node answered. A
	/// line nobody could take stays, in order, and goes again on a ladder
	/// of its own ([`Ladders`]).
	async fn carry_out(&mut self) {
		self.retry_at = None;
		// A new pass: whatever was stepped over last time goes again
		self.outbox.retry_all();
		// The notes whose turn has already been missed this pass. A line
		// that can't leave no longer holds the ones behind it — but a
		// *note's own* lines keep their order, because putting an older save
		// on the wire after a newer one is how a note comes back wrong.
		let mut stuck: HashSet<Id> = HashSet::new();
		let mut stumbles = 0;
		while let Some((op, action)) = self.outbox.next() {
			let about = action.about().map(str::to_owned);
			if waits_its_turn(&stuck, &action) {
				self.outbox.defer(&op);
				continue;
			}
			match self.on_action(action).await {
				Carried::Done => {
					self.outbox.done(&op);
					self.ladders.done(&op);
				},
				Carried::Later => {
					let wait = self.ladders.again(&op);
					let at = Instant::now() + wait;
					self.retry_at = Some(self.retry_at.map_or(at, |soon| soon.min(at)));
					// This one waits; the rest of the queue doesn't have to
					self.outbox.defer(&op);
					stuck.extend(about);
					stumbles += 1;
					if stumbles >= STUMBLES {
						return;
					}
				},
			}
		}
		if stumbles == 0 {
			self.ladders.reset();
		}
	}

	/// A syscall's outcome, carried out on the wire
	async fn on_action(&mut self, action: Action) -> Carried {
		match action {
			Action::Write {
				resource,
				value,
				base,
			} => {
				// Raw markdown: reads come back JSON-encoded, but a write's
				// value is the text itself — same asymmetry the app speaks.
				// Answered once the core's journal holds it: the outbox line
				// leaves only then, so the fsync's ack never outruns the disk.
				let sent = self
					.handle
					.write_journaled(&resource, &value, base.as_deref())
					.await;
				match sent {
					// The core has it, and publishes its queue the moment it
					// takes one — so the next pending list names this note, and
					// the one after it that doesn't is the owner's answer
					// ([`answered`])
					Ok(_) => Carried::Done,
					Err(why) => {
						warn!("The core couldn't take a save for {resource} ({why}); keeping it.");
						Carried::Later
					},
				}
			},
			// A delete is a write: nobody answering keeps the line (the
			// same 401/408/429/5xx carve-out every other write gets); the
			// node's final no drops it, and the resync shows what stood.
			Action::Delete { id } => {
				// From here until the node has answered, this device has let
				// the note go: an owner's view of it that was already in the
				// air must not put the file back ([`Running::land`]).
				self.deleting.insert(id.clone());
				let ids = [id.as_str()];
				let answer = delete_notes(&self.cfg, self.token.as_deref(), &ids).await;
				match answer {
					Deleted::Gone => {
						self.deleting.remove(&id);
						self.holding.remove(&id);
						self.cache.remove(&format!("chunks/{id}"));
						self.cache.remove(&format!("chunks/{id}/value"));
						self.forget_unsure(&id);
						Carried::Done
					},
					Deleted::Later(why) => {
						warn!("The node couldn't take the delete of {id} yet: {why}");
						Carried::Later
					},
					Deleted::Kept(why) => {
						// The file comes back — a refused delete must be seen, so
						// this mount stops calling the note one it let go of
						self.deleting.remove(&id);
						self.holding.remove(&id);
						warn!("The node kept {id}: {why}");
						self.resync().await;
						Carried::Done
					},
				}
			},
		}
	}

	/// The full round: list, drop the dead, refresh the stale.
	async fn resync(&mut self) {
		let list = match self.handle.request("views/notes", None).await {
			Ok(Some(v)) => v,
			Ok(None) => return,
			Err(err) => {
				warn!("views/notes: {err}");
				return;
			},
		};
		let Ok(rows) = serde_json::from_str::<Vec<NoteRow>>(&list) else {
			warn!("views/notes answered something that isn't a list of notes");
			return;
		};

		let alive: HashSet<&str> = rows.iter().map(|r| r.id.as_str()).collect();
		let dead: Vec<String> = {
			let world = self.world.lock_ok();
			world
				.tree
				.ids()
				// A dirty id the list doesn't know is a birth on its way
				// out, not a death
				.filter(|id| !alive.contains(id.as_str()) && !world.is_dirty(id))
				.cloned()
				.collect()
		};
		for id in &dead {
			self.world.lock_ok().tree.remove(id);
			self.cache.remove(&format!("chunks/{id}"));
			self.cache.remove(&format!("chunks/{id}/value"));
		}
		let here: HashSet<Id> = {
			let mut world = self.world.lock_ok();
			// The listings follow the sweep **now**, not at the end of the
			// round. The refreshes below are round trips — a cold reconnect
			// spends seconds on them — and until something rebuilds, `readdir`
			// keeps offering a file whose note this mount has already agreed is
			// gone. A note that hasn't arrived yet is honest; one that is gone
			// and still listed is a lie.
			if !dead.is_empty() {
				world.rebuild();
			}
			world.tree.ids().cloned().collect()
		};
		// What this mount is holding: what's here, plus what it let go of that
		// the node still lists — that second half is a delete still on its
		// way, and the whole reason [`Self::land`] can tell it from a note we
		// have simply never seen.
		self
			.holding
			.retain(|id| here.contains(id) || alive.contains(id.as_str()));
		let doubted = self.unsure.len();
		self.unsure.retain(|id| alive.contains(id.as_str()));
		if self.unsure.len() != doubted {
			self.remember_unsure();
		}

		let stale: Vec<Id> = rows
			.iter()
			.filter(|row| !self.is_fresh(row))
			.map(|row| row.id.clone())
			.collect();
		self.refresh_many(&stale).await;

		let mut ids: Vec<&str> = alive.into_iter().collect();
		ids.sort_unstable();
		self
			.cache
			.set(IDS, &serde_json::to_string(&ids).unwrap_or_default());
		// …and the count beside the cache, so `dacru status` can answer "how
		// many notes are here" without parsing every note in it (P12). This
		// is the only place the list's length changes.
		status::note_count(&self.data, ids.len());
		self.world.lock_ok().rebuild();
	}

	/// Several notes' round trips at once, a window at a time (P8). The asks
	/// overlap on the one socket; the answers are taken in the window's own
	/// order, so what lands is the same either way — just sooner.
	async fn refresh_many(&mut self, ids: &[Id]) {
		// The cheap look first, the same one [`Self::refresh`] takes: a note
		// whose truth is here needs no round trip at all
		let wanted: Vec<Id> = {
			let world = self.world.lock_ok();
			ids
				.iter()
				.filter(|id| !world.is_dirty(id))
				.cloned()
				.collect()
		};
		for window in wanted.chunks(RESYNC_WINDOW) {
			let mut wave = Vec::with_capacity(window.len());
			for id in window {
				let (handle, id) = (self.handle.clone(), id.clone());
				wave.push(tokio::spawn(async move {
					let got = fetch(&handle, &id, None).await;
					(id, got)
				}));
			}
			for asked in wave {
				let Ok((id, Some((view, raw)))) = asked.await else {
					continue;
				};
				self.land(&id, view, raw);
			}
		}
	}

	/// Does the tree already hold what the list says exists? A locally
	/// dirty note is always "fresh": its truth is here until the owner
	/// answers.
	fn is_fresh(&self, row: &NoteRow) -> bool {
		let world = self.world.lock_ok();
		if world.is_dirty(&row.id) {
			return true;
		}
		fresh(
			world.tree.get(&row.id).map(|note| note.modified),
			row.modified,
			self.unsure.contains(&row.id),
		)
	}

	/// One note's round trip: the Edit view (or the one that just rode a
	/// ping) plus the value. Never overwrites a locally dirty note.
	async fn refresh(&mut self, id: &str, view: Option<String>) {
		// The cheap look: a note that is already dirty needs no round trip at
		// all. The one that decides anything is in [`Self::land`], after.
		if self.world.lock_ok().is_dirty(id) {
			return;
		}
		let Some((view, raw)) = fetch(&self.handle, id, view).await else {
			return;
		};
		self.land(id, view, raw);
	}

	/// What a fetched note does to the world and the cache.
	///
	/// **R9 lives here.** The dirty check and the take are one operation
	/// ([`World::apply_owner_note`]) because the two round trips above are a
	/// window a save can land in: the check that let the fetch start says
	/// nothing about the moment its answer arrives. And the cache only
	/// records what the tree took — the same shape the value-ping path has
	/// always had, so a cold start never primes from an owner version this
	/// mount decided not to believe.
	///
	/// **And a delete is the other half of that window.** `apply_owner_note`
	/// guards on the note being dirty, and an unlinked note is not dirty —
	/// nothing is owed about it any more — so the owner's copy went straight
	/// back into the folder and the file reappeared until the delete landed
	/// and a later resync swept it again. It could arrive from either side of
	/// the unlink, too: a fetch already in the air, or one this resync
	/// started because the node still lists a note whose delete is sitting in
	/// our outbox.
	///
	/// So the guard is not about *when* the answer was asked for, it is about
	/// what this mount is holding. [`Self::holding`] names every note taken
	/// from the owner and not since let go of; a note in there that the tree
	/// no longer has is one the fs side unlinked, whatever the node still
	/// says about it. It leaves that ledger when the delete lands, when the
	/// node refuses the delete (then the note really should come back), or
	/// when the node stops listing it altogether.
	fn land(&mut self, id: &str, view: String, raw: String) {
		let Ok(value) = serde_json::from_str::<String>(&raw) else {
			return;
		};
		let Some(note) = Note::from_view(&view, value) else {
			return;
		};
		if self.deleting.contains(id) {
			return;
		}
		let stamped = note.modified;
		let (took, moved) = {
			let mut world = self.world.lock_ok();
			let held = world.tree.get(id);
			if held.is_none() && self.holding.contains(id) {
				return;
			}
			// Did this answer move anything? An ack of our own write comes
			// back as the words we just sent, and that is nobody's news.
			let moved = match held {
				Some(held) => held.value != note.value || held.modified != note.modified,
				None => true,
			};
			(world.apply_owner_note(note), moved)
		};
		if !took {
			return;
		}
		self.holding.insert(id.to_owned());
		self.cache.set(&format!("chunks/{id}"), &view);
		self.cache.set(&format!("chunks/{id}/value"), &raw);
		self.note_the_second(id, stamped, moved);
	}

	/// Whether this mount can see past the second this note is stamped in.
	///
	/// chunk keeps `modified` in whole seconds and the resync's freshness
	/// check is an equality on it, so an edit made in the *same* second as
	/// the version we just took lands on the same number and reads as fresh
	/// — forever. On a live connection the value ping covers it; the window
	/// that hurts is the one where nothing is mounted at all, and nothing is
	/// listening to say otherwise.
	///
	/// It is only a window when the two really are the same second: landing a
	/// note stamped *earlier* than the second we landed it in proves any
	/// later edit gets a bigger number. So the doubt is written down exactly
	/// when it exists — normally nothing, sometimes a note or two — and the
	/// next resync re-asks those instead of trusting the equality.
	fn note_the_second(&mut self, id: &str, stamped: u64, moved: bool) {
		let changed = if cant_see_past(stamped, clock::now_secs(), moved) {
			self.unsure.insert(id.to_owned())
		} else {
			self.unsure.remove(id)
		};
		if changed {
			self.remember_unsure();
		}
	}

	/// The note is gone: so is any doubt about its second.
	fn forget_unsure(&mut self, id: &str) {
		if self.unsure.remove(id) {
			self.remember_unsure();
		}
	}

	/// The doubt, written down beside the cache so it outlives the unmount.
	fn remember_unsure(&mut self) {
		let json = {
			let mut ids: Vec<&str> = self.unsure.iter().map(String::as_str).collect();
			ids.sort_unstable();
			serde_json::to_string(&ids).unwrap_or_default()
		};
		self.cache.set(UNSURE, &json);
	}

	/// A resource ping or a broadcast view — react the way an app store
	/// would: re-request what it covers.
	async fn on_message(&mut self, resource: String, value: Option<String>) {
		match ping_of(&resource, value) {
			Ping::Everything => self.resync().await,
			// The value rode the ping: the owner's version now, hash and all
			// — the base the next save is made against. Never over a dirty
			// note; its truth is here until the owner answers.
			Ping::Value(id, raw) => {
				if let Ok(value) = serde_json::from_str::<String>(&raw)
					&& self.world.lock_ok().apply_owner_value(&id, value)
				{
					self.cache.set(&format!("chunks/{id}/value"), &raw);
				}
			},
			Ping::View(id, view) => self.refresh(&id, Some(view)).await,
			Ping::Stale(id) => self.refresh(&id, None).await,
			Ping::Nothing => return,
		}
		self.world.lock_ok().rebuild();
	}

	/// `user.talebox.pending`: which notes a journal entry still covers.
	/// Returns the ids that just left the queue — the owner answered.
	fn on_pending(&mut self, resources: Vec<String>) -> Vec<Id> {
		let pending = pending_ids(&resources);
		let mut world = self.world.lock_ok();
		let cleared = answered(&world.pending, world.dirty_ids(), &pending);
		world.clear_dirty(&cleared);
		world.pending = pending;
		world.rebuild();
		cleared
	}

	/// A client-minted id the owner already had: the core re-queued the
	/// write under a fresh one; everything local follows it.
	async fn on_reminted(&mut self, from: &str, to: &str) {
		let (Some(old), Some(new)) = (id_of_resource(from), id_of_resource(to)) else {
			return;
		};
		info!("The owner had {old}; it's {new} now.");
		self.cache.remove(&format!("chunks/{old}"));
		self.cache.remove(&format!("chunks/{old}/value"));
		// Everything this loop remembers about the old id follows it too
		if self.holding.remove(&old) {
			self.holding.insert(new.clone());
		}
		if self.deleting.remove(&old) {
			self.deleting.insert(new.clone());
		}
		if self.unsure.remove(&old) {
			self.unsure.insert(new.clone());
			self.remember_unsure();
		}
		// Through the outbox like every other save: on disk first, then
		// carried out in order — and, like every other save, decided and
		// queued under one hold of the world's lock, so a refusal takes its
		// own marks back off instead of leaving children dirty with nothing
		// to send them ([`World::never_left`]).
		let queued = self
			.outbox
			.take(&self.world, |world| Ok(world.remap(&old, &new)));
		if let Err(errno) = queued {
			warn!("Couldn't journal the corrections for {new} (errno {errno}).");
		}
		self.carry_out().await;
	}
}

/// One note's two asks, fired together (P8): the Edit view and the value
/// are independent resources on the same socket, and waiting for the first
/// before asking for the second doubled every note's latency. `None` when
/// either half didn't answer.
///
/// A view that comes back missing means the value was asked for in vain —
/// one wasted ask on a note the node no longer has, against halving the
/// wait on every note it does.
async fn fetch(
	handle: &Handle,
	id: &str,
	view: Option<String>,
) -> Option<(String, String)> {
	let want_view = async {
		match view {
			Some(v) => Some(v),
			None => match handle.request(&format!("chunks/{id}"), None).await {
				Ok(v) => v,
				Err(err) => {
					warn!("chunks/{id}: {err}");
					None
				},
			},
		}
	};
	let want_value = async {
		match handle.request(&format!("chunks/{id}/value"), None).await {
			Ok(v) => v,
			Err(err) => {
				warn!("chunks/{id}/value: {err}");
				None
			},
		}
	};
	let (view, raw) = tokio::join!(want_view, want_value);
	Some((view?, raw?))
}

/// Does this line have to wait for one already held back this pass?
///
/// A line that can't leave no longer holds the whole queue — but it does
/// hold its own note's. Two saves of one note that reach the owner out of
/// order end with the *older* one as the version of record (the core's
/// journal coalesces by resource), and the newer one rides a base nobody
/// holds, which the owner answers by keeping both. A delete is always a
/// note's last line, so nothing of its own is ever behind it.
fn waits_its_turn(stuck: &HashSet<Id>, action: &Action) -> bool {
	action.about().is_some_and(|id| stuck.contains(id))
}

/// Which of this mount's dirty notes a pending list is proof about.
///
/// `user.talebox.pending` names the writes the core's journal is still
/// holding — and a note **missing** from a list used to read as "the owner
/// answered". It isn't. A note born a moment ago is dirty here and unknown
/// to the core until [`Running::carry_out`] hands its write over, so every
/// list the core drew before that says nothing about it at all; a list
/// arriving in that window cleared the note, the next resync's sweep found
/// an id `views/notes` had never heard of and took it for a death, and the
/// file blinked out of the folder until the ack put it back. `dacru
/// status` could say "nothing waiting" in the same breath.
///
/// What answers a note is the **edge**, not the absence: it was in the
/// queue, and now it isn't. The core publishes its queue the moment it
/// takes a write, so every write we hand over is named by the very next
/// list — which makes "was named, now isn't" both reachable and honest,
/// and makes a list drawn before the hand-over harmless however late it
/// arrives.
fn answered(was: &HashSet<Id>, dirty: Vec<Id>, now: &HashSet<Id>) -> Vec<Id> {
	dirty
		.into_iter()
		.filter(|id| was.contains(id) && !now.contains(id))
		.collect()
}

/// Does what the tree holds still match what the list says exists?
///
/// Equal seconds are only proof when this mount could see past the second
/// the note was stamped in — see [`Running::note_the_second`], which is
/// where `unsure` comes from.
fn fresh(held: Option<u64>, listed: Option<u64>, unsure: bool) -> bool {
	match (held, listed) {
		(Some(held), Some(listed)) => held == listed && !unsure,
		_ => false,
	}
}

/// Landing a note stamped in the second we are still in leaves a doubt:
/// another edit inside it would carry the same number. An answer that
/// moved nothing leaves none — it was our own write coming home.
fn cant_see_past(stamped: u64, now: u64, moved: bool) -> bool { moved && stamped >= now }

/// `chunks/<id>/value` → `<id>`
fn id_of_resource(resource: &str) -> Option<String> {
	resource.split('/').nth(1).map(String::from)
}

/// What a ping over the stream asks the mount to do. Split out from
/// [`Running::on_message`] so the routing can be read — and tested —
/// without a node on the other end of the socket.
#[derive(Debug, PartialEq, Eq)]
enum Ping {
	/// Membership moved: something was created, deleted or reshared
	Everything,
	/// The owner's value rode along with the ping
	Value(String, String),
	/// A view rode along; the value still has to be asked for
	View(String, String),
	/// We may be holding a stale value: ask again
	Stale(String),
	/// Nothing this mount projects
	Nothing,
}

fn ping_of(resource: &str, value: Option<String>) -> Ping {
	let parts: Vec<&str> = resource.split('/').collect();
	match (parts.as_slice(), value) {
		(["chunks"], _) => Ping::Everything,
		(["chunks", id, "value"], Some(raw)) => Ping::Value(id.to_string(), raw),
		(["chunks", id], Some(view)) => Ping::View(id.to_string(), view),
		(["chunks", id, "value", "diff"], _) => Ping::Stale(id.to_string()),
		_ => Ping::Nothing,
	}
}

/// `user.talebox.pending`: which notes a journal entry still covers.
fn pending_ids(resources: &[String]) -> HashSet<String> {
	resources
		.iter()
		.filter_map(|r| {
			let mut parts = r.split('/');
			(parts.next() == Some("chunks")).then(|| parts.next())?
		})
		.map(String::from)
		.collect()
}

/// "1 edit" / "4 edits"
fn edits(n: usize) -> String {
	match n {
		1 => "1 edit".into(),
		n => format!("{n} edits"),
	}
}

/// "1 edit waiting" / "4 edits waiting" / "nothing waiting"
pub fn waiting(n: usize) -> String {
	match n {
		0 => "nothing waiting".into(),
		n => format!("{} waiting", edits(n)),
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::courier;

	/// Which resources a mount reacts to, and how. The dispatch used to live
	/// inside the awaiting loop, where nothing could reach it; this is the
	/// same table, read from outside.
	#[test]
	fn a_ping_says_which_of_four_things_to_do() {
		let id = "losab_barub";
		assert_eq!(ping_of("chunks", None), Ping::Everything);
		assert_eq!(ping_of("chunks", Some("[]".into())), Ping::Everything);
		assert_eq!(
			ping_of(&format!("chunks/{id}/value"), Some("\"# Hi\\n\"".into())),
			Ping::Value(id.into(), "\"# Hi\\n\"".into())
		);
		assert_eq!(
			ping_of(&format!("chunks/{id}"), Some("{}".into())),
			Ping::View(id.into(), "{}".into())
		);
		assert_eq!(
			ping_of(&format!("chunks/{id}/value/diff"), None),
			Ping::Stale(id.into())
		);
		// A value ping with no value is a bare "ask again", not a take
		assert_eq!(ping_of(&format!("chunks/{id}/value"), None), Ping::Nothing);
		assert_eq!(ping_of(&format!("chunks/{id}"), None), Ping::Nothing);
		// Somebody else's room
		assert_eq!(ping_of("views/notes", Some("[]".into())), Ping::Nothing);
		assert_eq!(ping_of("kurji/records", None), Ping::Nothing);
		assert_eq!(ping_of("", None), Ping::Nothing);
	}

	#[test]
	fn pending_names_the_notes_a_queue_still_covers() {
		let resources = [
			"chunks/losab_barub/value".to_string(),
			"chunks/fasib_gonad".to_string(),
			"chunks".to_string(),
			"kurji/records/x".to_string(),
			"chunks/losab_barub/value".to_string(),
		];
		let pending = pending_ids(&resources);
		assert_eq!(
			pending,
			["losab_barub".to_string(), "fasib_gonad".to_string()].into(),
			"one entry per note, and only the chunks room's"
		);
		assert!(pending_ids(&[]).is_empty());
	}

	/// **A note born here must not blink out of the folder.** A pending
	/// list names what the core's journal is holding, and a note *missing*
	/// from one used to read as "the owner answered". It isn't: a write the
	/// core has not been given yet is missing from every list the core
	/// draws, and clearing the note there let the next resync's sweep see
	/// an id `views/notes` had never heard of and take it for a death. The
	/// file came back with the ack — but it went, and `status` said
	/// "nothing waiting" while the owner hadn't answered.
	///
	/// It is the edge that answers a note: named, then not.
	#[test]
	fn only_a_note_leaving_the_queue_says_the_owner_answered() {
		let carried = "losab_barub".to_string();
		let just_born = "fasib_gonad".to_string();
		let dirty = vec![carried.clone(), just_born.clone()];
		let none = HashSet::new();

		// Nothing has ever been in the queue: a list naming neither is not
		// news about either of them
		assert!(
			answered(&none, dirty.clone(), &none).is_empty(),
			"a note the core has never seen is still waiting, list or no list"
		);
		// The core took one, and says so
		let queued: HashSet<Id> = [carried.clone()].into();
		assert!(
			answered(&none, dirty.clone(), &queued).is_empty(),
			"nothing is answered by a write arriving in the queue"
		);
		assert!(
			answered(&queued, dirty.clone(), &queued).is_empty(),
			"…nor by it sitting there"
		);
		// …and then it leaves it. That, and only that, is the answer.
		assert_eq!(
			answered(&queued, dirty, &none),
			[carried],
			"the one that left the queue, and not the one that never entered it"
		);
	}

	/// **A second is not fine enough to prove nothing moved.** chunk stamps
	/// `modified` in whole seconds, so an edit made inside the same second as
	/// the version this mount took carries the same number — and an equality
	/// check reads it as fresh forever. The mount records the doubt exactly
	/// when it has one (it landed the note inside its own second) and re-asks
	/// then, instead of trusting the equality.
	#[test]
	fn an_equal_second_is_only_proof_when_we_could_see_past_it() {
		assert!(fresh(Some(100), Some(100), false), "nothing moved");
		assert!(
			!fresh(Some(100), Some(100), true),
			"…unless we landed it inside its own second"
		);
		assert!(!fresh(Some(100), Some(101), false), "it moved");
		assert!(!fresh(None, Some(100), false), "we don't hold it at all");
		assert!(!fresh(Some(100), None, false), "the list won't say");

		// The doubt itself: only when the stamp is the second we are in, and
		// only when the answer actually moved something
		assert!(cant_see_past(100, 100, true), "the same second");
		assert!(cant_see_past(101, 100, true), "…or a node running ahead");
		assert!(
			!cant_see_past(99, 100, true),
			"we can see past an older one"
		);
		assert!(
			!cant_see_past(100, 100, false),
			"our own write coming home is nobody's news"
		);
	}

	/// **A retry ladder per line, not per queue.** One undeletable line used
	/// to set one flat thirty-second wait for the whole outbox, whatever had
	/// failed and however often.
	#[test]
	fn a_line_that_cant_leave_climbs_a_ladder_of_its_own() {
		let mut ladders = Ladders::default();
		assert_eq!(ladders.again("one"), courier::BACKOFF_START);
		assert_eq!(ladders.again("one"), courier::BACKOFF_START * 2);
		assert_eq!(ladders.again("one"), courier::BACKOFF_START * 4);
		assert_eq!(
			ladders.again("two"),
			courier::BACKOFF_START,
			"a different line is a different failure"
		);
		ladders.done("one");
		assert_eq!(
			ladders.again("one"),
			courier::BACKOFF_START,
			"a line that left starts over"
		);
		ladders.reset();
		assert_eq!(
			ladders.again("two"),
			courier::BACKOFF_START,
			"and the node coming back resets everybody"
		);
	}

	/// One note's saves keep their order; everybody else's go past.
	///
	/// A node answering 5xx about one chunk used to hold the entire outbox
	/// — nothing was lost, which is the priority, but nothing else left
	/// either. The skip is per line, and the one thing it must not do is
	/// put an older save of a note on the wire after a newer one.
	#[test]
	fn a_stuck_line_holds_its_own_note_and_nobody_elses() {
		let save = |id: &str| Action::Write {
			resource: format!("chunks/{id}/value"),
			value: "# Hi\n".into(),
			base: None,
		};
		let mut stuck: HashSet<Id> = HashSet::new();
		assert!(!waits_its_turn(&stuck, &save("losab_barub")));

		stuck.insert("losab_barub".into());
		assert!(
			waits_its_turn(&stuck, &save("losab_barub")),
			"the same note's next save waits for the one ahead of it"
		);
		assert!(
			waits_its_turn(&stuck, &Action::Delete {
				id: "losab_barub".into()
			}),
			"…and so does its delete"
		);
		assert!(
			!waits_its_turn(&stuck, &save("dabab_gutec")),
			"another note's save has nothing to wait for"
		);
	}

	/// P2: the cache is written down on a batch or on the interval, never
	/// once per event — a ping storm used to serialize and fsync every note's
	/// value on every ping.
	#[test]
	fn the_cache_is_written_down_on_a_batch_or_a_beat() {
		assert!(!write_down(1, Duration::ZERO), "not per event");
		assert!(!write_down(CACHE_TURNS - 1, Duration::from_millis(1)));
		assert!(write_down(CACHE_TURNS, Duration::ZERO), "a full batch");
		assert!(write_down(1, CACHE_INTERVAL), "or the beat");
		assert!(write_down(0, CACHE_INTERVAL * 10));
	}

	#[test]
	fn a_resource_names_its_note_and_the_counts_read_as_english() {
		assert_eq!(
			id_of_resource("chunks/losab_barub/value").as_deref(),
			Some("losab_barub")
		);
		assert_eq!(id_of_resource("chunks").as_deref(), None);
		assert_eq!(edits(1), "1 edit");
		assert_eq!(edits(4), "4 edits");
		assert_eq!(waiting(0), "nothing waiting");
		assert_eq!(waiting(1), "1 edit waiting");
		assert_eq!(waiting(9), "9 edits waiting");
	}

	/// P8: the window is what makes a cold reconnect finish — one ask at a
	/// time against M stale notes is 2M waits, and a rate-limited door makes
	/// that minutes. Kept small on purpose: the send lane's wave is 4 too.
	#[test]
	fn the_resync_window_is_a_wave_not_a_flood() {
		assert!((2..=8).contains(&RESYNC_WINDOW), "{RESYNC_WINDOW}");
		let ids: Vec<Id> = (0..10).map(|i| format!("id{i}")).collect();
		let windows: Vec<usize> = ids.chunks(RESYNC_WINDOW).map(|w| w.len()).collect();
		assert_eq!(windows.iter().sum::<usize>(), 10, "every note is asked for");
		assert!(windows.iter().all(|n| *n <= RESYNC_WINDOW));
	}

	/// The shipped cadence is what an unset env gives — the knob is a test's,
	/// not a mount's, and this pins the fifteen seconds a mount really polls
	/// at when nobody dialed it down.
	#[test]
	fn the_shipped_token_poll_is_what_an_unset_env_gives() {
		assert!(std::env::var("DACRU_TOKEN_POLL_MS").is_err());
		assert_eq!(token_poll(), TOKEN_POLL);
	}
}
