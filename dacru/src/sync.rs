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
use dacru::courier::Courier;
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
pub const SIGNED_OUT: &str = "signed_out";

/// Where the mount keeps its own index in the cache: the ids it knew at
/// last sync, so a cold start serves yesterday's tree before the wire
/// answers.
const IDS: &str = "dacru/ids";

/// Where the true delete lands on the node's door
const CHUNKS_ENDPOINT: &str = "/chunk/chunks";

/// After nobody answered an outbox line, how long before it goes again
/// on its own — the node coming back (`Status::Online`) goes sooner.
const OUTBOX_RETRY: Duration = Duration::from_secs(30);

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
			self.cache.flush().ok();
		}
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
		let now = now_secs();
		self.signed_out_since = Some(now);
		self.world.lock().unwrap().signed_out = Some(now);
		std::fs::write(self.data.join(SIGNED_OUT), now.to_string()).ok();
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
		std::fs::remove_file(self.data.join(SIGNED_OUT)).ok();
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
				for id in cleared {
					self.refresh(&id, None).await;
				}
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

		for row in &rows {
			if self.is_fresh(row) {
				continue;
			}
			self.refresh(&row.id, None).await;
		}

		let mut ids: Vec<&str> = alive.into_iter().collect();
		ids.sort_unstable();
		self
			.cache
			.set(IDS, &serde_json::to_string(&ids).unwrap_or_default());
		self.world.lock().unwrap().rebuild();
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
		if self.world.lock().unwrap().is_dirty(id) {
			return;
		}
		let view = match view {
			Some(v) => v,
			None => match self.handle.request(&format!("chunks/{id}"), None).await {
				Ok(Some(v)) => v,
				Ok(None) => return,
				Err(err) => {
					warn!("chunks/{id}: {err}");
					return;
				},
			},
		};
		let raw = match self
			.handle
			.request(&format!("chunks/{id}/value"), None)
			.await
		{
			Ok(Some(v)) => v,
			Ok(None) => return,
			Err(err) => {
				warn!("chunks/{id}/value: {err}");
				return;
			},
		};
		let Ok(value) = serde_json::from_str::<String>(&raw) else {
			return;
		};
		let Some(note) = Note::from_view(&view, value) else {
			return;
		};
		self.cache.set(&format!("chunks/{id}"), &view);
		self.cache.set(&format!("chunks/{id}/value"), &raw);
		self.world.lock().unwrap().tree.upsert(note);
	}

	/// A resource ping or a broadcast view — react the way an app store
	/// would: re-request what it covers.
	async fn on_message(&mut self, resource: String, value: Option<String>) {
		let parts: Vec<&str> = resource.split('/').collect();
		match (parts.as_slice(), &value) {
			// Membership moved: something was created, deleted or reshared
			(["chunks"], _) => self.resync().await,
			// A view rode the ping; the value still has to be asked for
			(["chunks", id, "value"], Some(raw)) => {
				let id = id.to_string();
				if self.world.lock().unwrap().is_dirty(&id) {
					return;
				}
				if let Ok(value) = serde_json::from_str::<String>(raw) {
					let mut world = self.world.lock().unwrap();
					if let Some(note) = world.tree.get(&id) {
						let mut note = note.clone();
						note.value = value;
						world.tree.upsert(note);
						drop(world);
						self.cache.set(&format!("chunks/{id}/value"), raw);
					}
				}
			},
			(["chunks", id], Some(view)) => {
				let (id, view) = (id.to_string(), view.clone());
				self.refresh(&id, Some(view)).await;
			},
			// The diff's echo: we may hold a stale value, ask again
			(["chunks", id, "value", "diff"], _) => {
				let id = id.to_string();
				self.refresh(&id, None).await;
			},
			_ => return,
		}
		self.world.lock().unwrap().rebuild();
	}

	/// `user.talebox.pending`: which notes a journal entry still covers.
	/// Returns the ids that just left the queue — the owner answered.
	fn on_pending(&mut self, resources: Vec<String>) -> Vec<Id> {
		let pending: HashSet<String> = resources
			.iter()
			.filter_map(|r| {
				let mut parts = r.split('/');
				(parts.next() == Some("chunks")).then(|| parts.next())?
			})
			.map(String::from)
			.collect();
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

/// `chunks/<id>/value` → `<id>`
fn id_of_resource(resource: &str) -> Option<String> {
	resource.split('/').nth(1).map(String::from)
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

fn now_secs() -> u64 {
	std::time::SystemTime::now()
		.duration_since(std::time::UNIX_EPOCH)
		.map(|d| d.as_secs())
		.unwrap_or(0)
}
