use std::{collections::VecDeque, net::SocketAddr};

use auth::UserClaims;
use axum::{
	Extension,
	extract::{ConnectInfo, WebSocketUpgrade},
	response::Response,
};
use common::{
	socket::{ResourceSender, SocketMessage, upgrade_socket},
	utils::LockedAtomic,
};
use serde_json::json;
use tokio::sync::watch;

use crate::{
	db::{
		DB, MediaId,
		view::{Cursor, CursorQuery, MediaVec, SortType},
		views::{self, ViewId},
	},
	serve::socket_opts,
};

/// Don't let clients ask for unbounded pages
const MAX_PAGE_LIMIT: usize = 100;

pub async fn websocket_handler(
	ws: WebSocketUpgrade,
	headers: axum::http::HeaderMap,
	Extension(user): Extension<UserClaims>,
	Extension(db): Extension<LockedAtomic<DB>>,
	Extension(tx_resource): Extension<ResourceSender>,
	Extension(rx_shutdown): Extension<watch::Receiver<()>>,
	ConnectInfo(address): ConnectInfo<SocketAddr>,
) -> Response {
	let opts = socket_opts(&user);
	let dispatch_user = user.user.clone();
	// The asker's own token, forwarded to lanli when a view's paged read
	// needs a meaning filter resolved (`docs/kurji.md`: "scoped to the
	// asker's token") — read once, off the upgrade request's own cookie,
	// since `UserClaims` doesn't carry it back out.
	let auth_token = views::auth_cookie(&headers).unwrap_or_default();
	upgrade_socket(
		ws,
		user.user,
		address,
		tx_resource,
		rx_shutdown,
		opts,
		move |m, _ctx| dispatch(m, &db, &dispatch_user, &auth_token),
	)
}

/// Resource dispatch: turns a request into a reply, or an error reason
fn dispatch(
	m: SocketMessage,
	db: &LockedAtomic<DB>,
	user: &str,
	auth_token: &str,
) -> Result<Option<SocketMessage>, String> {
	let get_all = || {
		let mut chunks: MediaVec = db.read().unwrap().get_all(user).into();
		chunks.sort(SortType::Created);

		json!(Vec::<crate::db::Media>::from(chunks))
	};
	// Like get_all, but paged
	let get_paged = |query: CursorQuery| {
		let search = query
			.search
			.as_deref()
			.map(str::to_lowercase)
			.filter(|s| !s.is_empty());
		// The attic is invisible to every listing — but a search that names
		// ids (the librarian's hits) is not a listing: a named record the
		// caller owns answers from either wing. Ids without a search still
		// change nothing.
		let naming = search.is_some() && !query.ids.is_empty();
		let mut chunks: MediaVec = if naming {
			db.read().unwrap().owned(user).into()
		} else {
			db.read().unwrap().get_all(user).into()
		};
		chunks.sort(query.sort);
		let limit = query.limit.min(MAX_PAGE_LIMIT);
		let items = chunks
			.0
			.iter()
			.filter(|v| {
				let m = v.read().unwrap();
				let named = naming && query.ids.contains(&m.id);
				(DB::on_the_counter(&m) || named)
					&& query.kind.map_or(true, |k| k.matches(&m))
					&& search.as_ref().map_or(true, |s| {
						m.name.to_lowercase().contains(s.as_str())
							|| m.id.to_quint().contains(s.as_str())
							|| named
					})
			})
			.collect::<Vec<_>>();
		let iter = items.iter();
		let data = match query.cursor {
			Some(Cursor::Before(id)) => iter
				.rev()
				.skip_while(|v| v.read().unwrap().id != id)
				.take(limit)
				.map(|f| f.read().unwrap().clone())
				.collect::<Vec<_>>(),
			Some(Cursor::After(id)) => iter
				.skip_while(|v| v.read().unwrap().id != id)
				.take(limit)
				.map(|f| f.read().unwrap().clone())
				.collect::<Vec<_>>(),
			None => iter
				.take(limit)
				.map(|f| f.read().unwrap().clone())
				.collect::<Vec<_>>(),
		};
		// The demand signal (docs/kurji.md, seam 1): a page answered is a
		// page about to render, so its derivables warm at background
		// priority — never at add, never at boot, only here.
		let ids: Vec<MediaId> = data.iter().map(|m| m.id).collect();
		db.write().unwrap().prewarm(&ids);
		json!({"query": query,"data":data})
	};
	// A membership view's own page: resolved fresh (`docs/kurji.md`'s
	// seam 2) then paged with the gallery's own cursor/limit/sort/kind/
	// search — `CursorQuery`'s shape stays one protocol, per the ratified
	// view contract. `complete: false` is the honesty line: a meaning
	// filter needed lanli and it couldn't answer, so `data` is empty
	// rather than a plausible subset (`docs/kurji.md`, "What must not
	// happen").
	//
	// Two fields ride beside the records, both about *this page* and
	// neither on the record itself:
	//
	// - `places` — where each record lives, one slash path per place, and
	//   several per record when the same bytes sit on several machines
	//   (item 5's tree layout, `DB::places_of`). Only when the query asks:
	//   the answer costs one walk of the tree and a flat grid wants none
	//   of it.
	// - `order` and, when it fell back, `reason` — what the page is
	//   *actually* sorted in. A `closest` that couldn't reach the
	//   librarian is newest and says so, with the reason attached;
	//   `complete` stays true because the membership is whole, and only
	//   the render fell back.
	let get_view_paged = |view: &crate::db::views::View, query: CursorQuery| {
		// lanli is asked first, with no lock in hand (`views::lanli_resolve`'s
		// doc: a network hop under `db.read()` is how the meaning half used
		// to hang the door), then the resolution reads the answers back.
		let ids = views::lanli_resolve_now(auth_token, &views::meaning_of(&view.membership))
			.and_then(|answers| {
				db.read()
					.unwrap()
					.resolve_view(user, view, &views::answered(&answers))
			});
		let ids = match ids {
			Ok(ids) => ids,
			Err(reason) => {
				return json!({
					"query": query,
					"data": Vec::<crate::db::Media>::new(),
					"complete": false,
					"reason": reason,
				});
			},
		};
		// The view's own order (item 9), which is part of the *question*
		// and not the layout — asked with no lock held, like everything
		// else lanli answers. `Closest` is a rank over the membership
		// already decided above, never a second gate, and an order lanli
		// can't answer degrades to newest rather than refusing the page:
		// a render falls back, a question does not.
		let asked = view.effective_order();
		let answered = if asked == views::Order::Closest {
			views::lanli_closest_now(auth_token, &views::meaning_of(&view.membership))
		} else {
			Ok(Default::default())
		};
		let (ordered, ranked, order_reason) = views::ordered_page(asked, answered);
		let search = query
			.search
			.as_deref()
			.map(str::to_lowercase)
			.filter(|s| !s.is_empty());
		let members: Vec<LockedAtomic<crate::db::Media>> = ids
			.iter()
			.filter_map(|id| db.read().unwrap().get(*id))
			.collect();
		let mut chunks: MediaVec = members.into();
		chunks.sort(query.sort);
		// Stable, so every record lanli said nothing about keeps the sort
		// above as its tie-break.
		views::rank_by_closest(&mut chunks.0, &ranked);
		let limit = query.limit.min(MAX_PAGE_LIMIT);
		let items = chunks
			.0
			.iter()
			.filter(|v| {
				let m = v.read().unwrap();
				query.kind.map_or(true, |k| k.matches(&m))
					&& search.as_ref().map_or(true, |s| {
						m.name.to_lowercase().contains(s.as_str())
							|| m.id.to_quint().contains(s.as_str())
					})
			})
			.collect::<Vec<_>>();
		let iter = items.iter();
		let data = match query.cursor {
			Some(Cursor::Before(id)) => iter
				.rev()
				.skip_while(|v| v.read().unwrap().id != id)
				.take(limit)
				.map(|f| f.read().unwrap().clone())
				.collect::<Vec<_>>(),
			Some(Cursor::After(id)) => iter
				.skip_while(|v| v.read().unwrap().id != id)
				.take(limit)
				.map(|f| f.read().unwrap().clone())
				.collect::<Vec<_>>(),
			None => iter
				.take(limit)
				.map(|f| f.read().unwrap().clone())
				.collect::<Vec<_>>(),
		};
		let warm: Vec<MediaId> = data.iter().map(|m| m.id).collect();
		db.write().unwrap().prewarm(&warm);
		// Where each record on this page lives (item 5), when the render
		// asked: one walk of the tree per page, never one ask per record
		// (`DB::places_of`).
		let places = query
			.places
			.then(|| db.read().unwrap().places_of(user, &warm));
		let mut answer = json!({
			"query": query,
			"data": data,
			"complete": true,
			"order": String::from(ordered),
		});
		if let Some(places) = places {
			answer["places"] = json!(places);
		}
		// A fallback with no reason is a fallback nobody can act on: the
		// membership here is whole (`complete` stays true — the *records*
		// are all of them), and this says why the order isn't the one
		// asked for.
		if let Some(why) = order_reason {
			answer["reason"] = json!(why);
		}
		answer
	};

	let mut res = m.resource.split('/').collect::<VecDeque<_>>();
	let mut piece = res.pop_front();

	// A tail the dispatcher doesn't know is refused, never answered as if
	// it weren't there: a reply lands on whichever subscription shares its
	// resource string, so a typo answered is a subscription that never
	// hears its pings
	let unknown = || -> Result<Option<SocketMessage>, String> {
		Err(format!("Resource '{}' not recognized", m.resource))
	};

	if piece == Some("tasks") {
		if !res.is_empty() {
			return unknown();
		}
		return Ok(Some((&db.read().unwrap().tasks_len()).into()));
	} else if piece == Some("media") {
		let root_id = res.pop_front().map(MediaId::from_quint);
		if let Some(Ok(id)) = root_id {
			if !res.is_empty() {
				return unknown();
			}
			return Ok(Some(
				(&db.read().unwrap().get(id).map(crate::db::Media::from)).into(),
			));
		}
		return Err("Media request needs a valid id".into());
	} else if piece == Some("views") {
		piece = res.pop_front();

		if piece.is_none() {
			// The list, whole — a builder re-renders here on a ping (the
			// ratified view contract, kurji seam 2's socket door). Minting
			// the starter set on first ask lives inside `views_of`.
			let list = db.write().unwrap().views_of(user);
			return Ok(Some((&list).into()));
		}
		if piece == Some("all") {
			piece = res.pop_front();
			if piece == Some("paged") {
				// The chrome's search overlay asks under its own name,
				// `views/all/paged/search` — the same page, a distinct
				// resource string, so its twenty hits land on its
				// subscription and not the grid's
				// (`web/apps/kurji/store.js`, `search`)
				match res.pop_front() {
					None | Some("search") if res.is_empty() => {},
					_ => return unknown(),
				}
				let cursor_query = m
					.value
					.as_deref()
					.and_then(|value| serde_json::from_str::<CursorQuery>(value).ok())
					.unwrap_or_default();
				return Ok(Some((&get_paged(cursor_query)).into()));
			}
			if piece.is_some() {
				return unknown();
			}
			return Ok(Some((&get_all()).into()));
		}
		// A membership view by id: `views/{id}/paged` — its members,
		// paged, same cursor shape as the gallery's own paging.
		let Some(Ok(id)) = piece.map(ViewId::from_quint) else {
			return Err(format!("View '{piece:?}' not recognized"));
		};
		if res.pop_front() != Some("paged") || !res.is_empty() {
			return unknown();
		}
		let Some(view) = db.read().unwrap().get_view(id, user) else {
			return Err(format!("View '{piece:?}' not recognized"));
		};
		let cursor_query = m
			.value
			.as_deref()
			.and_then(|value| serde_json::from_str::<CursorQuery>(value).ok())
			.unwrap_or_default();
		return Ok(Some((&get_view_paged(&view, cursor_query)).into()));
	} else if piece == Some("user") {
		if !res.is_empty() {
			return unknown();
		}
		let stats = db.read().unwrap().user_stats(user);

		return Ok(Some((&stats).into()));
	}

	unknown()
}

#[cfg(test)]
mod tests {
	use std::sync::{Arc, RwLock};

	use serde_json::Value;

	use super::*;
	use crate::db::{
		Arrival, Arrived, Media,
		meta::FileMeta,
		probe::{Probe, SourceKind},
		version::{VersionReference, VersionString},
		view::KindFacet,
		views::{Filter, Layout, Membership, NameScheme, Order, Shape},
	};

	/// An in-memory DB (`DB::default` touches no disk)
	fn test_db() -> LockedAtomic<DB> { Arc::new(RwLock::new(DB::default())) }

	/// Shadows `super::dispatch` for every test below: production dispatch
	/// also takes the asker's own token (`views/{id}/paged`'s lanli ask,
	/// kurji seam 2) — nothing here needs one, so this shim keeps every
	/// existing 3-arg call site as it was.
	fn dispatch(
		m: SocketMessage,
		db: &LockedAtomic<DB>,
		user: &str,
	) -> Result<Option<SocketMessage>, String> {
		super::dispatch(m, db, user, "")
	}

	fn msg(resource: &str) -> SocketMessage {
		SocketMessage {
			resource: resource.into(),
			..Default::default()
		}
	}

	/// Adds a media item for `owner`, returns its id.
	/// `add` stamps `created` with the current time, so we pin it
	/// afterwards to get a deterministic Created-sort order.
	fn add_media(
		db: &LockedAtomic<DB>,
		id: u64,
		name: &str,
		owner: &str,
		created: u64,
	) -> MediaId {
		let mut meta = FileMeta::default();
		meta.size = id * 10;
		let media = Media {
			id: id.into(),
			name: name.into(),
			meta,
			..Default::default()
		};
		let locked = db.write().unwrap().add(media, owner.into());
		locked.write().unwrap().created = created;
		id.into()
	}

	/// Like [`add_media`], with real bytes behind it — the tree names a
	/// record by its blake3, and `FileMeta::default` has none.
	fn add_blobbed(db: &LockedAtomic<DB>, id: u64, name: &str, owner: &str) -> MediaId {
		let media = Media {
			id: id.into(),
			name: name.into(),
			meta: FileMeta::from(&vec![id as u8]),
			..Default::default()
		};
		db.write().unwrap().add(media, owner.into());
		id.into()
	}

	fn flat_layout() -> Layout {
		Layout {
			shape: Shape::Flat,
			name: NameScheme::Given,
		}
	}

	/// Parses a reply's value as JSON
	fn value_json(r: &SocketMessage) -> Value {
		serde_json::from_str(r.value.as_deref().unwrap()).unwrap()
	}

	/// Post-add surgery on a media's meta — the socket layer reads whatever
	/// the DB holds, so tests shape it directly.
	fn edit_meta(db: &LockedAtomic<DB>, id: MediaId, f: impl FnOnce(&mut FileMeta)) {
		let m = db.read().unwrap().get(id).unwrap();
		f(&mut m.write().unwrap().meta);
	}

	fn paged_msg(query: &CursorQuery) -> SocketMessage {
		SocketMessage {
			resource: "views/all/paged".into(),
			value: Some(serde_json::to_string(query).unwrap()),
			..Default::default()
		}
	}

	#[test]
	fn views_all_returns_only_own_media() {
		let db = test_db();
		add_media(&db, 1, "Cat Picture", "john", 1);
		add_media(&db, 2, "Dog Photo", "john", 2);
		add_media(&db, 3, "Nina's Song", "nina", 3);

		let r = dispatch(msg("views/all"), &db, "john").unwrap().unwrap();
		let v = value_json(&r);
		let items = v.as_array().unwrap();
		assert_eq!(items.len(), 2);
		// Sorted by created, descending
		assert_eq!(items[0]["name"], "Dog Photo");
		assert_eq!(items[1]["name"], "Cat Picture");

		// Another user sees only their own media
		let r = dispatch(msg("views/all"), &db, "nina").unwrap().unwrap();
		let v = value_json(&r);
		let items = v.as_array().unwrap();
		assert_eq!(items.len(), 1);
		assert_eq!(items[0]["name"], "Nina's Song");

		// A user with no media gets an empty list
		let r = dispatch(msg("views/all"), &db, "poca").unwrap().unwrap();
		assert_eq!(value_json(&r).as_array().unwrap().len(), 0);
	}

	/// The attic is invisible here — to the listing, the pages and the
	/// quota's arithmetic. Every existing view goes through `DB::get_all`/
	/// `DB::user_stats`, which is what this pins. (Its own door is M2b.)
	#[test]
	fn kept_media_is_invisible_to_views_and_stats() {
		let db = test_db();
		add_media(&db, 1, "Gallery Cat", "john", 1); // size 10
		let kept = add_media(&db, 2, "Attic Box", "john", 2); // size 20
		db.read()
			.unwrap()
			.get(kept)
			.unwrap()
			.write()
			.unwrap()
			.counted = false;

		let r = dispatch(msg("views/all"), &db, "john").unwrap().unwrap();
		let v = value_json(&r);
		let items = v.as_array().unwrap();
		assert_eq!(items.len(), 1);
		assert_eq!(items[0]["name"], "Gallery Cat");

		let r = dispatch(paged_msg(&CursorQuery::default()), &db, "john")
			.unwrap()
			.unwrap();
		let v = value_json(&r);
		let names = v["data"]
			.as_array()
			.unwrap()
			.iter()
			.map(|m| m["name"].as_str().unwrap())
			.collect::<Vec<_>>();
		assert_eq!(names, ["Gallery Cat"]);

		// The quota counts the gallery, not the attic
		let r = dispatch(msg("user"), &db, "john").unwrap().unwrap();
		assert_eq!(value_json(&r)["size"], json!(10));
	}

	#[test]
	fn views_all_paged_applies_limit() {
		let db = test_db();
		for i in 1..=3 {
			add_media(&db, i, &format!("Item {i}"), "john", i);
		}

		let r = dispatch(
			paged_msg(&CursorQuery {
				limit: 2,
				..Default::default()
			}),
			&db,
			"john",
		)
		.unwrap()
		.unwrap();
		let v = value_json(&r);
		assert_eq!(v["data"].as_array().unwrap().len(), 2);
		// The query is echoed back
		assert_eq!(v["query"]["limit"], 2);
	}

	#[test]
	fn views_all_paged_caps_limit_at_max() {
		let db = test_db();
		for i in 1..150 {
			add_media(&db, i, "Item", "john", i);
		}

		let r = dispatch(
			paged_msg(&CursorQuery {
				limit: 500,
				..Default::default()
			}),
			&db,
			"john",
		)
		.unwrap()
		.unwrap();
		let v = value_json(&r);
		assert_eq!(v["data"].as_array().unwrap().len(), MAX_PAGE_LIMIT);
	}

	#[test]
	fn views_all_paged_search_is_case_insensitive() {
		let db = test_db();
		add_media(&db, 1, "Cat Picture", "john", 1);
		add_media(&db, 2, "Dog Photo", "john", 2);
		add_media(&db, 3, "Wildcat", "john", 3);

		let r = dispatch(
			paged_msg(&CursorQuery {
				search: Some("CAT".into()),
				..Default::default()
			}),
			&db,
			"john",
		)
		.unwrap()
		.unwrap();
		let v = value_json(&r);
		let names = v["data"]
			.as_array()
			.unwrap()
			.iter()
			.map(|m| m["name"].as_str().unwrap())
			.collect::<Vec<_>>();
		// 'c' isn't in the proquint alphabet, so no id can accidentally match
		assert_eq!(names, ["Wildcat", "Cat Picture"]);
	}

	#[test]
	fn views_all_paged_search_unions_the_given_ids() {
		let db = test_db();
		add_media(&db, 1, "Cat Picture", "john", 1);
		let dog = add_media(&db, 2, "Dog Photo", "john", 2);
		add_media(&db, 3, "Wildcat", "john", 3);
		let unknown = add_media(&db, 4, "IMG_0004", "john", 4);
		// Someone else's id never joins, whatever the librarian said
		let theirs = add_media(&db, 5, "Cat Nap", "jane", 5);

		let names = |query: CursorQuery| {
			let r = dispatch(paged_msg(&query), &db, "john").unwrap().unwrap();
			value_json(&r)["data"]
				.as_array()
				.unwrap()
				.iter()
				.map(|m| m["name"].as_str().unwrap().to_string())
				.collect::<Vec<_>>()
		};
		// The name hits and the ids together, still newest first
		assert_eq!(
			names(CursorQuery {
				search: Some("cat".into()),
				ids: vec![dog, unknown, theirs],
				..Default::default()
			}),
			["IMG_0004", "Wildcat", "Dog Photo", "Cat Picture"]
		);
		// Ids alone, with nothing searched, change nothing
		assert_eq!(
			names(CursorQuery {
				ids: vec![dog],
				..Default::default()
			})
			.len(),
			4
		);
		// The attic: invisible to a plain search, but a named, owned id
		// answers from either wing — the librarian's hits are attic photos
		// as often as not
		let attic = add_media(&db, 6, "Autumn forest", "john", 6);
		db.write()
			.unwrap()
			.put_on_the_counter(attic, false)
			.unwrap();
		assert_eq!(
			names(CursorQuery {
				search: Some("autumn".into()),
				..Default::default()
			}),
			Vec::<String>::new(),
			"a listing never shows the attic"
		);
		assert_eq!(
			names(CursorQuery {
				search: Some("autumn".into()),
				ids: vec![attic],
				..Default::default()
			}),
			["Autumn forest"]
		);
		assert_eq!(
			names(CursorQuery {
				ids: vec![attic],
				..Default::default()
			})
			.len(),
			4,
			"ids without a search still change nothing"
		);
	}

	#[test]
	fn views_all_paged_kind_facet_filters() {
		let db = test_db();
		let picture = add_media(&db, 1, "Picture", "john", 1);
		let song = add_media(&db, 2, "Song", "john", 2);
		let mystery = add_media(&db, 3, "Mystery", "john", 3);
		let clip = add_media(&db, 4, "Clip", "john", 4);
		// Kind by mime alone (legacy, unprobed)
		edit_meta(&db, picture, |m| m._type = "image/png".into());
		edit_meta(&db, song, |m| m._type = "audio/mpeg".into());
		// The probe is authoritative over a useless mime...
		edit_meta(&db, clip, |m| {
			m._type = "application/octet-stream".into();
			m.probe = Some(Probe {
				kind: SourceKind::Video,
				..Default::default()
			});
		});
		// ...but an empty (failed) probe falls back to the mime
		edit_meta(&db, mystery, |m| m.probe = Some(Probe::default()));

		let names_for = |kind: KindFacet| {
			let r = dispatch(
				paged_msg(&CursorQuery {
					kind: Some(kind),
					..Default::default()
				}),
				&db,
				"john",
			)
			.unwrap()
			.unwrap();
			value_json(&r)["data"]
				.as_array()
				.unwrap()
				.iter()
				.map(|m| m["name"].as_str().unwrap().to_string())
				.collect::<Vec<_>>()
		};

		assert_eq!(names_for(KindFacet::Image), ["Picture"]);
		assert_eq!(names_for(KindFacet::Audio), ["Song"]);
		assert_eq!(names_for(KindFacet::Video), ["Clip"]);
		assert_eq!(names_for(KindFacet::Other), ["Mystery"]);
		assert!(names_for(KindFacet::Document).is_empty());
	}

	#[test]
	fn views_all_paged_sorts_by_size_on_request() {
		let db = test_db();
		let a = add_media(&db, 1, "A", "john", 1);
		let b = add_media(&db, 2, "B", "john", 2);
		let c = add_media(&db, 3, "C", "john", 3);
		// Sizes inverted against creation order, so the two sorts disagree
		edit_meta(&db, a, |m| m.size = 300);
		edit_meta(&db, b, |m| m.size = 200);
		edit_meta(&db, c, |m| m.size = 100);

		let names_for = |query: CursorQuery| {
			let r = dispatch(paged_msg(&query), &db, "john").unwrap().unwrap();
			value_json(&r)["data"]
				.as_array()
				.unwrap()
				.iter()
				.map(|m| m["name"].as_str().unwrap().to_string())
				.collect::<Vec<_>>()
		};

		// Default stays newest-first
		assert_eq!(names_for(CursorQuery::default()), ["C", "B", "A"]);
		assert_eq!(
			names_for(CursorQuery {
				sort: SortType::Size,
				..Default::default()
			}),
			["A", "B", "C"]
		);
		// The cursor pages within the sorted, filtered list
		assert_eq!(
			names_for(CursorQuery {
				sort: SortType::Size,
				cursor: Some(Cursor::After(b)),
				..Default::default()
			}),
			["B", "C"]
		);
	}

	#[test]
	fn views_all_paged_cursor_after_and_before() {
		let db = test_db();
		let a = add_media(&db, 1, "A", "john", 1);
		let b = add_media(&db, 2, "B", "john", 2);
		let c = add_media(&db, 3, "C", "john", 3);
		// Created sort is descending: [C, B, A]

		let data_ids = |query: CursorQuery| {
			let r = dispatch(paged_msg(&query), &db, "john").unwrap().unwrap();
			value_json(&r)["data"]
				.as_array()
				.unwrap()
				.iter()
				.map(|m| m["id"].as_str().unwrap().to_string())
				.collect::<Vec<_>>()
		};

		// After includes the cursor item and walks towards older entries
		assert_eq!(
			data_ids(CursorQuery {
				cursor: Some(Cursor::After(b)),
				..Default::default()
			}),
			[b.to_quint(), a.to_quint()]
		);
		// Before walks towards newer entries
		assert_eq!(
			data_ids(CursorQuery {
				cursor: Some(Cursor::Before(b)),
				..Default::default()
			}),
			[b.to_quint(), c.to_quint()]
		);
	}

	#[test]
	fn views_all_paged_bad_or_missing_value_uses_default() {
		let db = test_db();
		for i in 1..12 {
			add_media(&db, i, "Item", "john", i);
		}
		let default_limit = CursorQuery::default().limit;

		// Unparseable value falls back to the default query
		let m = SocketMessage {
			resource: "views/all/paged".into(),
			value: Some("not json {".into()),
			..Default::default()
		};
		let r = dispatch(m, &db, "john").unwrap().unwrap();
		let v = value_json(&r);
		assert_eq!(v["data"].as_array().unwrap().len(), default_limit);
		assert_eq!(v["query"]["limit"], json!(default_limit));

		// Absent value behaves the same
		let r = dispatch(msg("views/all/paged"), &db, "john")
			.unwrap()
			.unwrap();
		assert_eq!(
			value_json(&r)["data"].as_array().unwrap().len(),
			default_limit
		);
	}

	#[test]
	fn media_by_valid_id_returns_item() {
		let db = test_db();
		let id = add_media(&db, 1, "Portrait", "john", 1);

		let r = dispatch(msg(&format!("media/{id}")), &db, "john")
			.unwrap()
			.unwrap();
		let v = value_json(&r);
		assert_eq!(v["id"], json!(id.to_quint()));
		assert_eq!(v["name"], "Portrait");

		// A well-formed but unknown id replies with null
		let unknown = MediaId::from(999u64);
		let r = dispatch(msg(&format!("media/{unknown}")), &db, "john")
			.unwrap()
			.unwrap();
		assert_eq!(value_json(&r), Value::Null);
	}

	#[test]
	fn media_invalid_id_errors() {
		let db = test_db();
		assert_eq!(
			dispatch(msg("media/garbage-id"), &db, "john"),
			Err("Media request needs a valid id".into())
		);
		// No id at all is the same error
		assert_eq!(
			dispatch(msg("media"), &db, "john"),
			Err("Media request needs a valid id".into())
		);
	}

	#[test]
	fn tasks_replies_with_count() {
		let db = test_db();

		let r = dispatch(msg("tasks"), &db, "john").unwrap().unwrap();
		assert_eq!(value_json(&r), json!(0));

		let _ref =
			VersionReference::from((MediaId::from(1u64), VersionString::from("max=100x100")));
		db.write().unwrap().queue((0, _ref).into());

		let r = dispatch(msg("tasks"), &db, "john").unwrap().unwrap();
		assert_eq!(value_json(&r), json!(1));
	}

	#[test]
	fn user_replies_with_stats() {
		let db = test_db();
		add_media(&db, 1, "A", "john", 1); // size 10
		add_media(&db, 2, "B", "john", 2); // size 20
		add_media(&db, 3, "C", "nina", 3);

		let r = dispatch(msg("user"), &db, "john").unwrap().unwrap();
		assert_eq!(value_json(&r)["size"], json!(30));

		// Stats only cover the requesting user's media
		let r = dispatch(msg("user"), &db, "poca").unwrap().unwrap();
		assert_eq!(value_json(&r)["size"], json!(0));
	}

	/// The chrome's search overlay asks the paged view under its own name,
	/// so the answer lands on its subscription and not the grid's — a
	/// first-class resource, not a tail the server happens to ignore.
	#[test]
	fn the_search_overlays_resource_answers_the_page() {
		let db = test_db();
		add_media(&db, 1, "Cat Picture", "john", 1);
		add_media(&db, 2, "Dog Photo", "john", 2);
		add_media(&db, 3, "Wildcat", "john", 3);

		let m = SocketMessage {
			resource: "views/all/paged/search".into(),
			value: Some(json!({"search": "cat", "limit": 20}).to_string()),
			..Default::default()
		};
		let r = dispatch(m, &db, "john").unwrap().unwrap();
		let v = value_json(&r);
		let names = v["data"]
			.as_array()
			.unwrap()
			.iter()
			.map(|m| m["name"].as_str().unwrap())
			.collect::<Vec<_>>();
		assert_eq!(names, ["Wildcat", "Cat Picture"]);
		assert_eq!(v["query"]["limit"], 20, "the overlay's own page size");
	}

	/// A tail the dispatcher doesn't know is refused, never answered as
	/// if it weren't there: a reply lands on whichever subscription shares
	/// its resource string, so a typo answered is a subscription that
	/// never hears its pings.
	#[test]
	fn a_tail_past_a_known_resource_is_refused() {
		let db = test_db();
		let id = add_media(&db, 1, "Portrait", "john", 1);
		for resource in [
			"views/all/paged/serach".to_string(),
			"views/all/paged/search/again".into(),
			"views/all/pages".into(),
			"tasks/all".into(),
			"user/john".into(),
			format!("media/{id}/meta"),
		] {
			let err = dispatch(msg(&resource), &db, "john").expect_err(&resource);
			assert!(err.contains(&resource), "{resource}: {err}");
		}
	}

	#[test]
	fn unknown_view_errors() {
		let db = test_db();
		let err = dispatch(msg("views/bogus"), &db, "john").unwrap_err();
		assert!(
			err.contains("bogus"),
			"error should mention the view: {err}"
		);
	}

	#[test]
	fn unknown_resource_errors() {
		let db = test_db();
		assert_eq!(
			dispatch(msg("nope"), &db, "john"),
			Err("Resource 'nope' not recognized".into())
		);
	}

	/// The bare `views` resource: the asker's own views, whole — minting
	/// the starter set on first ask (kurji seam 2's socket door).
	#[test]
	fn bare_views_lists_the_askers_views_and_mints_starters() {
		let db = test_db();
		let r = dispatch(msg("views"), &db, "john").unwrap().unwrap();
		let v = value_json(&r);
		let items = v.as_array().unwrap();
		assert_eq!(items.len(), 3, "timeline, added by hand, recent arrivals");
		let names: Vec<&str> = items.iter().map(|v| v["name"].as_str().unwrap()).collect();
		assert!(names.contains(&"timeline"));

		// Someone else's views are theirs alone
		let r = dispatch(msg("views"), &db, "nina").unwrap().unwrap();
		let their_ids: Vec<Value> = value_json(&r)
			.as_array()
			.unwrap()
			.iter()
			.map(|v| v["id"].clone())
			.collect();
		let johns_ids: Vec<Value> = items.iter().map(|v| v["id"].clone()).collect();
		assert!(their_ids.iter().all(|id| !johns_ids.contains(id)));
	}

	/// `views/{id}/paged` — a membership view's own members, paged with
	/// the gallery's own `CursorQuery` shape.
	#[test]
	fn a_view_by_id_pages_its_members() {
		let db = test_db();
		let dropped = add_media(&db, 1, "By Hand", "john", 1);
		let ingested = add_media(&db, 2, "From A Machine", "john", 2);
		db.read()
			.unwrap()
			.get(dropped)
			.unwrap()
			.write()
			.unwrap()
			.arrival = Some(Arrival::dropped("b1"));
		db.read()
			.unwrap()
			.get(ingested)
			.unwrap()
			.write()
			.unwrap()
			.arrival = Some(Arrival::ingested("run1"));
		let view = db.write().unwrap().create_view(
			"john".into(),
			"hand-picked".into(),
			Membership {
				all_of: vec![Filter::Arrival(Arrived::Drop)],
				..Default::default()
			},
			Layout {
				shape: Shape::Flat,
				name: NameScheme::Given,
			},
			Order::default(),
		);

		let r = dispatch(
			msg(&format!("views/{}/paged", view.id.to_quint())),
			&db,
			"john",
		)
		.unwrap()
		.unwrap();
		let v = value_json(&r);
		assert_eq!(v["complete"], true);
		let names: Vec<&str> = v["data"]
			.as_array()
			.unwrap()
			.iter()
			.map(|m| m["name"].as_str().unwrap())
			.collect();
		assert_eq!(names, ["By Hand"]);
	}

	/// **The order is a render; the membership is the answer.** Item 11's
	/// first warning, over the door it actually lands on: two views with
	/// the same question and different orders answer the same records.
	/// And `closest` with nothing to be close to — or with no librarian
	/// to ask — falls back to newest and *says* newest, because a page
	/// that claims an order it didn't apply is a page that lies.
	#[test]
	fn a_views_order_never_moves_its_membership() {
		let db = test_db();
		let dropped = add_media(&db, 1, "By Hand", "john", 1);
		let older = add_media(&db, 2, "Also By Hand", "john", 2);
		add_media(&db, 3, "From A Machine", "john", 3);
		for id in [dropped, older] {
			db.read().unwrap().get(id).unwrap().write().unwrap().arrival =
				Some(Arrival::dropped("b1"));
		}
		let page = |order: Order| {
			let view = db.write().unwrap().create_view(
				"john".into(),
				String::from(order),
				Membership {
					all_of: vec![Filter::Arrival(Arrived::Drop)],
					..Default::default()
				},
				Layout {
					shape: Shape::Flat,
					name: NameScheme::Given,
				},
				order,
			);
			let r = dispatch(
				msg(&format!("views/{}/paged", view.id.to_quint())),
				&db,
				"john",
			)
			.unwrap()
			.unwrap();
			value_json(&r)
		};
		let newest = page(Order::Newest);
		let closest = page(Order::Closest);
		assert_eq!(
			newest["data"], closest["data"],
			"changing the order changes nothing about who is in"
		);
		assert_eq!(newest["order"], "newest");
		assert_eq!(
			closest["order"], "newest",
			"nothing to be close to, so the page says what it actually did"
		);
	}

	/// **Item 5's tree half: a record on a view's page says where it
	/// lives.** `Shape::Tree` was on the wire with nothing to build it
	/// from — a `Media` carries no path, and the only other answer was
	/// `GET /{id}/spots`, one request per record.
	///
	/// The headline the play room found is the assertion that matters:
	/// the same bytes on three machines are **three places, one record**,
	/// so this is a list. And the two scopes hold — an entry someone else
	/// journaled never leaks their folder layout, and `.receipts` is an
	/// ingest's audit trail rather than a place.
	#[test]
	fn a_views_page_says_where_each_record_lives() {
		let db = test_db();
		let travelling = add_blobbed(&db, 1, "a.bin", "john");
		let home = add_blobbed(&db, 2, "b.bin", "john");
		add_blobbed(&db, 3, "c.bin", "john"); // no tree ever names it
		let b3 = |id: MediaId| {
			db.read()
				.unwrap()
				.get(id)
				.unwrap()
				.read()
				.unwrap()
				.meta
				.b3()
				.unwrap()
		};
		// The same bytes on three machines, plus the same record twice on
		// one of them.
		for (machine, dir, name, id, who) in [
			("laptop", "Downloads", "a.bin", travelling, "john"),
			("desktop", "Downloads", "a.bin", travelling, "john"),
			("phone", "Download", "a.bin", travelling, "john"),
			("laptop", "Documents", "copy.bin", travelling, "john"),
			("laptop", "Documents", "b.bin", home, "john"),
			// Nina's own journal of the same blob, and an ingest receipt:
			// neither is a place this asker may see.
			("laptop", "Secrets", "hers.bin", home, "nina"),
			("laptop", ".receipts", "run.json", home, "john"),
		] {
			// The blob first, and out of the way: `b3` takes a read guard,
			// and `RwLock` is not reentrant — reading it inside the write
			// statement below is a deadlock, not a nesting.
			let blob = Some(b3(id));
			let parent = db
				.write()
				.unwrap()
				.tree_mut()
				.ensure_path(crate::db::tree::Tree::root(), ["hosts", machine, dir], who)
				.unwrap();
			db.write()
				.unwrap()
				.tree_mut()
				.upsert(
					parent,
					name,
					crate::db::tree::Stat {
						kind: crate::db::tree::EntryKind::File,
						blob,
						size: 1,
						mtime: 1,
					},
					who,
				)
				.unwrap();
		}

		let view = db.write().unwrap().create_view(
			"john".into(),
			"everything".into(),
			Membership::default(),
			flat_layout(),
			Order::default(),
		);
		let page = |places: bool| {
			let r = dispatch(
				SocketMessage {
					resource: format!("views/{}/paged", view.id.to_quint()),
					value: Some(
						serde_json::to_string(&CursorQuery {
							limit: 50,
							places,
							..Default::default()
						})
						.unwrap(),
					),
					..Default::default()
				},
				&db,
				"john",
			)
			.unwrap()
			.unwrap();
			value_json(&r)
		};

		// Not asking leaves the key out entirely — "you didn't ask" and
		// "nothing named it" are different answers.
		assert!(page(false).get("places").is_none());

		let v = page(true);
		let places = &v["places"];
		assert_eq!(
			places[travelling.to_quint()],
			json!([
				"hosts/desktop/Downloads/a.bin",
				"hosts/laptop/Documents/copy.bin",
				"hosts/laptop/Downloads/a.bin",
				"hosts/phone/Download/a.bin",
			]),
			"three machines' Downloads are one record — four places, smallest first"
		);
		assert_eq!(
			places[home.to_quint()],
			json!(["hosts/laptop/Documents/b.bin"]),
			"nina's journal of the same bytes is hers, and a receipt is not a place"
		);
		assert!(
			places.get("dabab_zajob").is_none() && places.as_object().unwrap().len() == 2,
			"a record no tree names is absent — a loose cell, never an empty lie"
		);
	}

	/// A view id that isn't the asker's own answers the same "not
	/// recognized" refusal an unknown id would — never someone else's data.
	#[test]
	fn a_view_by_id_is_owner_scoped() {
		let db = test_db();
		let view = db.write().unwrap().create_view(
			"john".into(),
			"mine".into(),
			Membership::default(),
			Layout {
				shape: Shape::Flat,
				name: NameScheme::Given,
			},
			Order::default(),
		);
		let err = dispatch(
			msg(&format!("views/{}/paged", view.id.to_quint())),
			&db,
			"mallory",
		)
		.unwrap_err();
		assert!(err.contains("not recognized"), "{err}");
	}

	/// The honesty line, over the socket: a meaning filter with no lanli
	/// configured answers `complete: false` and an empty page, never a
	/// plausible subset (`docs/kurji.md`, "What must not happen").
	#[test]
	fn a_view_needing_a_down_lanli_answers_honestly_incomplete() {
		let db = test_db();
		add_media(&db, 1, "Something", "john", 1);
		let view = db.write().unwrap().create_view(
			"john".into(),
			"wedding".into(),
			Membership {
				all_of: vec![Filter::Label("wedding".into())],
				..Default::default()
			},
			Layout {
				shape: Shape::Flat,
				name: NameScheme::Given,
			},
			Order::default(),
		);
		let r = dispatch(
			msg(&format!("views/{}/paged", view.id.to_quint())),
			&db,
			"john",
		)
		.unwrap()
		.unwrap();
		let v = value_json(&r);
		assert_eq!(v["complete"], false);
		assert_eq!(v["data"].as_array().unwrap().len(), 0);
	}

	/// The seam's gate, in miniature: one view — "wedding" (a meaning
	/// filter, faked absent here since B2's `/resolve` is a sibling seam)
	/// and "research" (a folder by reference) — answers the same members
	/// through the socket door dacru will render from and the REST door
	/// the web builder will render from. Both read `DB::resolve_view`
	/// (`resolve_membership` plus the fence, seam 3) through the exact
	/// same `View` record; this pins that they agree.
	#[tokio::test]
	async fn the_socket_and_the_rest_door_agree_on_one_views_definition() {
		use axum::{
			Json,
			extract::{Path, Query},
			http::HeaderMap,
			response::IntoResponse,
		};

		use crate::db::{
			def::DBData,
			tree::{EntryKind, Stat, Tree},
		};

		let db = test_db();
		let hand = add_media(&db, 1, "By Hand", "john", 1);
		db.read()
			.unwrap()
			.get(hand)
			.unwrap()
			.write()
			.unwrap()
			.arrival = Some(Arrival::dropped("b1"));
		// A real content hash, unlike `add_media`'s default meta, so the
		// tree can name it by blob and `by_hash` can find it back.
		let filed = db
			.write()
			.unwrap()
			.add(
				Media {
					id: 2u64.into(),
					name: "Filed Away".into(),
					meta: FileMeta::from(&vec![2u8]),
					..Default::default()
				},
				"john".into(),
			)
			.read()
			.unwrap()
			.id;
		let filed_hash = db
			.read()
			.unwrap()
			.get(filed)
			.unwrap()
			.read()
			.unwrap()
			.meta
			.b3()
			.unwrap();
		{
			let mut db = db.write().unwrap();
			let dir = db
				.tree_mut()
				.ensure_path(Tree::root(), ["hosts", "laptop", "research"], "john")
				.unwrap();
			db.tree_mut()
				.upsert(
					dir,
					"paper.pdf",
					Stat {
						kind: EntryKind::File,
						blob: Some(filed_hash),
						size: 1,
						mtime: 1,
					},
					"john",
				)
				.unwrap();
		}

		// A REST create through the exact web-builder door — built off the
		// wire shape (`ViewCreate`'s fields are private, like `media_post`'s
		// own body structs), so this also pins the JSON the builder sends.
		let body: crate::views::ViewCreate = serde_json::from_value(json!({
			"name": "research",
			"membership": {"folders": ["hosts/laptop/research"]},
			"layout": {"shape": "flat", "name": "given"}
		}))
		.unwrap();
		let created = crate::views::views_post(
			Extension(db.clone()),
			Extension(auth::UserClaims {
				user: "john".into(),
				..Default::default()
			}),
			Json(body),
		)
		.await
		.map(IntoResponse::into_response)
		.unwrap();
		let created: Value = {
			let bytes = axum::body::to_bytes(created.into_body(), usize::MAX)
				.await
				.unwrap();
			serde_json::from_slice(&bytes).unwrap()
		};
		let id: ViewId = created["id"].as_str().unwrap().parse().unwrap();

		// The REST door's own read: one view + its resolved count
		let rest_answer = crate::views::views_get(
			Path(id),
			Extension(db.clone()),
			Extension(auth::UserClaims {
				user: "john".into(),
				..Default::default()
			}),
			HeaderMap::new(),
			Query(crate::views::ViewGetQuery::default()),
		)
		.await
		.map(IntoResponse::into_response)
		.unwrap();
		let rest_answer: Value = {
			let bytes = axum::body::to_bytes(rest_answer.into_body(), usize::MAX)
				.await
				.unwrap();
			serde_json::from_slice(&bytes).unwrap()
		};
		assert_eq!(rest_answer["count"], json!(1));

		// The socket door's own read: the same view's members, paged
		let socket_answer =
			dispatch(msg(&format!("views/{}/paged", id.to_quint())), &db, "john")
				.unwrap()
				.unwrap();
		let socket_answer = value_json(&socket_answer);
		let socket_names: Vec<&str> = socket_answer["data"]
			.as_array()
			.unwrap()
			.iter()
			.map(|m| m["name"].as_str().unwrap())
			.collect();
		assert_eq!(
			socket_names,
			["Filed Away"],
			"the folder-by-reference view, from the socket door"
		);
		// One definition, both surfaces: the REST count and the socket
		// page agree on exactly who's in "research" — never "By Hand",
		// which the folder never held
		assert_eq!(
			socket_names.len(),
			rest_answer["count"].as_u64().unwrap() as usize
		);
		let _ = DBData::from(&*db.read().unwrap()); // touches nothing; keeps the import honest
	}
}
