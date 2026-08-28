//! The wire half: one connection home, the same views the app eats.
//!
//! Reads are `client::cache` + the tree; freshness arrives as resource
//! pings and the answer is always "re-request the view", exactly like the
//! app's stores (`maybe_request_views`). Writes arrive from the fs side
//! as [`Action`]s and leave through the client core's verbs — the journal
//! for value edits, plus the one HTTP delete. Nothing here is
//! dacru-special on the wire — `views/notes`, `chunks/<id>`,
//! `chunks/<id>/value`, and the same `DELETE /chunk/chunks` the app uses.

use std::{
	collections::HashSet,
	sync::{Arc, Mutex},
};

use client::{
	cache::Cache,
	conn::{self, Config, Event, Handle, Status},
	journal::Outcome,
	secret::TokenStore,
};
use log::{info, warn};
use serde::Deserialize;
use tokio::sync::mpsc::UnboundedReceiver;

use crate::{
	tree::{Id, Note},
	world::{Action, World},
};

/// Where the mount keeps its own index in the cache: the ids it knew at
/// last sync, so a cold start serves yesterday's tree before the wire
/// answers.
const IDS: &str = "dacru/ids";

/// Where the true delete lands on the node's door
const CHUNKS_ENDPOINT: &str = "/chunk/chunks";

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

pub struct Syncer {
	pub handle: Handle,
	pub cache: Cache,
	pub world: Arc<Mutex<World>>,
	/// For the one HTTP verb (the true delete), same door as the stream
	pub cfg: Config,
	pub token: Option<String>,
}

impl Syncer {
	/// Consumes the event stream and the fs's action queue until the
	/// core stops.
	pub async fn run(
		mut self,
		mut events: UnboundedReceiver<Event>,
		mut actions: UnboundedReceiver<Action>,
		token_store: impl TokenStore,
	) {
		loop {
			tokio::select! {
				ev = events.recv() => {
					let Some(ev) = ev else { break };
					self.on_event(ev, &token_store).await;
				},
				a = actions.recv() => {
					let Some(a) = a else { break };
					self.on_action(a).await;
				},
			}
			self.cache.flush().ok();
		}
	}

	async fn on_event(&mut self, ev: Event, token_store: &impl TokenStore) {
		match ev {
			Event::Status(Status::Online) => self.resync().await,
			Event::Status(Status::SignedOut) => {
				warn!(
					"Signed out — the mount keeps serving the cache. `dacru login` to reconnect."
				)
			},
			Event::Status(_) => {},
			Event::Message(m) => self.on_message(m.resource, m.value).await,
			Event::Pending { resources, .. } => {
				let cleared = self.on_pending(resources);
				// The owner answered: converge on its truth (and its
				// `value_hash`, the base the next edit rides under)
				for id in cleared {
					self.refresh(&id, None).await;
				}
				self.world.lock().unwrap().rebuild();
			},
			Event::Token(token) => {
				self.token = Some(token.clone());
				token_store.set(&token).ok();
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

	/// A syscall's outcome, carried out on the wire
	async fn on_action(&mut self, action: Action) {
		match action {
			Action::Write {
				resource,
				value,
				base,
			} => {
				// Raw markdown: reads come back JSON-encoded, but a write's
				// value is the text itself — same asymmetry the app speaks
				self.handle.write(&resource, &value, base.as_deref());
			},
			Action::Delete { id } => {
				let body = serde_json::to_string(&[&id]).unwrap_or_default();
				match conn::delete_json(&self.cfg, CHUNKS_ENDPOINT, self.token.as_deref(), &body)
					.await
				{
					Ok((status, _)) if (200..300).contains(&status) => {
						self.cache.remove(&format!("chunks/{id}"));
						self.cache.remove(&format!("chunks/{id}/value"));
					},
					Ok((status, reason)) => {
						// The file comes back — a failed delete must be seen
						warn!("The node kept {id} ({status}): {reason}");
						self.resync().await;
					},
					Err(reason) => {
						warn!("Couldn't reach the node to delete {id}: {reason}");
						self.resync().await;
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
		for a in corrections {
			self.on_action(a).await;
		}
	}
}

/// `chunks/<id>/value` → `<id>`
fn id_of_resource(resource: &str) -> Option<String> {
	resource.split('/').nth(1).map(String::from)
}
