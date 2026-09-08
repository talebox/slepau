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
	},
	serve::socket_opts,
};

/// Don't let clients ask for unbounded pages
const MAX_PAGE_LIMIT: usize = 100;

pub async fn websocket_handler(
	ws: WebSocketUpgrade,
	Extension(user): Extension<UserClaims>,
	Extension(db): Extension<LockedAtomic<DB>>,
	Extension(tx_resource): Extension<ResourceSender>,
	Extension(rx_shutdown): Extension<watch::Receiver<()>>,
	ConnectInfo(address): ConnectInfo<SocketAddr>,
) -> Response {
	let opts = socket_opts(&user);
	let dispatch_user = user.user.clone();
	upgrade_socket(
		ws,
		user.user,
		address,
		tx_resource,
		rx_shutdown,
		opts,
		move |m, _ctx| dispatch(m, &db, &dispatch_user),
	)
}

/// Resource dispatch: turns a request into a reply, or an error reason
fn dispatch(
	m: SocketMessage,
	db: &LockedAtomic<DB>,
	user: &str,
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

		if piece == Some("all") {
			piece = res.pop_front();
			if piece == Some("paged") {
				// The chrome's search overlay asks under its own name,
				// `views/all/paged/search` — the same page, a distinct
				// resource string, so its twenty hits land on its
				// subscription and not the grid's
				// (`web/apps/media/store.js`, `search`)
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
		return Err(format!("View '{piece:?}' not recognized"));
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
		Media,
		meta::FileMeta,
		probe::{Probe, SourceKind},
		version::{VersionReference, VersionString},
		view::KindFacet,
	};

	/// An in-memory DB (`DB::default` touches no disk)
	fn test_db() -> LockedAtomic<DB> { Arc::new(RwLock::new(DB::default())) }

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
}
