//! One connected socket: the whoami probe, the journal's drain, the pocket
//! exchange, the upload lane, and the clock that keeps the session alive.
//!
//! The struct below is the retired witness of `best_practices.md` §5: the
//! eleven parameters `session` used to take are its fields, and its 536
//! lines are `probe`, `drain`, `pocket_exchange` and the small responders
//! beside them — same code, same order, no behavior of its own.

use std::{collections::HashMap, time::Duration};

use futures_util::{
	SinkExt, StreamExt,
	stream::{SplitSink, SplitStream},
};
use log::{debug, error, info, warn};
use serde::Deserialize;
use tokio::{
	io::{AsyncRead, AsyncWrite},
	sync::{mpsc, oneshot},
	time::{self, Instant},
};
use tokio_tungstenite::{WebSocketStream, tungstenite::Message};

use super::{
	Command, Config, Event, Posted, Status, Uploads,
	dial::Exit,
	pocket::{
		UNION_BLOBS, UNION_CARGO, UNION_OFFER, UNION_PICKUP, UNION_REGISTERS, blobs_taken,
		delivered, offered, picked_up, registered, registers_handout,
	},
	publish_pending, queue, queue_upload,
	renew::{Renewal, due},
	sweep,
};
use crate::{
	journal::{Acked as JournalAcked, Entry, Journal, Outcome, now_secs},
	pocket::Pocket,
	proto::{self, MessageType, SEALED, Sealed, SocketMessage},
	union::Offer,
	upload::{self, Upload},
};

/// A reply that never comes must not latch the drain
const REPLY_TIMEOUT: Duration = Duration::from_secs(30);
/// How many journaled writes may sit on the wire unanswered before the
/// drain reads replies instead of sending more. The node answers each
/// frame before it reads the next (`common::socket`'s loop), so a client
/// that fires its whole queue without reading fills the node's send buffer
/// with replies nobody takes; the node blocks on one and stops reading;
/// the client blocks on its own next send — write against write, forever,
/// on a wire that is not silent (CLIENT-2, P8). 32 is a few kilobytes of
/// replies at most — far under any socket buffer, so the node can always
/// answer without waiting on us — and enough pipelining that a slow link
/// doesn't pay one round trip per note.
const DRAIN_WINDOW: usize = 32;
/// A *read* is a UI holding its breath: `SocketDB` gives up at 15s, so the
/// cache must get its turn well before that — a wire gone silent (no FIN,
/// just nothing) answers reads slower than the member's patience otherwise.
/// Ops and probes keep [`REPLY_TIMEOUT`]: nothing watches them with a
/// spinner, and they stay queued rather than failing.
const READ_TIMEOUT: Duration = Duration::from_secs(8);
/// How often stale replies are swept. With [`READ_TIMEOUT`] this bounds a
/// read's worst case (≈13s), still inside the UI's 15s.
const SWEEP_EVERY: Duration = Duration::from_secs(5);
/// Our ping cadence — the node's own is 20s, this only proves the send half
pub(super) const PING_EVERY: Duration = Duration::from_secs(20);
/// The node pings every 20s, so 45s of silence means the wire is gone:
/// two missed pings plus slack.
pub(super) const WIRE_SILENT: Duration = Duration::from_secs(45);

/// Everything the session borrows from the core for its lifetime — the
/// run loop's half of what used to be `session`'s parameter list, bundled
/// so [`Session::new`] stays under five parameters.
pub(super) struct Wire<'a> {
	pub(super) journal: &'a mut Journal,
	pub(super) pocket: &'a mut Option<Pocket>,
	pub(super) token: &'a mut Option<String>,
	pub(super) renewal: &'a mut Renewal,
	pub(super) renew_tx: &'a mpsc::UnboundedSender<Result<String, String>>,
	pub(super) renew_rx: &'a mut mpsc::UnboundedReceiver<Result<String, String>>,
	pub(super) cmd_rx: &'a mut mpsc::UnboundedReceiver<Command>,
	pub(super) ev_tx: &'a mpsc::UnboundedSender<Event>,
}

/// One session's state, its websocket and the core's carry, together.
pub(super) struct Session<'a, S> {
	// The wire.
	tx: SplitSink<WebSocketStream<S>, Message>,
	rx: SplitStream<WebSocketStream<S>>,
	// The core's, borrowed for the session's life.
	cfg: &'a Config,
	journal: &'a mut Journal,
	pocket: &'a mut Option<Pocket>,
	uploads: Option<&'a Uploads>,
	token: &'a mut Option<String>,
	renewal: &'a mut Renewal,
	renew_tx: &'a mpsc::UnboundedSender<Result<String, String>>,
	renew_rx: &'a mut mpsc::UnboundedReceiver<Result<String, String>>,
	cmd_rx: &'a mut mpsc::UnboundedReceiver<Command>,
	ev_tx: &'a mpsc::UnboundedSender<Event>,
	// This session's own.
	next_id: usize,
	inflight: HashMap<usize, (Pending, Instant)>,
	/// When the wire last proved itself: any received frame counts, the
	/// auto-answered ping's pong included.
	last_received: Instant,
	signed_out: bool,
	/// Held while the renewal is in flight, said only if it fails
	signed_out_untold: bool,
	/// The renewal at the answering box: its answer lands on `renew_rx`, off
	/// the socket and off this session — the channel is the core's, so a session
	/// the node downgraded to `public` can ask before it says "signed out",
	/// and the answer to that ask survives even if the socket dies first.
	/// The token may simply have run out overnight, and a mount that wakes up
	/// signed in has nothing to tell anyone.
	renewing: bool,
	// An upload is a POST on its own task: a photo must never hold the
	// socket — not while it uploads, and not while the node pings us.
	// One at a time, so a camera roll can't open twenty connections.
	up_tx: mpsc::UnboundedSender<(String, String, Posted)>,
	up_rx: mpsc::UnboundedReceiver<(String, String, Posted)>,
	uploading: bool,
	probing: bool,
	draining: bool,
	union_started: bool,
	union_dataset: String,
	registers_started: bool,
	host: String,
	/// The sweep-and-ping cadence. One interval, not a sleep rebuilt every
	/// select pass — that one reset on each event, so a chatty socket never
	/// swept and a dropped reply pended forever. Sweeps run on the read
	/// deadline's clock; pings keep their own slower one.
	sweep_at: time::Interval,
	last_ping: Instant,
}

impl<'a, S> Session<'a, S>
where
	S: AsyncRead + AsyncWrite + Unpin,
{
	/// The websocket and the core's carry, brought together.
	pub(super) fn new(
		ws: WebSocketStream<S>,
		cfg: &'a Config,
		uploads: Option<&'a Uploads>,
		wire: Wire<'a>,
	) -> Self {
		let (tx, rx) = ws.split();
		let Wire {
			journal,
			pocket,
			token,
			renewal,
			renew_tx,
			renew_rx,
			cmd_rx,
			ev_tx,
		} = wire;
		let (up_tx, up_rx) = mpsc::unbounded_channel::<(String, String, Posted)>();
		let last_received = Instant::now();
		// Inhabited here; armed for real at the end of `probe`, where the
		// original session armed it — after the connect questions.
		let mut sweep_at = time::interval_at(time::Instant::now() + SWEEP_EVERY, SWEEP_EVERY);
		sweep_at.set_missed_tick_behavior(time::MissedTickBehavior::Delay);
		let last_ping = Instant::now();
		// The freshness exchange's host, so auth can resolve the site the
		// way a login's `Host` header does.
		let host = cfg.target.host.clone();
		Self {
			tx,
			rx,
			cfg,
			journal,
			pocket,
			uploads,
			token,
			renewal,
			renew_tx,
			renew_rx,
			cmd_rx,
			ev_tx,
			next_id: 1,
			inflight: HashMap::new(),
			last_received,
			signed_out: false,
			signed_out_untold: false,
			renewing: false,
			up_tx,
			up_rx,
			uploading: false,
			probing: false,
			draining: false,
			union_started: false,
			union_dataset: String::new(),
			registers_started: false,
			host,
			sweep_at,
			last_ping,
		}
	}

	/// One connected socket, from the whoami probe to whatever ends it.
	pub(super) async fn run(mut self) -> Exit {
		if let Some(exit) = self.probe().await {
			return exit;
		}
		loop {
			if let Some(exit) = self.drain().await {
				return exit;
			}
			tokio::select! {
				m = self.rx.next() => {
					let Some(m) = m else {
						info!("Node closed the connection.");
						return Exit::Reconnect { now: false };
					};
					if m.is_ok() {
						self.last_received = Instant::now();
					}
					let m = match m {
						Ok(Message::Text(t)) => proto::from_text(&t),
						Ok(Message::Binary(b)) => proto::from_brotli(&b),
						// tungstenite answers pings for us
						Ok(_) => None,
						Err(err) => {
							info!("Received {err} from the node.");
							return Exit::Reconnect { now: false };
						},
					};
					if let Some(m) = m
						&& let Some(exit) = self.on_wire(m).await {
							return exit;
						}
				},
				c = self.cmd_rx.recv() => {
					if let Some(exit) = self.command(c).await {
						return exit;
					}
				},
				// Nothing may latch: time out stale replies, and keep the
				// proxy connection alive between them. A read's deadline is the
				// UI's, not the drain's — see [`READ_TIMEOUT`].
				_ = self.sweep_at.tick() => {
					if let Some(exit) = self.sweep().await {
						return exit;
					}
				},
				Some((op, resource, posted)) = self.up_rx.recv() => {
					self.posted(op, resource, posted);
				},
				Some(answer) = self.renew_rx.recv() => {
					if let Some(exit) = self.renewed(answer) {
						return exit;
					}
				},
			}
		}
	}

	/// Stamps `m` with the next id, puts it on the wire and remembers what
	/// its reply means. `false` when the socket is gone.
	async fn send(&mut self, m: SocketMessage, pending: Pending) -> bool {
		let id = self.next_id;
		self.next_id += 1;
		let mut m: SocketMessage = m;
		m.id = Some(id);
		let out = if self.cfg.brotli {
			Message::Binary(proto::to_brotli(&m).into())
		} else {
			Message::Text(proto::to_text(&m).into())
		};
		match self.tx.send(out).await {
			Ok(()) => {
				self.inflight.insert(id, (pending, Instant::now()));
				true
			},
			Err(err) => {
				info!("Couldn't send to the node: {err}");
				false
			},
		}
	}

	/// Who we are and how far the node has sealed, asked before trusting
	/// the connection with a queue full of someone's notes. `Some(exit)`
	/// when the socket died asking.
	async fn probe(&mut self) -> Option<Exit> {
		// A bad or expired cookie doesn't get rejected, it gets downgraded to
		// `public` — so ask who we are before trusting the connection with a
		// queue full of someone's notes. While the probe is in flight nothing
		// drains: a queue sprayed out before the answer would come back all
		// `Refused`.
		if self.cfg.primary && self.token.is_some() {
			if !self
				.send(
					SocketMessage {
						resource: "user".into(),
						..Default::default()
					},
					Pending::Whoami,
				)
				.await
			{
				return Some(Exit::Reconnect { now: false });
			}
			self.probing = true;
		}
		// No token at all is honestly signed out; nothing to probe
		if self.token.is_none() {
			self.signed_out = true;
			self.ev_tx.send(Event::Status(Status::SignedOut)).ok();
		} else if !self.probing {
			// A probing session says nothing yet: a bad cookie rides this far
			// (the node downgrades it to `public` instead of refusing the
			// upgrade), so `Online` before the whoami answer would flash a live
			// state on a dead session — the lie promise 12 forbids. The answer
			// says it instead: `Online` as somebody, `SignedOut` as nobody.
			self.ev_tx.send(Event::Status(Status::Online)).ok();
		}

		// How far the node has sealed. Pollable on connect (it broadcasts the
		// same value on every seal after that), and the answer is what retires
		// whatever the awaiting-durable tail is holding from a previous run.
		if self.cfg.primary
			&& !self.signed_out
			&& !self
				.send(
					SocketMessage {
						resource: SEALED.into(),
						..Default::default()
					},
					Pending::SealedSeq,
				)
				.await
		{
			return Some(Exit::Reconnect { now: false });
		}

		publish_pending(self.journal, self.ev_tx);
		// The journal drains on (re)connect before anything else — but only
		// once the whoami probe has answered as somebody
		self.draining = !self.signed_out && !self.probing;
		// The cadence starts with the loop, not with construction: the connect
		// questions are out by now (the old session armed it here too).
		self.sweep_at = time::interval_at(time::Instant::now() + SWEEP_EVERY, SWEEP_EVERY);
		self
			.sweep_at
			.set_missed_tick_behavior(time::MissedTickBehavior::Delay);
		self.last_ping = Instant::now();
		None
	}

	/// The queue, in two lanes: uploads over HTTP beside the socket's own
	/// writes. `Some(exit)` when the wire died mid-send.
	async fn drain(&mut self) -> Option<Exit> {
		loop {
			if !self.draining {
				return None;
			}
			if self.uploads() {
				continue;
			}
			// The queue first, then whatever a crash left in the
			// awaiting-durable tail. Re-sending the latter leans on the
			// owner's op-id dedupe answering `duplicate` with the sequence it
			// recorded, which is the thing we lost — while the owner still
			// remembers the op; `Journal::next_redrain` names the window where
			// it has already forgotten it (CLIENT-7).
			//
			// At most `DRAIN_WINDOW` writes unanswered: past that, read
			// replies before sending more — the `select!` below does, and
			// every answer makes room. `draining` stays set, so the next
			// pass sends again.
			let on_the_wire = self
				.inflight
				.values()
				.filter(|(pending, _)| matches!(pending, Pending::Op { .. }))
				.count();
			if on_the_wire < DRAIN_WINDOW {
				match next_wire(self.journal) {
					Some(entry) => {
						let sent = self
							.send(SocketMessage::write(&entry), Pending::Op {
								op: entry.op.clone(),
								resource: entry.resource.clone(),
							})
							.await;
						if !sent {
							return Some(Exit::Reconnect { now: false });
						}
						self.journal.mark_sent(&entry.op);
						continue;
					},
					None => {
						self.draining = false;
						// The own queue is home; now the pocket. Once per connect, on
						// the journal's own connection, and only as somebody.
						//
						// A socket that dies mid-exchange abandons it: the legs go
						// with the session, and nothing was cleared that wasn't
						// answered. The journal is on disk, so the next connect
						// re-runs the whole exchange idempotently — a delivered entry
						// whose answer was lost reads as `known` then, and clears for
						// free.
						if self.cfg.primary && !self.signed_out && !self.union_started {
							self.union_started = true;
							// The whoami probe gated the drain, so by the time the queue
							// is home the journal knows whose it is and `held()` offers
							// this device's own writes alongside what it carries.
							//
							// `held()`, not `held_for`: the asker here is the box, not
							// a person (`Journal::held` says which of its two offers
							// this is), and this inventory is what stops the box handing
							// the same entries back. The filtered call is the box's own
							// answer, where the asker *is* a person — `union/pickup`.
							let offer = Offer {
								dataset: String::new(),
								held: self.journal.held(),
							};
							let value = serde_json::to_string(&offer).expect("an offer serializes");
							if !self
								.send(
									SocketMessage {
										resource: UNION_PICKUP.into(),
										value: Some(value),
										..Default::default()
									},
									Pending::UnionPickup,
								)
								.await
							{
								return Some(Exit::Reconnect { now: false });
							}
						}
					},
				}
			}
			return None;
		}
	}

	/// The drain's HTTP lane: if nothing is posting and the spool has the
	/// next entry, hand it to the uploader. `true` when this pass picked
	/// one up, so the drain starts over without waiting for the socket —
	/// the same `continue` the loop used to spell.
	fn uploads(&mut self) -> bool {
		if self.uploading {
			return false;
		}
		let Some(entry) = next_upload(self.journal) else {
			return false;
		};
		self.journal.mark_sent(&entry.op);
		self.uploading = true;
		if let Err(reason) = start_upload(
			&entry,
			self.uploads,
			self.token.as_deref(),
			self.cfg.target.clone(),
			&self.up_tx,
		) {
			self.uploading = false;
			warn!("Couldn't post {}: {reason}", entry.resource);
			self
				.ev_tx
				.send(Event::Refused {
					op: entry.op.clone(),
					resource: entry.resource.clone(),
					reason,
				})
				.ok();
		}
		true
	}

	/// One decoded frame: a union reply drives the next leg of the exchange
	/// — a send — so it is answered here where the socket lives, not in
	/// [`on_message`]. Everything else goes through the free function.
	async fn on_wire(&mut self, m: SocketMessage) -> Option<Exit> {
		let leg = m.id.and_then(|id| {
			matches!(
				self.inflight.get(&id),
				Some((
					Pending::UnionPickup
						| Pending::UnionOffer
						| Pending::UnionCargo
						| Pending::UnionRegisters
						| Pending::UnionBlobs,
					_,
				))
			)
			.then_some(id)
		});
		if let Some(id) = leg {
			let (pending, _) = self.inflight.remove(&id).expect("classified a moment ago");
			let failed = m._type == Some(MessageType::Error);
			let value = m.value.unwrap_or_default();
			return self.pocket_exchange(pending, failed, value).await;
		}
		let was_probing = self.probing;
		if let Some(exit) = on_message(
			m,
			self.journal,
			&mut self.inflight,
			&mut self.signed_out,
			&mut self.probing,
			&mut self.draining,
			self.ev_tx,
		) {
			return Some(exit);
		}
		// The whoami answer: as nobody, ask the door for a fresh
		// session before saying so; as somebody near the cliff,
		// ask now rather than at noon.
		if was_probing && !self.probing {
			self.probe_answered();
		}
		None
	}

	/// The whoami answer's aftermath: as nobody, ask the door for a fresh
	/// session before saying so; as somebody near the cliff, ask now rather
	/// than at noon.
	fn probe_answered(&mut self) {
		let now = now_secs();
		let asking = self.signed_out || self.token.as_deref().is_some_and(|t| due(t, now));
		if asking && !self.renewing && self.renewal.may_ask() {
			self.renewing =
				self
					.renewal
					.ask(self.cfg, self.journal, self.token.as_deref(), self.renew_tx);
		}
		if self.signed_out {
			// An ask already out — this session's or a past one whose
			// answer is still on its way — is not yet a signed-out
			// person: wait for the door before saying so.
			if self.renewal.awaiting() {
				self.signed_out_untold = true;
			} else {
				warn!("The node doesn't know us; waiting for a login.");
				self.ev_tx.send(Event::Status(Status::SignedOut)).ok();
			}
		} else {
			self.renewal.told = false;
		}
	}

	/// One union leg's reply: the entry exchange's three legs, then the
	/// freshness exchange's two. Each answer picks the next leg or ends it;
	/// the journal transitions themselves are the free functions below.
	async fn pocket_exchange(
		&mut self,
		pending: Pending,
		failed: bool,
		value: String,
	) -> Option<Exit> {
		// The entry exchange is over once the offer comes back empty
		// or the cargo lands; either way, the freshness exchange runs
		// next, once, on the same socket.
		let mut entries_done = false;
		match pending {
			Pending::UnionPickup => {
				picked_up(failed, &value, self.journal, &mut self.union_dataset);
				// Deliver: everything we now hold, post-pickup. The
				// dataset name is the node's own, learned from the
				// pickup — or "", which the node ignores.
				//
				// `held()` again, and for the same reason as the pickup leg:
				// the asker is the box, which asks for what it lacks out of
				// what we just named.
				let offer = Offer {
					dataset: self.union_dataset.clone(),
					held: self.journal.held(),
				};
				let value = serde_json::to_string(&offer).expect("an offer serializes");
				if !self
					.send(
						SocketMessage {
							resource: UNION_OFFER.into(),
							value: Some(value),
							..Default::default()
						},
						Pending::UnionOffer,
					)
					.await
				{
					return Some(Exit::Reconnect { now: false });
				}
			},
			Pending::UnionOffer => {
				if let Some(cargo) = offered(failed, &value, self.journal, &self.union_dataset) {
					let value = serde_json::to_string(&cargo).expect("a cargo serializes");
					if !self
						.send(
							SocketMessage {
								resource: UNION_CARGO.into(),
								value: Some(value),
								..Default::default()
							},
							Pending::UnionCargo,
						)
						.await
					{
						return Some(Exit::Reconnect { now: false });
					}
				} else {
					entries_done = true;
				}
			},
			Pending::UnionCargo => {
				delivered(failed, &value, self.journal);
				entries_done = true;
			},
			Pending::UnionRegisters => {
				let news = registered(
					failed,
					&value,
					self.journal,
					self.pocket.as_mut(),
					&self.union_dataset,
				);
				publish_pending(self.journal, self.ev_tx);
				if let Some(fresh) = news.token {
					// The core starts using it now; the app hears about it
					// and persists it. The cookie rides the handshake, so a
					// fresh one means a fresh connection — the carried
					// payloads still in the pocket ride the next session.
					*self.token = Some(fresh.clone());
					self.ev_tx.send(Event::Token(fresh)).ok();
					return Some(Exit::Reconnect { now: true });
				}
				if let Some(blobs) = news.blobs {
					let value = serde_json::to_string(&blobs).expect("a bundle serializes");
					if !self
						.send(
							SocketMessage {
								resource: UNION_BLOBS.into(),
								value: Some(value),
								..Default::default()
							},
							Pending::UnionBlobs,
						)
						.await
					{
						return Some(Exit::Reconnect { now: false });
					}
				}
			},
			Pending::UnionBlobs => blobs_taken(failed, &value, self.pocket.as_mut()),
			_ => unreachable!("only the union legs classify"),
		}
		// The freshness exchange, once per connect, after the entries
		// have gone home. It rides only where a pocket exists and only
		// as somebody — registers are family facts, not lobby reading.
		if entries_done
			&& !self.registers_started
			&& !self.signed_out
			&& let Some(pocket) = self.pocket.as_mut()
		{
			self.registers_started = true;
			let bundle =
				registers_handout(pocket, self.journal, self.token.as_deref(), &self.host);
			let value = serde_json::to_string(&bundle).expect("a bundle serializes");
			if !self
				.send(
					SocketMessage {
						resource: UNION_REGISTERS.into(),
						value: Some(value),
						..Default::default()
					},
					Pending::UnionRegisters,
				)
				.await
			{
				return Some(Exit::Reconnect { now: false });
			}
		}
		None
	}

	/// One command from the app, answered as this session's state allows.
	async fn command(&mut self, c: Option<Command>) -> Option<Exit> {
		match c {
			None | Some(Command::Shutdown) => Some(Exit::Shutdown),
			Some(Command::SetToken(v)) => {
				*self.token = v;
				// The cookie rides the handshake, so a new one means a
				// new connection
				Some(Exit::Reconnect { now: true })
			},
			// A poke is the app coming back from a freeze. A wire silent
			// past two node pings is dead — waiting for TCP to give up
			// would read "Online" for minutes — so cut it now. Otherwise
			// the next ping/sweep proves the wire, nothing to add.
			Some(Command::Poke) => {
				if self.last_received.elapsed() > WIRE_SILENT {
					return Some(Exit::Reconnect { now: true });
				}
				None
			},
			Some(Command::Write {
				resource,
				value,
				base,
			}) => {
				queue(self.journal, &resource, &value, base.as_deref(), self.ev_tx).ok();
				self.draining = !self.signed_out && !self.probing;
				None
			},
			Some(Command::WriteJournaled {
				resource,
				value,
				base,
				reply,
			}) => {
				let queued = queue(self.journal, &resource, &value, base.as_deref(), self.ev_tx);
				self.draining = queued.is_ok() && !self.signed_out && !self.probing;
				reply.send(queued).ok();
				None
			},
			Some(Command::Upload { bytes, mime, reply }) => {
				let queued = queue_upload(self.journal, self.uploads, &bytes, &mime, self.ev_tx);
				self.draining = queued.is_ok() && !self.signed_out && !self.probing;
				reply.send(queued).ok();
				None
			},
			Some(Command::Request {
				resource,
				value,
				reply,
			}) => {
				if self.signed_out {
					reply.send(Err("Signed out".into())).ok();
					None
				} else if !self
					.send(
						SocketMessage {
							resource,
							value,
							..Default::default()
						},
						Pending::Read(reply),
					)
					.await
				{
					Some(Exit::Reconnect { now: false })
				} else {
					None
				}
			},
		}
	}

	/// The clock: stale replies time out, a silent wire is cut, a due
	/// session asks the door, and our ping keeps the proxy connection alive
	/// between it all.
	async fn sweep(&mut self) -> Option<Exit> {
		let stale: Vec<usize> = self
			.inflight
			.iter()
			.filter(|(_, (pending, at))| {
				let limit = if matches!(pending, Pending::Read(_)) {
					READ_TIMEOUT
				} else {
					REPLY_TIMEOUT
				};
				at.elapsed() > limit
			})
			.map(|(id, _)| *id)
			.collect();
		for id in stale {
			if let Some((pending, _)) = self.inflight.remove(&id)
				&& timed_out(pending, self.journal, &mut self.draining)
			{
				// The drain is gated on the whoami answer; a probe that
				// never answers would hold the queue forever, so the
				// session is dead — reconnect and probe again.
				return Some(Exit::Reconnect { now: false });
			}
		}
		// Our ping only proves the send half; a wire silent past two
		// node pings is already gone
		if self.last_received.elapsed() > WIRE_SILENT {
			return Some(Exit::Reconnect { now: true });
		}
		// The renewal's clock: a session that reached its cliff while
		// connected asks here, and a refused one asks again later. Only
		// while a token is held — signed out on purpose (a logout) is a
		// session the key must not quietly undo.
		if self.cfg.primary
			&& !self.probing
			&& !self.renewing
			&& !self.renewal.awaiting()
			&& self.renewal.may_ask()
		{
			let now = now_secs();
			if self
				.token
				.as_deref()
				.is_some_and(|t| self.signed_out || due(t, now))
			{
				self.renewing =
					self
						.renewal
						.ask(self.cfg, self.journal, self.token.as_deref(), self.renew_tx);
			}
		}
		if self.last_ping.elapsed() >= PING_EVERY {
			self.last_ping = Instant::now();
			if self
				.tx
				.send(Message::Ping(vec![50u8].into()))
				.await
				.is_err()
			{
				return Some(Exit::Reconnect { now: false });
			}
		}
		None
	}

	/// An upload's answer came back: clear it, or say it stays queued.
	fn posted(&mut self, op: String, resource: String, posted: Posted) {
		self.uploading = false;
		on_posted(op, resource, posted, self.journal, self.uploads, self.ev_tx);
		// The next photo (and anything the socket skipped meanwhile)
		self.draining = !self.signed_out && !self.probing;
	}

	/// The answering box answered the renewal ask.
	fn renewed(&mut self, answer: Result<String, String>) -> Option<Exit> {
		self.renewing = false;
		match answer {
			Ok(fresh) => {
				info!("The session was renewed. Nobody did anything.");
				self.renewal.renewed();
				// The core starts using it now; the app hears about it and
				// persists it. The cookie rides the handshake, so a fresh one
				// means a fresh connection.
				*self.token = Some(fresh.clone());
				self.ev_tx.send(Event::Token(fresh)).ok();
				Some(Exit::Reconnect { now: true })
			},
			Err(reason) => {
				self.renewal.failed(&reason, self.signed_out);
				if self.signed_out_untold {
					self.signed_out_untold = false;
					self.ev_tx.send(Event::Status(Status::SignedOut)).ok();
				}
				None
			},
		}
	}
}

/// What we're waiting for a reply to
pub(super) enum Pending {
	/// A drained journal entry
	Op {
		op: String,
		resource: String,
	},
	/// A read the app is holding a channel for
	Read(oneshot::Sender<Result<Option<String>, String>>),
	/// The "who am I" probe below
	Whoami,
	/// The node's sealed sequence, asked for once on connect. After that
	/// the node volunteers it on every seal.
	SealedSeq,
	/// One leg of the campsite exchange. A reply correlates to its request
	/// exactly the way `Read` does; a leg that never answers is abandoned
	/// with the session, and the next connect re-runs the exchange from the
	/// journal on disk.
	UnionPickup,
	UnionOffer,
	UnionCargo,
	/// The freshness exchange (D5–D7), after the entries: registers,
	/// requests and envelopes out, the node's bundle back.
	UnionRegisters,
	/// Carried payload bytes the node's want list asked for (D6).
	UnionBlobs,
}

/// The reply shape of a journaled write
#[derive(Deserialize)]
pub(super) struct OutcomeReply {
	pub(super) outcome: Outcome,
	pub(super) id: Option<String>,
	pub(super) conflict_id: Option<String>,
	/// The snapshot sequence this write will seal under, when the owner
	/// pools. Absent means there is nothing to wait for.
	#[serde(default)]
	pub(super) seq: Option<u64>,
	/// The node that answered is a **shared stage** (`common::stage`): it
	/// took this write for an owner it cannot reach and is holding it in a
	/// journal of its own until they meet again.
	///
	/// It always travels with an absent `seq`, and that is the whole of the
	/// promise: nothing here is durable-acked, so nothing here is claiming
	/// to be. The entry still leaves this journal — responsibility moved
	/// from one durable journal to another, it did not evaporate — and the
	/// badge a human sees comes off the *view*, which the stage flags on
	/// every read.
	#[serde(default)]
	pub(super) staged: bool,
}

/// Hands a spooled upload to the uploader, on a task of its own. `target`
/// is the box the session is standing on — the drain's own, not a stored
/// address.
///
/// `Err` is a reason the entry can't be posted at all — no uploader, an
/// unreadable entry, bytes that are gone — and the caller says so out
/// loud rather than retrying it forever.
pub(super) fn start_upload(
	entry: &Entry,
	uploads: Option<&Uploads>,
	token: Option<&str>,
	target: super::Target,
	up_tx: &mpsc::UnboundedSender<(String, String, Posted)>,
) -> Result<(), String> {
	let uploads = uploads.ok_or("this core doesn't carry uploads")?;
	let upload = Upload::of(entry).ok_or("the journal entry isn't a readable upload")?;
	let path = uploads.spool.path(&upload);
	if !path.exists() {
		return Err(format!("the spooled file '{}' is gone", path.display()));
	}
	// Read before we write it: this is what tells the *next* attempt that
	// the answer to the last one was lost rather than never asked for.
	let retry = uploads.spool.attempted(&upload);
	uploads
		.spool
		.attempt(&upload)
		.map_err(|err| format!("couldn't record the attempt: {err}"))?;

	let uploader = uploads.uploader.clone();
	let token = token.map(str::to_owned);
	let op = entry.op.clone();
	let resource = entry.resource.clone();
	let up_tx = up_tx.clone();
	debug!("Posting {resource} ({} bytes, retry={retry}).", upload.size);
	tokio::spawn(async move {
		let posted = uploader.post(token, target, upload, path, op.clone()).await;
		// media answers a deduped POST exactly as it answers a stored one,
		// so what makes this a *duplicate* is our own record of having
		// asked before — the node can't tell us something it doesn't know.
		let posted = match posted {
			Posted::Landed { id, duplicate, seq } => Posted::Landed {
				id,
				duplicate: duplicate || retry,
				seq,
			},
			other => other,
		};
		up_tx.send((op, resource, posted)).ok();
	});
	Ok(())
}

/// What the node said about a posted upload.
pub(super) fn on_posted(
	op: String,
	resource: String,
	posted: Posted,
	journal: &mut Journal,
	uploads: Option<&Uploads>,
	ev_tx: &mpsc::UnboundedSender<Event>,
) {
	match posted {
		Posted::Landed { id, duplicate, seq } => {
			let outcome = if duplicate {
				Outcome::Duplicate
			} else {
				Outcome::Created
			};
			let acked = match journal.ack(&op, outcome, seq) {
				Ok(v) => v,
				Err(err) => {
					error!("Couldn't clear upload {op} from the journal: {err}");
					JournalAcked::Unknown
				},
			};
			info!("{resource} is home as {id:?} ({outcome:?}).");
			if acked.left_the_queue() {
				ev_tx
					.send(Event::Acked {
						op,
						resource: resource.clone(),
						outcome,
						id,
						conflict_id: None,
					})
					.ok();
				publish_pending(journal, ev_tx);
			}
			// Only now, and only for what has finished leaving
			sweep(journal, uploads);
		},
		Posted::Refused(reason) => {
			warn!("The node refused {resource}: {reason}. It stays queued.");
			ev_tx
				.send(Event::Refused {
					op,
					resource,
					reason,
				})
				.ok();
		},
		// Marked sent, so the drain moves on; the reconnect un-marks it and
		// the op goes again. `by_hash` is what makes that free.
		Posted::Unreachable(reason) => {
			info!("{resource} didn't get through ({reason}); it stays queued.");
		},
	}
}

/// A reply that never came. A journaled write becomes eligible again and
/// the drain re-arms — the op id is what makes the re-send safe. `true`
/// for the whoami probe: the drain is gated on that answer, so the caller
/// must end the session.
pub(super) fn timed_out(
	pending: Pending,
	journal: &mut Journal,
	draining: &mut bool,
) -> bool {
	match pending {
		Pending::Read(reply) => {
			reply.send(Err("Request timed out".into())).ok();
		},
		// Waiting for a reconnect to un-mark it would strand the write for
		// as long as the wire stays healthy — a sub-45s stall, a flap whose
		// clear halves keep the node's pings flowing — so it goes again on
		// this session. A late reply can't double-apply: its id left
		// `inflight` just now, and the owner's op-id dedupe answers the
		// re-send with `duplicate`.
		Pending::Op { op, resource } => {
			warn!("No reply for op {op} on {resource}; it goes again.");
			journal.clear_sent(&op);
			*draining = true;
		},
		Pending::Whoami => {
			warn!("The node didn't say who we are.");
			return true;
		},
		Pending::SealedSeq => warn!("The node didn't say how far it has sealed."),
		Pending::UnionPickup
		| Pending::UnionOffer
		| Pending::UnionCargo
		| Pending::UnionRegisters
		| Pending::UnionBlobs => {
			warn!(
				"[union] A leg of the campsite exchange never answered; the next \
				 connect re-runs it, and whatever the owner applied meanwhile reads \
				 as `known`."
			);
		},
	}
	false
}

/// `Some(exit)` when this message ends the session. The whoami answer
/// flips `probing` off and, as somebody, `draining` on — the select loop
/// re-reads the flag each pass, so that is all it takes to start.
pub(super) fn on_message(
	m: SocketMessage,
	journal: &mut Journal,
	inflight: &mut HashMap<usize, (Pending, Instant)>,
	signed_out: &mut bool,
	probing: &mut bool,
	draining: &mut bool,
	ev_tx: &mpsc::UnboundedSender<Event>,
) -> Option<Exit> {
	let Some((pending, _)) = m.id.and_then(|id| inflight.remove(&id)) else {
		// The node sealed. Whatever the tail was waiting on at or below
		// that sequence is durable; the app hears it as a plain message, so
		// a widget can say "sealed n s ago" without a protocol of its own.
		if m.resource == SEALED
			&& let Some(v) = m.value.as_deref()
		{
			on_sealed(v, journal, ev_tx);
		}
		// A broadcast, or a reply nobody's holding: the app decides
		ev_tx.send(Event::Message(m)).ok();
		return None;
	};
	let failed = m._type == Some(MessageType::Error);
	let value = m.value.unwrap_or_default();

	match pending {
		// The session answers union replies itself, where the socket is — one
		// landing here would be a leg nobody sent.
		Pending::UnionPickup
		| Pending::UnionOffer
		| Pending::UnionCargo
		| Pending::UnionRegisters
		| Pending::UnionBlobs => {},
		Pending::Read(reply) => {
			reply
				.send(if failed {
					Err(unquote(&value))
				} else {
					Ok(Some(value))
				})
				.ok();
		},
		Pending::SealedSeq => {
			if !failed {
				on_sealed(&value, journal, ev_tx);
			}
			// The app sees this one too, so it starts with a value rather
			// than waiting for the next seal
			ev_tx
				.send(Event::Message(SocketMessage {
					resource: SEALED.into(),
					value: Some(value),
					..Default::default()
				}))
				.ok();
		},
		Pending::Whoami => {
			*probing = false;
			// A downgraded cookie: we're talking to the node as nobody
			let me = serde_json::from_str::<Whoami>(&value)
				.map(|v| v.user)
				.unwrap_or_default();
			if failed || me == "public" || me.is_empty() {
				// The session says so — after asking the door for a fresh one,
				// since a token that ran out overnight is the usual reason.
				debug!("The node doesn't know us (as '{me}').");
				*signed_out = true;
			} else {
				// The pocket learns its name here: `held()` offers this device's
				// own queue only once the journal knows whose it is.
				journal.name(me);
				// Now the session is honestly online — the connect held this
				// status for the answer, the same way it held the queue.
				ev_tx.send(Event::Status(Status::Online)).ok();
				// The queue held for this answer starts moving
				*draining = true;
			}
		},
		Pending::Op { op, resource } => {
			let reason = unquote(&value);
			if failed {
				// A client-minted id someone else already has. Creates are
				// conflict-free because the client re-mints instead.
				if reason == "IdTaken" {
					remint(&op, &resource, journal, ev_tx, draining);
				} else {
					warn!("The owner refused op {op} on {resource}: {reason}");
					ev_tx
						.send(Event::Refused {
							op,
							resource,
							reason,
						})
						.ok();
				}
				return None;
			}
			let Ok(OutcomeReply {
				outcome,
				id,
				conflict_id,
				seq,
				staged,
			}) = serde_json::from_str::<OutcomeReply>(&value)
			else {
				warn!("Couldn't read the outcome of op {op}: '{value}'");
				return None;
			};
			if staged {
				info!(
					"Op {op} on {resource} was taken by a shared stage, not by the \
					 owner: it is held there and replays when they meet. Provisional \
					 until then."
				);
			}
			// Every outcome leaves the queue — a conflict copy *is* the
			// write landing, as a copy. With a sequence it waits in the
			// awaiting-durable tail for the seal that covers it; the grey
			// check fills either way.
			let acked = match journal.ack(&op, outcome, seq) {
				Ok(v) => v,
				Err(err) => {
					error!("Couldn't clear op {op} from the journal: {err}");
					JournalAcked::Unknown
				},
			};
			// A re-drained tail entry is not news: the app was told when it
			// first landed, before the crash
			if acked.left_the_queue() {
				ev_tx
					.send(Event::Acked {
						op,
						resource,
						outcome,
						id,
						conflict_id,
					})
					.ok();
				publish_pending(journal, ev_tx);
			}
		},
	}
	None
}

/// The node's sealed sequence, however it arrived: retire whatever it
/// covers. A value we can't read is a node we don't understand, not a
/// reason to drop anybody's tail.
pub(super) fn on_sealed(
	value: &str,
	journal: &mut Journal,
	ev_tx: &mpsc::UnboundedSender<Event>,
) {
	let Ok(Some(sealed)) = serde_json::from_str::<Option<Sealed>>(value) else {
		return;
	};
	match journal.sealed(sealed.seq) {
		Ok(0) => {},
		Ok(gone) => {
			debug!("Seal {} made {gone} acked write(s) durable.", sealed.seq);
			publish_pending(journal, ev_tx);
		},
		Err(err) => error!("Couldn't retire the awaiting-durable tail: {err}"),
	}
}

/// Re-queues a create under a freshly minted id
fn remint(
	op: &str,
	resource: &str,
	journal: &mut Journal,
	ev_tx: &mpsc::UnboundedSender<Event>,
	draining: &mut bool,
) {
	let Some(entry) = journal.iter().find(|e| e.op == op).cloned() else {
		return;
	};
	// The path and the note's own `id:` line move together
	// (`docs/notes.md` §Identity): re-queued under a fresh resource with a
	// value still claiming the id the owner just refused, this write would be
	// refused every time it was sent, forever, and look queued while it was.
	let Some((to, value)) = proto::remint(resource, &entry.value) else {
		warn!("'{resource}' has no id to re-mint.");
		return;
	};
	// `Dropped` carries no sequence on purpose: this op never landed, so
	// no seal will ever cover it
	if let Err(err) = journal
		.push(&to, &value, None)
		.and_then(|_| journal.ack(op, Outcome::Dropped, None).map(|_| ()))
	{
		error!("Couldn't re-mint {resource}: {err}");
		return;
	}
	info!("Re-minted {resource} as {to}.");
	// The re-queued create has to actually go: the refusal that brought us
	// here may have been the drain's last in-flight op, in which case the
	// session isn't draining anymore and nothing else would re-arm it —
	// "re-minted, conflict-free" is only true if the fresh id lands.
	*draining = true;
	ev_tx
		.send(Event::Reminted {
			from: resource.into(),
			to,
		})
		.ok();
	publish_pending(journal, ev_tx);
}

#[derive(Deserialize)]
struct Whoami {
	#[serde(default)]
	user: String,
}

/// Error values arrive as JSON strings; a human wants the string
pub(super) fn unquote(v: &str) -> String {
	serde_json::from_str::<String>(v).unwrap_or_else(|_| v.to_owned())
}

/// The next entry the **socket** should carry: the queue first, then
/// whatever a crash left in the awaiting-durable tail. Uploads are not
/// socket messages and are skipped here.
pub(super) fn next_wire(journal: &Journal) -> Option<Entry> {
	journal
		.iter()
		.find(|e| !journal.is_sent(&e.op) && !upload::is_upload(&e.resource))
		.or_else(|| {
			journal
				.next_redrain()
				.filter(|e| !upload::is_upload(&e.resource))
		})
		.cloned()
}

/// The next entry the **HTTP** path should carry, same order.
pub(super) fn next_upload(journal: &Journal) -> Option<Entry> {
	journal
		.iter()
		.find(|e| !journal.is_sent(&e.op) && upload::is_upload(&e.resource))
		.or_else(|| {
			journal
				.next_redrain()
				.filter(|e| upload::is_upload(&e.resource))
		})
		.cloned()
}
