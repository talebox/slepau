//! The wire half: one connection home, the same views the app eats.
//!
//! Reads are `client::cache` + the tree; freshness arrives as resource
//! pings and the answer is always "re-request the view", exactly like the
//! app's stores (`maybe_request_views`). Writes arrive from the fs side
//! as [`Action`]s through the [`Outbox`] — already on disk, the fs side
//! nudges — and leave through the client core's verbs: the journal for
//! value edits, plus the one HTTP delete. Nothing here is dacru-special
//! on the wire — `views/notes`, `chunks/<id>`, `chunks/<id>/value`, and
//! the same `DELETE /chunk/chunks` the app uses.
//!
//! The other rooms' wire is the [`Courier`]'s, on this same runtime
//! (D9): the syncer hands it every fresh token and pokes it when the node
//! comes back; the rooms themselves never dial. An outbox line leaves
//! only once its write is in the core's journal — the ack never outruns
//! the disk — and a delete is a write too: nobody answering keeps the
//! line and tries again, the node's final no drops it and the resync
//! shows what stood.

use std::{
	collections::HashSet,
	path::PathBuf,
	sync::{Arc, Mutex},
	time::{Duration, Instant},
};

use client::{
	cache::Cache,
	conn::{self, Config, Event, Handle, Status},
	journal::Outcome,
	secret::TokenStore,
};
use dacru::{clock, courier::Courier, paths};
use log::{info, warn};
use serde::Deserialize;
use tokio::sync::mpsc::UnboundedReceiver;

use crate::{
	outbox::Outbox,
	tree::{Id, Note},
	world::{Action, World},
};

/// How often the mount looks at the token file: `dacru login` (and
/// `logout`) write it from another process, and a mount that's up should
/// notice on its own, not at the next remount.
const TOKEN_POLL: Duration = Duration::from_secs(15);

/// The marker `dacru status` reads when a token exists but the node
/// stopped knowing us — seconds since, beside the token.
///
/// The name is [`paths::signed_out`]'s; `status` still reads it through this
/// re-export until that file is open for a reason of its own (D14).
pub const SIGNED_OUT: &str = "signed_out";

/// Where the mount keeps its own index in the cache: the ids it knew at
/// last sync, so a cold start serves yesterday's tree before the wire
/// answers.
pub(crate) const IDS: &str = "dacru/ids";

/// Where the true delete lands on the node's door
const CHUNKS_ENDPOINT: &str = "/chunk/chunks";

/// After nobody answered an outbox line, how long before it goes again
/// on its own — the node coming back (`Status::Online`) goes sooner.
const OUTBOX_RETRY: Duration = Duration::from_secs(30);

/// How many notes a resync asks about at once (P8).
///
/// One socket, several asks in flight: the reply ids keep the answers apart
/// (`common::socket`), so a cold reconnect with M stale notes costs about
/// M/4 waits instead of 2M. This is *not* a fan-out of fresh dials — those
/// meet a real per-IP rate limit — it is the send lane's `in_flight()` wave,
/// on the connection the mount already holds.
const RESYNC_WINDOW: usize = 4;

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
	let mut world = world.lock().unwrap();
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
	/// For the one HTTP verb (the true delete), same door as the stream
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

impl Syncer {
	/// Consumes the event stream and the fs's outbox until the core
	/// stops. What the last mount left in the outbox goes first.
	pub async fn run(
		mut self,
		mut events: UnboundedReceiver<Event>,
		mut nudges: UnboundedReceiver<()>,
		token_store: impl TokenStore,
	) {
		let mut token_at = tokio::time::interval(TOKEN_POLL);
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
		self.world.lock().unwrap().signed_out = Some(now);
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
		self.world.lock().unwrap().signed_out = None;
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
				// The node is back: the tree queue goes now, and so does
				// whatever the outbox was waiting to retry
				self.courier.poke();
				self.retry_at = None;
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
				self.world.lock().unwrap().rebuild();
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
					self.world.lock().unwrap().clear_dirty(&[id.clone()]);
					self.refresh(&id, None).await;
					self.world.lock().unwrap().rebuild();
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
	/// line nobody could take stays, in order, and goes again later.
	async fn carry_out(&mut self) {
		self.retry_at = None;
		while let Some((op, action)) = self.outbox.next() {
			match self.on_action(action).await {
				Carried::Done => self.outbox.done(&op),
				Carried::Later => {
					self.retry_at = Some(Instant::now() + OUTBOX_RETRY);
					return;
				},
			}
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
				match self
					.handle
					.write_journaled(&resource, &value, base.as_deref())
					.await
				{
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
				let body = serde_json::to_string(&[&id]).unwrap_or_default();
				match conn::delete_json(&self.cfg, CHUNKS_ENDPOINT, self.token.as_deref(), &body)
					.await
				{
					Ok((status, _)) if (200..300).contains(&status) => {
						self.cache.remove(&format!("chunks/{id}"));
						self.cache.remove(&format!("chunks/{id}/value"));
						Carried::Done
					},
					Ok((status, reason)) if status >= 500 || matches!(status, 401 | 408 | 429) => {
						warn!("The node couldn't take the delete of {id} yet ({status}): {reason}");
						Carried::Later
					},
					Ok((status, reason)) => {
						// The file comes back — a refused delete must be seen
						warn!("The node kept {id} ({status}): {reason}");
						self.resync().await;
						Carried::Done
					},
					Err(reason) => {
						warn!("Couldn't reach the node to delete {id}: {reason}");
						Carried::Later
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
			let world = self.world.lock().unwrap();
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
			self.world.lock().unwrap().tree.remove(id);
			self.cache.remove(&format!("chunks/{id}"));
			self.cache.remove(&format!("chunks/{id}/value"));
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
		self.world.lock().unwrap().rebuild();
	}

	/// Several notes' round trips at once, a window at a time (P8). The asks
	/// overlap on the one socket; the answers are taken in the window's own
	/// order, so what lands is the same either way — just sooner.
	async fn refresh_many(&mut self, ids: &[Id]) {
		// The cheap look first, the same one [`Self::refresh`] takes: a note
		// whose truth is here needs no round trip at all
		let wanted: Vec<Id> = {
			let world = self.world.lock().unwrap();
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
		let world = self.world.lock().unwrap();
		if world.is_dirty(&row.id) {
			return true;
		}
		match (world.tree.get(&row.id), row.modified) {
			(Some(note), Some(modified)) => note.modified == modified,
			_ => false,
		}
	}

	/// One note's round trip: the Edit view (or the one that just rode a
	/// ping) plus the value. Never overwrites a locally dirty note.
	async fn refresh(&mut self, id: &str, view: Option<String>) {
		// The cheap look: a note that is already dirty needs no round trip at
		// all. The one that decides anything is in [`Self::land`], after.
		if self.world.lock().unwrap().is_dirty(id) {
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
	fn land(&mut self, id: &str, view: String, raw: String) {
		let Ok(value) = serde_json::from_str::<String>(&raw) else {
			return;
		};
		let Some(note) = Note::from_view(&view, value) else {
			return;
		};
		if !self.world.lock().unwrap().apply_owner_note(note) {
			return;
		}
		self.cache.set(&format!("chunks/{id}"), &view);
		self.cache.set(&format!("chunks/{id}/value"), &raw);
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
					&& self.world.lock().unwrap().apply_owner_value(&id, value)
				{
					self.cache.set(&format!("chunks/{id}/value"), &raw);
				}
			},
			Ping::View(id, view) => self.refresh(&id, Some(view)).await,
			Ping::Stale(id) => self.refresh(&id, None).await,
			Ping::Nothing => return,
		}
		self.world.lock().unwrap().rebuild();
	}

	/// `user.talebox.pending`: which notes a journal entry still covers.
	/// Returns the ids that just left the queue — the owner answered.
	fn on_pending(&mut self, resources: Vec<String>) -> Vec<Id> {
		let pending = pending_ids(&resources);
		let mut world = self.world.lock().unwrap();
		let cleared: Vec<Id> = world
			.dirty_ids()
			.into_iter()
			.filter(|id| !pending.contains(id))
			.collect();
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
		let corrections = self.world.lock().unwrap().remap(&old, &new);
		// Through the outbox like every other save: on disk first, then
		// carried out in order
		if let Err(errno) = self.outbox.push(corrections) {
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

/// `chunks/<id>/value` → `<id>`
fn id_of_resource(resource: &str) -> Option<String> {
	resource.split('/').nth(1).map(String::from)
}

/// What a ping over the stream asks the mount to do. Split out from
/// [`Syncer::on_message`] so the routing can be read — and tested — without
/// a node on the other end of the socket.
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
}
