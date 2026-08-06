use std::{
	collections::{HashSet, VecDeque},
	net::SocketAddr,
};

use auth::UserClaims;
use axum::{
	extract::{ConnectInfo, WebSocketUpgrade},
	response::Response,
	Extension,
};
use axum_client_ip::XRealIp;
use common::{
	socket::{
		handle_socket, MessageType, ResourceMessage, ResourceSender, SocketCtx,
		SocketMessage, SocketOpts, SEALED,
	},
	utils::{fnv1a, LockedAtomic, REGEX_TITLE},
	vreji::log_ip_user_id,
};
use log::info;
use serde_json::{json, Value};
use tokio::sync::watch;

use crate::{
	db::{
		chunk::ChunkId,
		dbchunk::DBChunk,
		ops::{OpId, OpOutcome, Outcome},
		user_access::Access,
		view::{ChunkValue, ChunkVec, ChunkView, SortType, ViewType, CONFLICT_OF},
		DB,
	},
	serve::conf,
};
type ClientIp = XRealIp;

pub async fn websocket_handler(
	ws: WebSocketUpgrade,
	Extension(user): Extension<UserClaims>,
	Extension(db): Extension<LockedAtomic<DB>>,
	Extension(tx_resource): Extension<ResourceSender>,
	Extension(rx_shutdown): Extension<watch::Receiver<()>>,
	ip: ClientIp,
	ConnectInfo(address): ConnectInfo<SocketAddr>,
) -> Response {
	info!("Opening Websocket with {} on {}.", &user.user, address);
	ws.on_upgrade(move |socket| {
		handle_socket(
			socket,
			user.user.clone(),
			address,
			tx_resource,
			rx_shutdown,
			SocketOpts {
				brotli: true,
				conf: Some(conf()),
			},
			move |m, ctx| dispatch(m, ctx, &db, &user, ip),
		)
	})
}

/// Resource dispatch: turns a request into a reply, or an error reason
fn dispatch(
	m: SocketMessage,
	ctx: &SocketCtx,
	db: &LockedAtomic<DB>,
	user_claims: &UserClaims,
	ip: ClientIp,
) -> Result<Option<SocketMessage>, String> {
	let user = &user_claims.user;
	let get_notes = || {
		let mut chunks: ChunkVec = db.read().unwrap().get_chunks(user).into();
		chunks.sort(SortType::Modified);
		let chunks = chunks.0;
		let chunks = chunks
			.into_iter()
			.map(|v| ChunkView::from((v, user.as_str(), ViewType::Notes)))
			.collect::<Vec<_>>();
		json!(chunks)
	};

	// [[parent,parent], [child,child]]
	let get_subtree = |root: Option<ChunkId>, view_type: ViewType| {
		let root = root.and_then(|id| db.try_read().unwrap().get_chunk(id, user));
		let subtree = db.try_read().unwrap().subtree(
			root.as_ref(),
			&user.as_str().into(),
			&|v| {
				let mut vec = ChunkVec::from(v);
				vec.sort(SortType::ModifiedDynamic(user.as_str().into()));
				vec.into()
			},
			&|v| json!(ChunkView::from((v, user.as_str(), view_type))),
			1,
		);
		json!(subtree)
	};

	// The conflicts inbox: every copy the user can see, newest first.
	// A conflict nobody surfaces is a conflict that rots unseen.
	let get_conflicts = || {
		let mut chunks: ChunkVec = db
			.read()
			.unwrap()
			.get_chunks(user)
			.into_iter()
			.filter(|v| v.read().unwrap().get_prop::<String>(CONFLICT_OF).is_some())
			.collect::<Vec<_>>()
			.into();
		chunks.sort(SortType::Modified);
		json!(chunks
			.0
			.into_iter()
			.map(|v| ChunkView::from((v, user.as_str(), ViewType::Well)))
			.collect::<Vec<_>>())
	};

	let mut res = m.resource.split('/').collect::<VecDeque<_>>();
	let mut piece = res.pop_front();

	if piece == Some("chunks") {
		if let Some(id_str) = res.pop_front() {
			let Ok(id) = id_str.parse::<ChunkId>() else {
				return Err(format!("'{id_str}' is not a ChunkId"));
			};
			piece = res.pop_front();

			if piece == Some("value") {
				if let Some(value) = m.value {
					// A journaled write (op and/or base present) gets idempotent
					// replay, client-minted creates and conflict copies. Today's
					// browser sends neither field and keeps exactly the behavior
					// below.
					if m.op.is_some() || m.base.is_some() {
						return write_journaled(
							Write {
								id,
								value,
								op: m.op,
								base: m.base,
							},
							ctx,
							db,
							user,
							ip,
						);
					}
					// User wants to change a value
					let db_chunk: DBChunk = (id, value.as_str()).into();
					match db.write().unwrap().update_chunk(db_chunk, user) {
						Ok((users_to_notify, diff, db_chunk)) => {
							broadcast_edit(ctx, &db_chunk, id, &diff, users_to_notify, user);
							conf().notify_saved();
							log_ip_user_id("chunk_edit", ip.0, user, id.inner().into());
							return Ok(Some(MessageType::Ok.into()));
						},
						Err(err) => {
							log_ip_user_id("chunk_edit_error", ip.0, user, id.inner().into());
							return Ok(Some((MessageType::Error, &format!("{err:?}")).into()));
						},
					}
				} else {
					// Request for "chunks/<id>/value"
					if let Some(v) = db.read().unwrap().get_chunk(id, user) {
						return Ok(Some((&ChunkValue::from(v)).into()));
					}
				}
			} else if piece.is_none() {
				if let Some(v) = db.read().unwrap().get_chunk(id, user) {
					return Ok(Some(
						(&ChunkView::from((v, user.as_str(), ViewType::Edit))).into(),
					));
				}
			}

			return Ok(Some((MessageType::Error, &"NotFound".to_string()).into()));
		}
		// Request for "chunks" isn't served
		return Ok(None);
	} else if piece == Some("views") {
		piece = res.pop_front();
		let root_id = match res.pop_front() {
			Some(id_str) => Some(
				id_str
					.parse::<ChunkId>()
					.map_err(|_| format!("'{id_str}' is not a ChunkId"))?,
			),
			None => None,
		};
		if piece == Some("notes") {
			return Ok(Some((&get_notes()).into()));
		} else if piece == Some("conflicts") {
			return Ok(Some((&get_conflicts()).into()));
		} else if piece == Some("well") {
			return Ok(Some((&get_subtree(root_id, ViewType::Well)).into()));
		} else if piece == Some("graph") {
			return Ok(Some((&get_subtree(root_id, ViewType::Graph)).into()));
		}
		return Err("View needs a name".into());
	} else if piece == Some("user") {
		let mut user = json!(user_claims);
		if let Value::Object(mut user_o) = user {
			let db = db.read().unwrap();
			let chunks = db.get_chunks(&user_claims.user);
			user_o.insert("notes_visible".into(), chunks.len().into());
			user_o.insert(
				"notes_owned".into(),
				chunks
					.iter()
					.filter(|chunk| chunk.read().unwrap().chunk().owner == user_claims.user)
					.count()
					.into(),
			);
			user_o.insert(
				"notes_owned_public".into(),
				chunks
					.iter()
					.filter(|chunk| {
						let chunk = chunk.read().unwrap();
						chunk.chunk().owner == user_claims.user && chunk.has_access(&"public".into())
					})
					.count()
					.into(),
			);
			user = json!(user_o);
		}
		return Ok(Some((&user).into()));
	} else if piece == Some(SEALED) {
		// How far this node's pool has caught up with its DB, pollable on
		// connect. `common::socket` pushes the same value on every seal;
		// `null` from a node that doesn't seal.
		//
		// Not for a logged-out socket: a public reader gets exactly what a
		// logged-out HTTP request gets, and there is no HTTP route that
		// hands out this node's sealed sequence. The safety screen asks for
		// it with a token carrying `status:read`.
		if user == "public" {
			return Err(format!("'{SEALED}' needs an account"));
		}
		return Ok(Some((&json!(conf().sealed())).into()));
	}

	Err(format!("Resource '{}' not recognized", m.resource))
}

/// Tells everyone with access that a chunk's value moved: the diff for
/// anyone holding the old value, the full view to refresh the rest, and a
/// `chunks` ping for anyone whose access changed with it.
fn broadcast_edit(
	ctx: &SocketCtx,
	db_chunk: &LockedAtomic<DBChunk>,
	id: ChunkId,
	diff: &[String],
	users_to_notify: HashSet<String>,
	user: &str,
) {
	let users = db_chunk.read().unwrap().access_users();
	// The diff's echo gets skipped (we already have the value),
	// the full view does come back around to refresh everything else
	ctx.notify(
		(
			format!("chunks/{}/value/diff", id).as_str(),
			users.clone(),
			&diff,
		)
			.into(),
	);
	ctx
		.tx_resource
		.send(ResourceMessage::from((
			format!("chunks/{}", id).as_str(),
			users,
			&ChunkView::from((db_chunk, user, ViewType::Edit)),
		)))
		.ok();

	if !users_to_notify.is_empty() {
		ctx
			.tx_resource
			.send(ResourceMessage::from(("chunks", users_to_notify)))
			.ok();
	}
}

/// One journaled write, as it arrived
struct Write {
	id: ChunkId,
	value: String,
	op: Option<String>,
	base: Option<String>,
}

/// Builds a conflict copy's value out of the write that lost the race:
/// the writer's text verbatim, its title suffixed with the op so a human
/// can tell the two apart, the original added as a parent (so the copy
/// surfaces in place, under what it forked from), and the marker the
/// inbox keys off.
fn conflict_value(value: &str, original: ChunkId, op: &str) -> String {
	let original = original.to_quint();
	let mut out = match REGEX_TITLE.captures(value) {
		Some(c) => {
			let title = c.get(1).map(|m| m.as_str().trim()).unwrap_or("Conflict");
			let mut parents = c
				.get(2)
				.map(|m| {
					m.as_str()
						.split(',')
						.map(|v| v.trim().to_owned())
						.filter(|v| !v.is_empty())
						.collect::<Vec<_>>()
				})
				.unwrap_or_default();
			if !parents.contains(&original) {
				parents.push(original.clone());
			}
			let rest = &value[c.get(0).unwrap().end()..];
			format!("# {title} ({op}) -> {}\n{rest}", parents.join(", "))
		},
		// No title line to hang the parent off: give the copy one
		None => format!("# Conflict ({op}) -> {original}\n{value}"),
	};
	if !out.ends_with('\n') {
		out.push('\n');
	}
	out.push_str(&format!("{CONFLICT_OF}: {original}\n"));
	out
}

/// Ok reply for a journaled write. `outcome` says what the owner did;
/// `seq` says which snapshot will make it durable, and is what the
/// client's journal keys its awaiting-durable tail on. Chapter 3 upgrades
/// that sequence from "sealed locally" to "K replicas hold it" without
/// moving a field.
fn outcome_reply(v: &OpOutcome) -> Result<Option<SocketMessage>, String> {
	Ok(Some((&json!(v)).into()))
}
fn error_reply(err: &str) -> Result<Option<SocketMessage>, String> {
	Ok(Some((MessageType::Error, &err.to_string()).into()))
}

/// A write that landed, before `write_journaled`'s `record` stamps it
/// with the sequence that will seal it.
fn landed(outcome: Outcome, id: ChunkId, conflict_id: Option<ChunkId>) -> OpOutcome {
	OpOutcome {
		outcome,
		id,
		conflict_id,
		seq: None,
	}
}

/// A write that came out of a client journal:
///
/// 1. op already applied → hand back what we did then (idempotent);
/// 1. id unknown, no base → create with the client-minted id;
/// 1. id known, no base → `IdTaken`, the client re-mints (creates never
///    conflict);
/// 1. base matches the current value → apply, as today;
/// 1. base stale → a conflict copy; the original is never touched.
fn write_journaled(
	w: Write,
	ctx: &SocketCtx,
	db: &LockedAtomic<DB>,
	user: &str,
	ip: ClientIp,
) -> Result<Option<SocketMessage>, String> {
	let Write {
		id,
		value,
		op,
		base,
	} = w;
	// The op id ends up in the dedupe ring and in a chunk's title, so it
	// can't be arbitrary client-supplied text
	if let Some(op) = &op {
		if op.parse::<OpId>().is_err() {
			return Err(format!("'{op}' is not an op id"));
		}
	}

	// 1. A replay: the recorded outcome, relabelled so the client knows
	// this attempt changed nothing while still learning where it landed
	if let Some(op) = &op {
		if let Some(recorded) = db.read().unwrap().op_seen(user, op) {
			log_ip_user_id("chunk_replay", ip.0, user, id.inner().into());
			// `..recorded` carries the *original* sequence: the replay is a
			// no-op, so waiting on a fresh one would be waiting on a seal
			// this write was never going to be in
			return outcome_reply(&OpOutcome {
				outcome: Outcome::Duplicate,
				..recorded
			});
		}
	}

	// Stamps a landed write with the sequence that will seal it, records
	// it against the op, and wakes the seal loop so "seconds" is the RPO.
	//
	// The sequence is read *after* the write has committed, and that order
	// is the whole correctness of durable-ack: a seal that lands between
	// the commit and here snapshots a DB that already holds the write, so
	// the number handed back names a seal it is genuinely in. Read a
	// moment earlier and it could name the seal it just missed.
	let record = |db: &LockedAtomic<DB>, mut outcome: OpOutcome| {
		outcome.seq = conf().pending_seq();
		if let Some(op) = &op {
			db.write().unwrap().op_record(user, op, outcome.clone());
		}
		conf().notify_saved();
		outcome
	};

	// `get_chunk_` ignores access on purpose: an id taken by someone
	// else's note is still taken
	let known = db.read().unwrap().get_chunk_(id).is_some();

	// 2. Create with the id the client minted
	if !known {
		if base.is_some() {
			// Editing something we've never had. Nothing to fork from
			return error_reply("NotFound");
		}
		let db_chunk = DBChunk::from((Some(id), value.as_str(), user));
		let users_to_notify = match db.write().unwrap().set_chunk(db_chunk, user) {
			Ok(v) => v,
			Err(err) => return error_reply(&format!("{err:?}")),
		};
		ctx
			.tx_resource
			.send(ResourceMessage::from(("chunks", users_to_notify)))
			.ok();
		log_ip_user_id("chunk_put", ip.0, user, id.inner().into());
		return outcome_reply(&record(db, landed(Outcome::Created, id, None)));
	}

	// 3. A create whose id someone else got to first
	let Some(base) = base else {
		return error_reply("IdTaken");
	};

	let Some(current) = db
		.read()
		.unwrap()
		.get_chunk(id, user)
		.map(|v| v.read().unwrap().chunk().value.clone())
	else {
		// Taken by a note this user can't see: same answer as missing
		return error_reply("NotFound");
	};

	// 4. Fast-forward: the writer had the current value, as today
	if base == fnv1a(&current).to_string() {
		let db_chunk: DBChunk = (id, value.as_str()).into();
		// Bound the write guard to this statement: recording the op below
		// wants the same lock
		let updated = db.write().unwrap().update_chunk(db_chunk, user);
		match updated {
			Ok((users_to_notify, diff, db_chunk)) => {
				broadcast_edit(ctx, &db_chunk, id, &diff, users_to_notify, user);
				log_ip_user_id("chunk_edit", ip.0, user, id.inner().into());
				return outcome_reply(&record(db, landed(Outcome::Applied, id, None)));
			},
			Err(err) => {
				log_ip_user_id("chunk_edit_error", ip.0, user, id.inner().into());
				return error_reply(&format!("{err:?}"));
			},
		}
	}

	// 5. Stale base. Nothing is merged and nothing is lost: the write
	// lands beside the original, as a copy the writer owns.
	//
	// Readers don't get a copy — offline or not, they were never allowed
	// to write, and a copy would be a write we invented for them.
	let writable = db
		.read()
		.unwrap()
		.get_chunk(id, user)
		.map(|v| {
			v.read()
				.unwrap()
				.has_access(&(user.to_owned(), Access::Write).into())
		})
		.unwrap_or(false);
	if !writable {
		log_ip_user_id("chunk_edit_error", ip.0, user, id.inner().into());
		return error_reply("AuthError");
	}

	// Without an op there's no name to tell the copies apart by
	let op_name = op.clone().unwrap_or_else(common::socket::mint_op);
	let copy = DBChunk::from((None, conflict_value(&value, id, &op_name).as_str(), user));
	let conflict_id = copy.chunk().id;
	let mut users = copy.access_users();
	let users_to_notify = match db.write().unwrap().set_chunk(copy, user) {
		Ok(v) => v,
		Err(err) => return error_reply(&format!("{err:?}")),
	};
	users.extend(users_to_notify);
	// Everyone who can see either side hears about it, the writer included
	// (they're the one with an inbox to refresh)
	if let Some(original) = db.read().unwrap().get_chunk_(id) {
		users.extend(original.read().unwrap().access_users());
	}
	ctx
		.tx_resource
		.send(ResourceMessage::from(("chunks", users)))
		.ok();

	log_ip_user_id("chunk_conflict", ip.0, user, id.inner().into());
	log_ip_user_id("chunk_put", ip.0, user, conflict_id.inner().into());
	// A conflict copy *is* the write landing, as a copy — so it seals like
	// any other write, and the entry waits for that seal like any other
	outcome_reply(&record(
		db,
		landed(Outcome::Conflict, id, Some(conflict_id)),
	))
}

#[cfg(test)]
mod tests {
	use std::{
		collections::HashSet,
		net::{IpAddr, Ipv4Addr},
		sync::{Arc, RwLock},
	};

	use tokio::sync::broadcast;

	use super::*;

	fn test_ip() -> XRealIp { XRealIp(IpAddr::V4(Ipv4Addr::LOCALHOST)) }

	/// DB with one chunk owned by john, readable by nina, invisible to poca
	fn test_setup() -> (
		LockedAtomic<DB>,
		SocketCtx,
		broadcast::Receiver<ResourceMessage>,
	) {
		// Keep test vreji logging out of the dev database
		crate::test_env::log_db();

		let (tx_resource, rx_resource) = broadcast::channel(16);
		let db: LockedAtomic<DB> = Arc::new(RwLock::new(DB::default()));
		db.write()
			.unwrap()
			.set_chunk("# Notes\nshare: nina r".into(), "john")
			.unwrap();
		(db, SocketCtx::new(tx_resource), rx_resource)
	}

	fn user(name: &str) -> UserClaims {
		UserClaims {
			user: name.into(),
			..Default::default()
		}
	}

	fn msg(resource: &str) -> SocketMessage {
		SocketMessage {
			resource: resource.into(),
			..Default::default()
		}
	}

	/// The id of the one seeded chunk
	fn seed_id(db: &LockedAtomic<DB>) -> ChunkId {
		db.read()
			.unwrap()
			.get_chunks("john")
			.first()
			.unwrap()
			.read()
			.unwrap()
			.chunk()
			.id
	}

	/// Parses a reply's value as JSON
	fn value_json(r: &SocketMessage) -> Value {
		serde_json::from_str(r.value.as_deref().unwrap()).unwrap()
	}

	/// A journaled write, the way the app's journal sends one
	fn write(
		id: ChunkId,
		value: &str,
		op: Option<&str>,
		base: Option<&str>,
	) -> SocketMessage {
		SocketMessage {
			resource: format!("chunks/{id}/value"),
			value: Some(value.into()),
			op: op.map(Into::into),
			base: base.map(Into::into),
			..Default::default()
		}
	}

	/// The base marker a client holds for a chunk: its `value_hash`
	fn base_of(db: &LockedAtomic<DB>, id: ChunkId) -> String {
		fnv1a(
			&db
				.read()
				.unwrap()
				.get_chunk_(id)
				.unwrap()
				.read()
				.unwrap()
				.chunk()
				.value,
		)
		.to_string()
	}

	fn value_of(db: &LockedAtomic<DB>, id: ChunkId) -> String {
		db.read()
			.unwrap()
			.get_chunk_(id)
			.unwrap()
			.read()
			.unwrap()
			.chunk()
			.value
			.clone()
	}

	// Journaled writes: op-id dedupe, client-minted creates, conflicts

	#[test]
	fn a_create_uses_the_client_minted_id() {
		let (db, ctx, mut rx) = test_setup();
		let id = ChunkId::default();
		let r = dispatch(
			write(id, "# Offline\n", Some("babab_dabab"), None),
			&ctx,
			&db,
			&user("john"),
			test_ip(),
		)
		.unwrap()
		.unwrap();
		assert_eq!(
			value_json(&r),
			json!({"outcome": "created", "id": id.to_quint()})
		);
		assert_eq!(value_of(&db, id), "# Offline\n");
		// Access changed for john, so his views get a ping
		let ping = rx.try_recv().unwrap();
		assert_eq!(ping.message.resource, "chunks");
	}

	#[test]
	fn a_replayed_op_applies_once() {
		let (db, ctx, _rx) = test_setup();
		let id = ChunkId::default();
		let m = write(id, "# Offline\n", Some("babab_dabab"), None);
		dispatch(m.clone(), &ctx, &db, &user("john"), test_ip()).unwrap();

		// The retry after an ambiguous failure carries the same op. Even
		// with a different value it must not apply again.
		let r = dispatch(
			write(id, "# Sent twice\n", Some("babab_dabab"), None),
			&ctx,
			&db,
			&user("john"),
			test_ip(),
		)
		.unwrap()
		.unwrap();
		// Relabelled, but still says where the write landed
		assert_eq!(
			value_json(&r),
			json!({"outcome": "duplicate", "id": id.to_quint()})
		);
		assert_eq!(value_of(&db, id), "# Offline\n");
	}

	#[test]
	fn a_replay_reports_the_sequence_it_was_recorded_under() {
		let (db, ctx, _rx) = test_setup();
		let id = seed_id(&db);
		// What a node that seals recorded for this op the first time round
		db.write()
			.unwrap()
			.op_record("john", "babab_dabab", OpOutcome {
				outcome: Outcome::Applied,
				id,
				conflict_id: None,
				seq: Some(5),
			});
		let r = dispatch(
			write(id, "# Sent twice\n", Some("babab_dabab"), Some("1")),
			&ctx,
			&db,
			&user("john"),
			test_ip(),
		)
		.unwrap()
		.unwrap();
		// A fresh sequence here would have the client waiting on a seal this
		// write was never going to be in
		assert_eq!(
			value_json(&r),
			json!({"outcome": "duplicate", "id": id.to_quint(), "seq": 5})
		);
	}

	#[test]
	fn a_node_that_doesnt_seal_promises_nothing() {
		let (db, ctx, _rx) = test_setup();
		// No seal loop in this process, so the resource answers `null` and
		// an outcome carries no sequence — which is exactly the pre-pool
		// behavior: the client's entry clears at ack
		let r = dispatch(msg("sealed"), &ctx, &db, &user("john"), test_ip())
			.unwrap()
			.unwrap();
		assert_eq!(value_json(&r), json!(null));

		let id = ChunkId::default();
		let r = dispatch(
			write(id, "# Offline\n", Some("babab_dabab"), None),
			&ctx,
			&db,
			&user("john"),
			test_ip(),
		)
		.unwrap()
		.unwrap();
		assert_eq!(
			value_json(&r),
			json!({"outcome": "created", "id": id.to_quint()})
		);
	}

	#[test]
	fn an_op_is_only_a_replay_for_its_own_user() {
		let (db, ctx, _rx) = test_setup();
		let id = ChunkId::default();
		dispatch(
			write(id, "# John's\n", Some("babab_dabab"), None),
			&ctx,
			&db,
			&user("john"),
			test_ip(),
		)
		.unwrap();
		// nina minting the same op id is a different write entirely; the id
		// is taken, so she re-mints
		let r = dispatch(
			write(id, "# Nina's\n", Some("babab_dabab"), None),
			&ctx,
			&db,
			&user("nina"),
			test_ip(),
		)
		.unwrap()
		.unwrap();
		assert_eq!(r._type, Some(MessageType::Error));
		assert_eq!(value_json(&r), json!("IdTaken"));
	}

	#[test]
	fn a_create_on_a_taken_id_is_refused() {
		let (db, ctx, _rx) = test_setup();
		let id = seed_id(&db);
		let r = dispatch(
			write(id, "# Mine now\n", Some("babab_dabab"), None),
			&ctx,
			&db,
			&user("john"),
			test_ip(),
		)
		.unwrap()
		.unwrap();
		assert_eq!(value_json(&r), json!("IdTaken"));
		assert_eq!(value_of(&db, id), "# Notes\nshare: nina r");
		// Refused writes aren't recorded: the client re-mints and retries
		assert_eq!(db.read().unwrap().op_seen("john", "babab_dabab"), None);
	}

	#[test]
	fn an_edit_against_an_unknown_id_is_not_found() {
		let (db, ctx, _rx) = test_setup();
		let r = dispatch(
			write(
				ChunkId::default(),
				"# Ghost\n",
				Some("babab_dabab"),
				Some("1"),
			),
			&ctx,
			&db,
			&user("john"),
			test_ip(),
		)
		.unwrap()
		.unwrap();
		assert_eq!(value_json(&r), json!("NotFound"));
	}

	#[test]
	fn a_matching_base_fast_forwards() {
		let (db, ctx, mut rx) = test_setup();
		let id = seed_id(&db);
		let value = "# Notes\nHello :)\nshare: nina r";
		let r = dispatch(
			write(id, value, Some("babab_dabab"), Some(&base_of(&db, id))),
			&ctx,
			&db,
			&user("john"),
			test_ip(),
		)
		.unwrap()
		.unwrap();
		assert_eq!(
			value_json(&r),
			json!({"outcome": "applied", "id": id.to_quint()})
		);
		assert_eq!(value_of(&db, id), value);
		// Same broadcasts as a plain edit: diff then full view
		assert_eq!(
			rx.try_recv().unwrap().message.resource,
			format!("chunks/{id}/value/diff")
		);
		assert_eq!(
			rx.try_recv().unwrap().message.resource,
			format!("chunks/{id}")
		);
	}

	#[test]
	fn a_stale_base_makes_a_conflict_copy() {
		let (db, ctx, mut rx) = test_setup();
		let id = seed_id(&db);
		let original = value_of(&db, id);

		let r = dispatch(
			write(
				id,
				"# Notes\nwritten on the train\nshare: nina r",
				Some("babab_dabab"),
				Some(&fnv1a("something else").to_string()),
			),
			&ctx,
			&db,
			&user("john"),
			test_ip(),
		)
		.unwrap()
		.unwrap();

		let v = value_json(&r);
		assert_eq!(v["outcome"], "conflict");
		assert_eq!(v["id"], id.to_quint());
		let copy_id: ChunkId = v["conflict_id"].as_str().unwrap().parse().unwrap();

		// The original is untouched: nothing merged, nothing lost
		assert_eq!(value_of(&db, id), original);

		// The copy is the writer's, carries the marker, keeps their text,
		// and hangs off the original so it surfaces in place
		let copy = db.read().unwrap().get_chunk(copy_id, "john").unwrap();
		let copy = copy.read().unwrap();
		assert_eq!(copy.chunk().owner, "john");
		assert!(copy.chunk().value.contains("written on the train"));
		assert_eq!(
			copy.get_prop::<String>(CONFLICT_OF).as_deref(),
			Some(id.to_quint().as_str())
		);
		assert_eq!(
			copy
				.get_prop::<String>("title")
				.map(|v| v.trim().to_owned()),
			Some("Notes (babab_dabab)".to_owned())
		);
		assert_eq!(
			copy.parents(None)[0].read().unwrap().chunk().id,
			id,
			"the copy is a child of the original"
		);

		// Both sides' authors hear about it, the writer included: they're
		// the one with an inbox to refresh
		let ping = rx.try_recv().unwrap();
		assert_eq!(ping.message.resource, "chunks");
		assert_eq!(
			ping.users,
			Some(HashSet::from(["john".to_string(), "nina".to_string()]))
		);
	}

	#[test]
	fn a_second_stale_write_is_a_second_copy() {
		// Coalescing keeps this to one copy per resource per reunion, but
		// two genuinely separate ops must not overwrite each other
		let (db, ctx, _rx) = test_setup();
		let id = seed_id(&db);
		let stale = fnv1a("something else").to_string();
		for op in ["babab_dabab", "lusab_babad"] {
			dispatch(
				write(id, "# Notes\ndraft\nshare: nina r", Some(op), Some(&stale)),
				&ctx,
				&db,
				&user("john"),
				test_ip(),
			)
			.unwrap();
		}
		let r = dispatch(msg("views/conflicts"), &ctx, &db, &user("john"), test_ip())
			.unwrap()
			.unwrap();
		assert_eq!(value_json(&r).as_array().unwrap().len(), 2);
	}

	#[test]
	fn a_reader_gets_an_error_not_a_copy() {
		// A copy for someone who was never allowed to write would be a
		// write we invented for them
		let (db, ctx, _rx) = test_setup();
		let id = seed_id(&db);
		let r = dispatch(
			write(
				id,
				"# Notes\nnina was here\nshare: nina r",
				Some("babab_dabab"),
				Some(&fnv1a("something else").to_string()),
			),
			&ctx,
			&db,
			&user("nina"),
			test_ip(),
		)
		.unwrap()
		.unwrap();
		assert_eq!(value_json(&r), json!("AuthError"));
		assert_eq!(db.read().unwrap().get_chunks("nina").len(), 1);
	}

	#[test]
	fn a_bad_op_id_is_refused() {
		let (db, ctx, _rx) = test_setup();
		// The op lands in the dedupe ring and in a copy's title, so it
		// can't be arbitrary client text
		assert_eq!(
			dispatch(
				write(seed_id(&db), "# x\n", Some("../../etc/passwd"), None),
				&ctx,
				&db,
				&user("john"),
				test_ip()
			),
			Err("'../../etc/passwd' is not an op id".into())
		);
	}

	#[test]
	fn a_base_without_an_op_still_conflicts() {
		// Base checking doesn't require journaling; only dedupe does
		let (db, ctx, _rx) = test_setup();
		let id = seed_id(&db);
		let r = dispatch(
			write(
				id,
				"# Notes\nstale\nshare: nina r",
				None,
				Some(&fnv1a("something else").to_string()),
			),
			&ctx,
			&db,
			&user("john"),
			test_ip(),
		)
		.unwrap()
		.unwrap();
		assert_eq!(value_json(&r)["outcome"], "conflict");
	}

	#[test]
	fn views_conflicts_only_lists_copies() {
		let (db, ctx, _rx) = test_setup();
		let id = seed_id(&db);
		let r = dispatch(msg("views/conflicts"), &ctx, &db, &user("john"), test_ip())
			.unwrap()
			.unwrap();
		assert_eq!(value_json(&r).as_array().unwrap().len(), 0);

		dispatch(
			write(
				id,
				"# Notes\nstale\nshare: nina r",
				Some("babab_dabab"),
				Some(&fnv1a("something else").to_string()),
			),
			&ctx,
			&db,
			&user("john"),
			test_ip(),
		)
		.unwrap();

		let r = dispatch(msg("views/conflicts"), &ctx, &db, &user("john"), test_ip())
			.unwrap()
			.unwrap();
		let v = value_json(&r);
		assert_eq!(v.as_array().unwrap().len(), 1);
		assert_eq!(v[0]["conflict_of"], id.to_quint());

		// The copy carries the writer's text verbatim, share line included,
		// so the collaborator who has to help resolve it sees it too
		let r = dispatch(msg("views/conflicts"), &ctx, &db, &user("nina"), test_ip())
			.unwrap()
			.unwrap();
		assert_eq!(value_json(&r).as_array().unwrap().len(), 1);

		// Someone with no access to either side sees nothing
		let r = dispatch(msg("views/conflicts"), &ctx, &db, &user("poca"), test_ip())
			.unwrap()
			.unwrap();
		assert_eq!(value_json(&r).as_array().unwrap().len(), 0);
	}

	#[test]
	fn conflict_value_keeps_existing_parents() {
		let original: ChunkId = "lusab_babad".parse().unwrap();
		let v = conflict_value("# Note -> kajir_kajir\nbody\n", original, "babab_dabab");
		assert_eq!(
			v,
			"# Note (babab_dabab) -> kajir_kajir, lusab_babad\nbody\nconflict_of: lusab_babad\n"
		);
		// A value with no title line still gets a parent and a marker
		let v = conflict_value("just text", original, "babab_dabab");
		assert_eq!(
			v,
			"# Conflict (babab_dabab) -> lusab_babad\njust text\nconflict_of: lusab_babad\n"
		);
	}

	#[test]
	fn unknown_resource_errors() {
		let (db, ctx, _rx) = test_setup();
		assert_eq!(
			dispatch(msg("nope"), &ctx, &db, &user("john"), test_ip()),
			Err("Resource 'nope' not recognized".into())
		);
	}

	#[test]
	fn bare_chunks_is_not_served() {
		let (db, ctx, _rx) = test_setup();
		assert_eq!(
			dispatch(msg("chunks"), &ctx, &db, &user("john"), test_ip()),
			Ok(None)
		);
	}

	#[test]
	fn invalid_chunk_id_errors() {
		let (db, ctx, _rx) = test_setup();
		assert_eq!(
			dispatch(
				msg("chunks/nope/value"),
				&ctx,
				&db,
				&user("john"),
				test_ip()
			),
			Err("'nope' is not a ChunkId".into())
		);
	}

	#[test]
	fn get_chunk_view() {
		let (db, ctx, _rx) = test_setup();
		let id = seed_id(&db);
		let r = dispatch(
			msg(&format!("chunks/{id}")),
			&ctx,
			&db,
			&user("john"),
			test_ip(),
		)
		.unwrap()
		.unwrap();
		let v = value_json(&r);
		assert_eq!(v["owner"], "john");
		// The Edit view doesn't include the value itself, just its hash
		assert!(v.get("value").is_none());
		assert_eq!(
			v["value_hash"],
			json!(common::utils::fnv1a("# Notes\nshare: nina r").to_string())
		);
	}

	#[test]
	fn get_chunk_value() {
		let (db, ctx, _rx) = test_setup();
		let id = seed_id(&db);
		for (who, expected) in [("john", true), ("nina", true), ("poca", false)] {
			let r = dispatch(
				msg(&format!("chunks/{id}/value")),
				&ctx,
				&db,
				&user(who),
				test_ip(),
			)
			.unwrap()
			.unwrap();
			if expected {
				assert_eq!(
					serde_json::from_str::<String>(r.value.as_deref().unwrap()).unwrap(),
					"# Notes\nshare: nina r",
					"{who} should read the value"
				);
			} else {
				// No access looks exactly like a missing chunk
				assert_eq!(r._type, Some(MessageType::Error));
				assert_eq!(r.value.as_deref(), Some("\"NotFound\""));
			}
		}
	}

	#[test]
	fn edit_broadcasts_diff_and_view() {
		let (db, ctx, mut rx) = test_setup();
		let id = seed_id(&db);
		let everyone = Some(HashSet::from(["john".to_string(), "nina".to_string()]));

		let m = SocketMessage {
			resource: format!("chunks/{id}/value"),
			value: Some("# Notes\nHello :)\nshare: nina r".into()),
			..Default::default()
		};
		let r = dispatch(m, &ctx, &db, &user("john"), test_ip())
			.unwrap()
			.unwrap();
		assert_eq!(r._type, Some(MessageType::Ok));

		// DB was updated
		assert_eq!(
			db.read()
				.unwrap()
				.get_chunk(id, "john")
				.unwrap()
				.read()
				.unwrap()
				.chunk()
				.value,
			"# Notes\nHello :)\nshare: nina r"
		);

		// First broadcast: the diff, scoped to users with access
		let diff = rx.try_recv().unwrap();
		assert_eq!(diff.message.resource, format!("chunks/{id}/value/diff"));
		assert_eq!(diff.users, everyone);
		assert_eq!(
			serde_json::from_str::<Vec<String>>(&diff.message.value.unwrap()).unwrap(),
			vec!["K1", "AHello :)", "K1"]
		);

		// Second broadcast: the full view, same scoping, with the new value's hash
		let view = rx.try_recv().unwrap();
		assert_eq!(view.message.resource, format!("chunks/{id}"));
		assert_eq!(view.users, everyone);
		let v: Value = serde_json::from_str(&view.message.value.unwrap()).unwrap();
		assert_eq!(
			v["value_hash"],
			json!(common::utils::fnv1a("# Notes\nHello :)\nshare: nina r").to_string())
		);

		// Access didn't change, so no "chunks" list ping
		assert!(rx.try_recv().is_err());
	}

	#[test]
	fn edit_without_access_errors() {
		let (db, ctx, _rx) = test_setup();
		let id = seed_id(&db);
		let m = SocketMessage {
			resource: format!("chunks/{id}/value"),
			value: Some("# Hacked".into()),
			..Default::default()
		};
		let r = dispatch(m, &ctx, &db, &user("poca"), test_ip())
			.unwrap()
			.unwrap();
		assert_eq!(r._type, Some(MessageType::Error));
		// And the value is untouched
		assert_eq!(
			db.read()
				.unwrap()
				.get_chunk(id, "john")
				.unwrap()
				.read()
				.unwrap()
				.chunk()
				.value,
			"# Notes\nshare: nina r"
		);
	}

	#[test]
	fn views_notes() {
		let (db, ctx, _rx) = test_setup();
		let r = dispatch(msg("views/notes"), &ctx, &db, &user("john"), test_ip())
			.unwrap()
			.unwrap();
		assert_eq!(value_json(&r).as_array().unwrap().len(), 1);

		let r = dispatch(msg("views/notes"), &ctx, &db, &user("poca"), test_ip())
			.unwrap()
			.unwrap();
		assert_eq!(value_json(&r).as_array().unwrap().len(), 0);
	}

	#[test]
	fn views_well() {
		let (db, ctx, _rx) = test_setup();
		let r = dispatch(msg("views/well"), &ctx, &db, &user("john"), test_ip())
			.unwrap()
			.unwrap();
		// GraphView serializes as [value, children?]
		assert_eq!(value_json(&r)[1].as_array().unwrap().len(), 1);
	}

	#[test]
	fn views_needs_a_name() {
		let (db, ctx, _rx) = test_setup();
		assert_eq!(
			dispatch(msg("views"), &ctx, &db, &user("john"), test_ip()),
			Err("View needs a name".into())
		);
	}

	#[test]
	fn user_resource_has_note_stats() {
		let (db, ctx, _rx) = test_setup();
		let r = dispatch(msg("user"), &ctx, &db, &user("john"), test_ip())
			.unwrap()
			.unwrap();
		let v = value_json(&r);
		assert_eq!(v["user"], "john");
		assert_eq!(v["notes_visible"], 1);
		assert_eq!(v["notes_owned"], 1);
		assert_eq!(v["notes_owned_public"], 0);
	}

	// The public tier over the socket. A logged-out socket must answer
	// exactly what a logged-out HTTP request answers — no more.

	/// Seeds a chunk shared with `public`, returns its id
	fn seed_public(db: &LockedAtomic<DB>) -> ChunkId {
		let chunk: DBChunk = "# Public\nHello world\nshare: public r".into();
		let id = chunk.chunk().id;
		db.write().unwrap().set_chunk(chunk, "john").unwrap();
		id
	}

	#[test]
	fn a_logged_out_socket_reads_a_shared_chunk_by_id() {
		let (db, ctx, _rx) = test_setup();
		// john's unshared note, before a second one muddies `seed_id`
		let id_private = seed_id(&db);
		let id_public = seed_public(&db);

		let r = dispatch(
			msg(&format!("chunks/{id_public}")),
			&ctx,
			&db,
			&user("public"),
			test_ip(),
		)
		.unwrap()
		.unwrap();
		assert_eq!(value_json(&r)["id"], json!(id_public.to_quint()));

		let r = dispatch(
			msg(&format!("chunks/{id_public}/value")),
			&ctx,
			&db,
			&user("public"),
			test_ip(),
		)
		.unwrap()
		.unwrap();
		assert!(value_json(&r).as_str().unwrap().contains("Hello world"));

		// Anything not shared is NotFound, same as over HTTP
		let r = dispatch(
			msg(&format!("chunks/{id_private}")),
			&ctx,
			&db,
			&user("public"),
			test_ip(),
		)
		.unwrap()
		.unwrap();
		assert_eq!(r._type, Some(MessageType::Error));
	}

	#[test]
	fn a_logged_out_socket_gets_no_views_and_no_writes() {
		let (db, ctx, _rx) = test_setup();
		let id = seed_public(&db);
		let before = value_of(&db, id);

		// No listing, no graph, no inbox
		for view in ["views/notes", "views/conflicts"] {
			let r = dispatch(msg(view), &ctx, &db, &user("public"), test_ip())
				.unwrap()
				.unwrap();
			assert_eq!(
				value_json(&r).as_array().unwrap().len(),
				0,
				"'{view}' must stay empty for a logged-out socket"
			);
		}
		let r = dispatch(msg("views/well"), &ctx, &db, &user("public"), test_ip())
			.unwrap()
			.unwrap();
		assert_eq!(
			value_json(&r),
			json!([null]),
			"the well has no children to walk for public"
		);

		// A plain edit, and a journaled one, both refused
		let r = dispatch(
			SocketMessage {
				resource: format!("chunks/{id}/value"),
				value: Some("# Public\ndefaced\nshare: public r".into()),
				..Default::default()
			},
			&ctx,
			&db,
			&user("public"),
			test_ip(),
		)
		.unwrap()
		.unwrap();
		assert_eq!(r._type, Some(MessageType::Error));

		let base = base_of(&db, id);
		let r = dispatch(
			write(id, "# Public\ndefaced\n", Some("babab_dabab"), Some(&base)),
			&ctx,
			&db,
			&user("public"),
			test_ip(),
		)
		.unwrap()
		.unwrap();
		assert_eq!(r._type, Some(MessageType::Error));

		// A create, too — an unknown id is the one write that doesn't need
		// access to anything that already exists
		let r = dispatch(
			write(ChunkId::default(), "# Theirs\n", Some("babab_dabaf"), None),
			&ctx,
			&db,
			&user("public"),
			test_ip(),
		)
		.unwrap()
		.unwrap();
		assert_eq!(r._type, Some(MessageType::Error));

		assert_eq!(value_of(&db, id), before, "nothing public sent landed");
		assert_eq!(db.read().unwrap().get_chunks("public").len(), 0);
	}

	#[test]
	fn a_logged_out_socket_is_told_nothing_about_the_pool() {
		let (db, ctx, _rx) = test_setup();
		assert!(
			dispatch(msg(SEALED), &ctx, &db, &user("public"), test_ip()).is_err(),
			"the node's sealed sequence isn't public"
		);
		assert!(dispatch(msg(SEALED), &ctx, &db, &user("john"), test_ip()).is_ok());
	}
}
