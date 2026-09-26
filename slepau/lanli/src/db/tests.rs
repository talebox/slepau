use std::sync::Arc;

use smuni::rules::DateSource;

use super::{DBData, *};

fn row(kind: &str, date: u64, name: &str, media: &str, owner: &str) -> Facts {
	Facts {
		kind: kind.into(),
		date,
		// A dated row carries a real source — an mtime dates nothing,
		// so a Default (Mtime) row would file under no by-date at all
		source: DateSource::Name,
		name: name.into(),
		media: media.into(),
		size: 10,
		mtime: date * 1_000_000_000,
		owners: [owner.to_string()].into(),
		..Default::default()
	}
}

const JULY4: u64 = 1_562_198_400; // 2019-07-04
const JUNE13: u64 = 1_623_542_400; // 2021-06-13

fn seeded() -> DB {
	let mut db = DB::default();
	let mut new = BTreeMap::new();
	new.insert(b3("aa"), row("image", JULY4, "lake.jpg", "id_a", "anna"));
	new.insert(b3("bb"), row("image", JULY4, "lake.jpg", "id_b", "anna"));
	new.insert(b3("cc"), row("text", JUNE13, "notes.txt", "id_c", "anna"));
	new.insert(b3("dd"), row("image", JUNE13, "cat.png", "id_d", "bob"));
	db.replace_facts(new);
	db
}

#[test]
fn same_hash_in_twice_is_one_judgment() {
	let mut db = DB::default();
	let mut new = BTreeMap::new();
	// The same content judged from two machines' sweeps is one row
	new.insert(b3("aa"), row("image", JULY4, "lake.jpg", "id_a", "anna"));
	assert_eq!(db.replace_facts(new.clone()), 1);
	assert_eq!(db.replace_facts(new.clone()), 0, "unchanged writes nothing");
	assert_eq!(db.facts_len(), 1);
	// A healed name is one changed row, not a second judgment
	new.get_mut(&b3("aa")).unwrap().name = "lake (1).jpg".into();
	assert_eq!(db.replace_facts(new), 1);
	assert_eq!(db.facts_len(), 1);
}

#[test]
fn facets_serve_the_docs_shapes_scoped_to_the_asker() {
	let db = seeded();
	// The root: every facet, counted for the asker
	assert_eq!(
		db.facets("anna"),
		serde_json::json!([
			{ "facet": "date", "count": 3 },
			{ "facet": "kind", "count": 3 },
		])
	);
	// Years, then months, then leaves
	let years = db.facet("anna", "date").unwrap();
	assert_eq!(
		years["dirs"],
		serde_json::json!([
			{ "name": "2019", "count": 2 },
			{ "name": "2021", "count": 1 },
		])
	);
	let months = db.facet("anna", "date/2019").unwrap();
	assert_eq!(
		months["dirs"],
		serde_json::json!([{ "name": "07", "count": 2 }])
	);
	// Kind mirrors the same shape
	let kinds = db.facet("anna", "kind").unwrap();
	assert_eq!(
		kinds["dirs"],
		serde_json::json!([
			{ "name": "image", "count": 2 },
			{ "name": "text", "count": 1 },
		])
	);
	// Scoping is per-asker: bob sees his cat and nothing of anna's
	let bob = db.facet("bob", "date").unwrap();
	assert_eq!(
		bob["dirs"],
		serde_json::json!([{ "name": "2021", "count": 1 }])
	);
	let empty = db.facet("nadie", "date").unwrap();
	assert_eq!(empty["dirs"], serde_json::json!([]));
	// Nonsense is a refusal, not an empty answer
	assert!(db.facet("anna", "topic").is_err());
	assert!(db.facet("anna", "date/1999/01").is_err());
}

#[test]
fn leaves_are_contents_and_clashes_wear_the_quint_suffix() {
	let db = seeded();
	let july = db.facet("anna", "date/2019/07").unwrap();
	let names: Vec<&str> = july["files"]
		.as_array()
		.unwrap()
		.iter()
		.map(|f| f["name"].as_str().unwrap())
		.collect();
	// Two different contents named lake.jpg: the hash-smallest keeps
	// the clean name, the other wears its quint before the extension
	assert_eq!(names.len(), 2);
	assert_eq!(names[0], "lake.jpg");
	let suffixed = quint_suffixed("lake.jpg", &b3("bb"));
	assert_eq!(names[1], suffixed);
	assert!(suffixed.starts_with("lake_") && suffixed.ends_with(".jpg"));
	// Leaves carry the route to the bytes: b3 + media id
	let leaf = &july["files"][0];
	assert_eq!(leaf["b3"], serde_json::json!(b3("aa")));
	assert_eq!(leaf["media"], "id_a");
}

#[test]
fn regeneration_is_idempotent_savefile_or_not() {
	let db = seeded();
	// Through the savefile: identical facets
	let json = serde_json::to_string(&db).unwrap();
	let loaded: DB = serde_json::from_str(&json).unwrap();
	for path in ["date", "date/2019/07", "kind", "kind/image"] {
		assert_eq!(
			db.facet("anna", path).unwrap(),
			loaded.facet("anna", path).unwrap(),
			"{path}"
		);
	}
	// Dropping the savefile is a re-sweep: the same derivation into an
	// empty DB answers the same views (regenerability, L0's gate)
	let mut fresh = DB::default();
	let mut new = BTreeMap::new();
	new.insert(b3("aa"), row("image", JULY4, "lake.jpg", "id_a", "anna"));
	new.insert(b3("bb"), row("image", JULY4, "lake.jpg", "id_b", "anna"));
	new.insert(b3("cc"), row("text", JUNE13, "notes.txt", "id_c", "anna"));
	new.insert(b3("dd"), row("image", JUNE13, "cat.png", "id_d", "bob"));
	fresh.replace_facts(new);
	assert_eq!(
		db.facet("anna", "date/2019/07").unwrap(),
		fresh.facet("anna", "date/2019/07").unwrap()
	);
}

#[test]
fn the_quint_suffix_is_stable_and_extension_aware() {
	let one = b3("aa");
	assert_eq!(quint_of(&one), quint_of(&one));
	assert_ne!(quint_of(&one), quint_of(&b3("bb")));
	assert!(quint_suffixed("noext", &one).starts_with("noext_"));
	let s = quint_suffixed(".hidden", &one);
	assert!(s.starts_with(".hidden_"), "{s}: a dotfile has no extension");
}

// ── seam 8: near-dup folding ─────────────────────────────────────────

fn photo(name: &str, media: &str, owner: &str) -> Facts {
	Facts {
		kind: "image".into(),
		date: JULY4,
		source: DateSource::Name,
		name: name.into(),
		media: media.into(),
		size: 10,
		owners: [owner.to_string()].into(),
		..Default::default()
	}
}

/// Records a look with one caption under the current key — what the
/// lender in the borrow tests is wearing.
fn looked_at(db: &mut DB, b3: &B3, text: &str) {
	db.remember(
		crate::look::input_hash(b3),
		crate::look::judgment_of(
			"m",
			&crate::look::Look {
				caption: text.into(),
				..Default::default()
			},
			0,
			1,
		),
	);
}

/// A photo carrying a raster hash — what the near-dup budget measures.
/// The same value twice is one exact hash (a locked-off burst); bits
/// apart, a retake still inside `HAMMING_BITS`.
fn raster(mut f: Facts, phash: u64) -> Facts {
	f.phash = Some(phash);
	f
}

/// **Seam 8's gate, both halves.** A burst of twelve near-identical
/// shots is one row on the timeline — the budget saving — and every
/// one of the twelve still answers on its own hash: folding is a
/// render, `facts` never loses a row.
#[test]
fn a_burst_of_twelve_is_one_row_on_the_timeline_and_all_twelve_still_answer() {
	let mut db = DB::default();
	let mut new = BTreeMap::new();
	for i in 0..12 {
		let b3 = b3(&format!("{i:02}"));
		new.insert(
			b3.clone(),
			raster(
				photo(&format!("IMG_{i:04}.jpg"), &format!("id_{i}"), "anna"),
				0,
			),
		);
	}
	db.replace_facts(new);
	let members: BTreeSet<B3> = (0..12).map(|i| b3(&format!("{i:02}"))).collect();
	assert!(db.set_clusters(vec![members.clone()]));

	// One row on the timeline…
	let july = db.facet("anna", "date/2019/07").unwrap();
	assert_eq!(july["files"].as_array().unwrap().len(), 1, "{july}");
	let leaf = &july["files"][0];
	assert_eq!(leaf["dup_count"], 12);

	// …but by-kind still lists every unique content, and every one of
	// the twelve still answers `about()` on its own hash — folding
	// never hides
	let kind = db.facet("anna", "kind/image").unwrap();
	assert_eq!(kind["files"].as_array().unwrap().len(), 12, "{kind}");
	for b3 in &members {
		assert!(db.get(b3).is_some(), "{b3}: still a row in facts");
	}
}

/// `docs/lanli.md`, seam 8: **"folding is a render, never a hiding"**.
/// A member only folds into a row that stands *in its own place* — the
/// same `date/…` cell, under a representative its owner can actually
/// see. Two cameras both emit `IMG_1234.jpg`; the stem rung used to
/// union the two people's photos into one cluster, and the
/// hash-smaller one then took the other's photo off their timeline
/// with no row left to find it by.
#[test]
fn a_fold_never_takes_a_photo_off_its_own_owners_timeline() {
	let mut db = DB::default();
	let mut new = BTreeMap::new();
	let (hers, his) = (b3("aa"), b3("bb"));
	new.insert(hers.clone(), photo("IMG_1234.jpg", "id_a", "anna"));
	new.insert(his.clone(), photo("IMG_1234.jpg", "id_b", "bob"));
	db.replace_facts(new);
	assert!(db.set_clusters(vec![[hers, his].into()]));

	for (owner, media) in [("anna", "id_a"), ("bob", "id_b")] {
		let july = db.facet(owner, "date/2019/07").unwrap();
		assert_eq!(
			july["files"].as_array().unwrap().len(),
			1,
			"{owner} kept their own July: {july}"
		);
		assert_eq!(july["files"][0]["media"], media, "{owner}");
	}
}

/// Two different `IMG_1234.jpg` a month apart are one cluster by name
/// alone — and each month keeps its own row. A fold is one row where
/// twelve stood, never one month emptied to fill another.
#[test]
fn a_fold_never_empties_one_month_to_fill_another() {
	let mut db = DB::default();
	let mut new = BTreeMap::new();
	let (july, august) = (b3("aa"), b3("bb"));
	new.insert(july.clone(), photo("IMG_1234.jpg", "id_a", "anna"));
	let mut later = photo("IMG_1234.jpg", "id_b", "anna");
	later.date = JULY4 + 40 * 24 * 3600;
	new.insert(august.clone(), later);
	db.replace_facts(new);
	assert!(db.set_clusters(vec![[july, august].into()]));

	for key in ["date/2019/07", "date/2019/08"] {
		let cell = db.facet("anna", key).unwrap();
		assert_eq!(cell["files"].as_array().unwrap().len(), 1, "{key}: {cell}");
	}
}

/// An mtime dates nothing (`keys_of`), so a representative dated only
/// by one sits in no `date/…` cell at all — folding into it would be
/// folding into nothing, and the whole cluster would leave the
/// timeline together.
#[test]
fn an_undated_representative_never_takes_its_cluster_off_the_timeline() {
	let mut db = DB::default();
	let mut new = BTreeMap::new();
	let (rep, dated) = (b3("aa"), b3("bb"));
	let mut undated = photo("IMG_1234.jpg", "id_a", "anna");
	undated.source = DateSource::Mtime;
	new.insert(rep.clone(), undated);
	new.insert(dated.clone(), photo("IMG_1234.jpg", "id_b", "anna"));
	db.replace_facts(new);
	assert!(db.set_clusters(vec![[rep, dated].into()]));

	let july = db.facet("anna", "date/2019/07").unwrap();
	assert_eq!(july["files"].as_array().unwrap().len(), 1, "{july}");
	assert_eq!(july["files"][0]["media"], "id_b");
}

/// A cluster of one member (nothing near it after all) folds nothing —
/// the fold only applies once there is company to fold into.
#[test]
fn a_cluster_of_one_folds_nothing() {
	let mut db = DB::default();
	let mut new = BTreeMap::new();
	new.insert(b3("aa"), photo("a.jpg", "id_a", "anna"));
	db.replace_facts(new);
	let solo: BTreeSet<B3> = [b3("aa")].into();
	db.set_clusters(vec![solo]);
	let july = db.facet("anna", "date/2019/07").unwrap();
	assert_eq!(july["files"].as_array().unwrap().len(), 1);
	assert!(july["files"][0].get("dup_count").is_none());
}

/// A photo with no look of its own borrows its cluster representative's
/// caption — the look pass never has to spend a call on it, and the
/// candidate queue agrees there is nothing left to ask for.
#[test]
fn a_near_dup_borrows_its_representatives_look_and_never_queues_for_its_own() {
	let mut db = DB::default();
	let mut new = BTreeMap::new();
	let (rep, other) = (b3("aa"), b3("bb"));
	new.insert(rep.clone(), raster(photo("a.jpg", "id_a", "anna"), 0));
	new.insert(other.clone(), raster(photo("b.jpg", "id_b", "anna"), 0b111));
	db.replace_facts(new);
	let cluster: BTreeSet<B3> = [rep.clone(), other.clone()].into();
	db.set_clusters(vec![cluster]);

	// Nobody has a look yet: both still queue
	let queue = db.look_candidates();
	assert!(queue.contains(&rep) && queue.contains(&other));
	assert!(db.look_of("image", &other).is_none());

	// The representative gets looked at…
	db.remember(
		crate::look::input_hash(&rep),
		crate::look::judgment_of(
			"m",
			&crate::look::Look {
				caption: "a lake".into(),
				..Default::default()
			},
			0,
			1,
		),
	);

	// …and the other member's look is answered for free, and never
	// queued again — the budget saving the seam exists for
	assert_eq!(db.look_of("image", &other).unwrap().caption, "a lake");
	let queue = db.look_candidates();
	assert!(!queue.contains(&other), "{queue:?}");
	assert!(
		!queue.contains(&rep),
		"the representative has its own look now too"
	);
}

/// A document's head and a track's transcript are two questions, even
/// about one hash: the kind is part of the read's key, so the first
/// answer cannot stand for the other question when a record's kind flips
/// (a rename, a probe arriving) or two boxes classify one hash
/// differently.
#[test]
fn a_read_of_one_kind_does_not_answer_for_the_other() {
	let mut db = DB::default();
	let b3 = b3("aa");
	db.remember(
		crate::look::key_of("text", &b3),
		crate::look::judgment_of(
			"m",
			&crate::look::Look {
				caption: "a letter".into(),
				..Default::default()
			},
			0,
			1,
		),
	);
	assert_eq!(db.look_of("text", &b3).unwrap().caption, "a letter");
	assert!(
		db.look_of("audio", &b3).is_none(),
		"a document's caption is not a song's transcript"
	);
}

/// **D3's gate.** A caption is lent *downhill* only — from a
/// representative whose owners cover the member's. A cut is
/// owner-closed but not owner-*equal*: anna's cut can hold a photo only
/// she owns beside one she shares with bob, and the smaller hash
/// decides which of the two lends. Lent uphill, bob reads a sentence
/// written about a picture nobody ever showed him, under a thumbnail he
/// owns — and it ranks his searches too.
///
/// Owner closure (`smuni::clusters`) already stopped two strangers'
/// photos from sharing a cut at all; this is the direction it leaves
/// open, and the one that still bites.
#[test]
fn a_housemates_caption_never_surfaces_on_a_photo_they_cant_see() {
	// Uphill: the representative is anna's alone, the member is hers
	// *and* bob's
	let mut db = DB::default();
	let (rep, shared) = (b3("aa"), b3("bb"));
	let mut new = BTreeMap::new();
	new.insert(rep.clone(), raster(photo("a.jpg", "id_a", "anna"), 0));
	let mut both = photo("b.jpg", "id_b", "anna");
	both.owners.insert("bob".into());
	new.insert(shared.clone(), raster(both, 0b1111));
	db.replace_facts(new);
	assert!(db.set_clusters(vec![[rep.clone(), shared.clone()].into()]));
	looked_at(&mut db, &rep, "a lake");

	assert!(
		db.look_of("image", &shared).is_none(),
		"bob would be reading a photo of hers"
	);
	// …and it is not left captionless for it: a refused loan puts the
	// member back in the queue to pay for a look of its own
	assert!(db.look_candidates().contains(&shared), "so it asks for one");

	// Downhill: the representative is the shared shot, the member hers
	let mut db = DB::default();
	let (rep, hers) = (b3("aa"), b3("bb"));
	let mut new = BTreeMap::new();
	let mut both = photo("a.jpg", "id_a", "anna");
	both.owners.insert("bob".into());
	new.insert(rep.clone(), raster(both, 0));
	new.insert(hers.clone(), raster(photo("b.jpg", "id_b", "anna"), 0b1111));
	db.replace_facts(new);
	assert!(db.set_clusters(vec![[rep.clone(), hers.clone()].into()]));
	looked_at(&mut db, &rep, "a lake");

	assert_eq!(
		db.look_of("image", &hers).unwrap().caption,
		"a lake",
		"everyone who owns hers owns the one it borrows from"
	);
	assert!(!db.look_candidates().contains(&hers), "so it never queues");
}

/// **The loan is direct.** A cut is the transitive closure of
/// near-dups, not a burst: A~B and B~C each sit inside
/// `HAMMING_BITS`, and A~C sits at twice that, well outside it. A
/// lends to B; C resembles neither A nor anything else in the cut, so
/// it borrows nothing and goes back in the queue to pay for its own
/// look — the 2026-09-25 wall photo's fix in miniature (`docs/lanli.md`,
/// seam 8).
#[test]
fn a_chained_cut_lends_no_further_than_its_own_budget() {
	let mut db = DB::default();
	let (a, b, c) = (b3("11"), b3("22"), b3("33"));
	let mut new = BTreeMap::new();
	// 0, ten bits, twenty bits: A~B = B~C = 10, A~C = 20
	new.insert(a.clone(), raster(photo("a.jpg", "id_a", "anna"), 0));
	new.insert(b.clone(), raster(photo("b.jpg", "id_b", "anna"), 0x3ff));
	new.insert(c.clone(), raster(photo("c.jpg", "id_c", "anna"), 0xfffff));
	db.replace_facts(new);
	assert!(db.set_clusters(vec![[a.clone(), b.clone(), c.clone()].into()]));
	looked_at(&mut db, &a, "a wall");

	// B is the representative's near-dup and borrows its caption…
	assert_eq!(db.look_of("image", &b).unwrap().caption, "a wall");
	assert!(!db.look_candidates().contains(&b), "so it never queues");

	// …C is ten bits past B and twenty past the lender, and the
	// chain must not reach it
	assert!(db.look_of("image", &c).is_none(), "a chain is not a lens");
	assert!(
		!db.borrows_a_look(&c),
		"so the queue keeps asking for its own look"
	);
	let queue = db.look_candidates();
	assert!(queue.contains(&c), "{queue:?}");
}

/// Between two cuts that both offer a lender, the nearer one wins. The
/// cut whose name sorts first is the *far* one on purpose: first-wins
/// (`find_map`) would wear "a far picture", and the member would get
/// whichever answer a map handed over first rather than the one about
/// the picture it most resembles.
#[test]
fn the_nearest_lender_wins() {
	let mut db = DB::default();
	let (far, near, x) = (b3("11"), b3("22"), b3("33"));
	let mut new = BTreeMap::new();
	new.insert(far.clone(), raster(photo("aaa.jpg", "id_a", "anna"), 0x3ff));
	new.insert(
		near.clone(),
		raster(photo("zzz.jpg", "id_b", "anna"), 0b111),
	);
	new.insert(x.clone(), raster(photo("x.jpg", "id_x", "anna"), 0));
	db.replace_facts(new);
	assert!(db.set_clusters(vec![
		[far.clone(), x.clone()].into(),
		[near.clone(), x.clone()].into(),
	]));
	looked_at(&mut db, &far, "a far picture");
	looked_at(&mut db, &near, "a near picture");

	assert_eq!(db.look_of("image", &x).unwrap().caption, "a near picture");
}

/// A member with no `phash` has nothing the near-dup budget can measure
/// against — it borrows nothing, whichever side of the pair lacks the
/// raster — and it too goes back in the queue.
#[test]
fn a_member_with_no_phash_borrows_nothing() {
	// The borrower has no raster of its own
	let mut db = DB::default();
	let (lender, x) = (b3("11"), b3("22"));
	let mut new = BTreeMap::new();
	new.insert(lender.clone(), raster(photo("a.jpg", "id_a", "anna"), 0));
	new.insert(x.clone(), photo("b.jpg", "id_b", "anna"));
	db.replace_facts(new);
	assert!(db.set_clusters(vec![[lender.clone(), x.clone()].into()]));
	looked_at(&mut db, &lender, "a lake");
	assert!(db.look_of("image", &x).is_none());
	assert!(!db.borrows_a_look(&x));
	assert!(db.look_candidates().contains(&x));

	// The lender has none to measure the borrower against
	let mut db = DB::default();
	let mut new = BTreeMap::new();
	new.insert(lender.clone(), photo("a.jpg", "id_a", "anna"));
	new.insert(x.clone(), raster(photo("b.jpg", "id_b", "anna"), 0));
	db.replace_facts(new);
	assert!(db.set_clusters(vec![[lender.clone(), x.clone()].into()]));
	looked_at(&mut db, &lender, "a lake");
	assert!(db.look_of("image", &x).is_none());
	assert!(!db.borrows_a_look(&x));
	assert!(db.look_candidates().contains(&x));
}

/// **S1's gate.** `dup_count` is exactly what the asker's own
/// `dups/<cluster>/` listing holds — the same number, out of the same
/// cut. A component cuts into one owner-closed group per owner, and the
/// leaf used to carry the household-wide count under whichever cut
/// sorted first: anna learned how many copies bob keeps, read a fragment
/// of his file name in the cluster key, and then got a different number
/// when she opened it.
#[test]
fn a_dup_count_is_exactly_what_the_askers_own_listing_holds() {
	let mut db = DB::default();
	let mut new = BTreeMap::new();
	let shared = b3("55");
	let hers: Vec<B3> = ["11", "33"].iter().map(|s| b3(&s)).collect();
	let his: Vec<B3> = ["22", "44"].iter().map(|s| b3(&s)).collect();
	let mut both = photo("shared.jpg", "id_s", "anna");
	both.owners.insert("bob".into());
	new.insert(shared.clone(), both);
	for (i, b3) in hers.iter().enumerate() {
		new.insert(b3.clone(), photo("lake.jpg", &format!("id_h{i}"), "anna"));
	}
	for (i, b3) in his.iter().enumerate() {
		new.insert(b3.clone(), photo("ledger.jpg", &format!("id_b{i}"), "bob"));
	}
	db.replace_facts(new);
	// One component, two owner-closed cuts, overlapping on the shot they
	// share — what `smuni::clusters` hands over for a shared album
	let anna: BTreeSet<B3> = hers.iter().chain([&shared]).cloned().collect();
	let bob: BTreeSet<B3> = his.iter().chain([&shared]).cloned().collect();
	assert!(db.set_clusters(vec![anna.clone(), bob.clone()]));

	for (user, mine, stem, theirs) in [
		("anna", &anna, "lake", "ledger"),
		("bob", &bob, "ledger", "lake"),
	] {
		let july = db.facet(user, "date/2019/07").unwrap();
		for leaf in july["files"].as_array().unwrap() {
			assert_eq!(leaf["dup_count"], mine.len(), "{user}: {leaf}");
			// Named off a file they own themselves, never off a fragment
			// of a housemate's
			let cluster = leaf["dup_cluster"].as_str().unwrap();
			assert!(
				cluster.starts_with(&format!("{stem}_")),
				"{user}: {cluster}"
			);
			assert!(!cluster.contains(theirs), "{user}: {cluster}");
			// …and the listing it points at answers with exactly that
			// many, every one of them theirs
			let listing = db.facet(user, &format!("dups/{cluster}")).unwrap();
			let files = listing["files"].as_array().unwrap();
			assert_eq!(
				files.len(),
				mine.len(),
				"{user}: the count and the listing are one answer"
			);
			for f in files {
				let b3: B3 = f["b3"].as_str().unwrap().parse().unwrap();
				assert!(db.get(&b3).unwrap().owners.contains(user), "{user}: {b3}");
			}
		}
	}
}

/// The clean cut's floor, pinned from this build's own output
/// (`docs/timeline.md`, "the clean-install rule"): the record this
/// build writes is what later code may only add fields to, so one
/// field off a row still reads, that field at its default and its
/// siblings whole.
#[test]
fn a_facts_row_missing_one_field_still_reads() {
	let db = seeded();
	let a = b3("aa");
	let mut json = serde_json::to_value(&db).unwrap();
	let facts = json["facts"].as_object_mut().unwrap();
	let row = facts
		.get_mut(&a.hex().to_string())
		.unwrap()
		.as_object_mut()
		.unwrap();
	assert_eq!(row.remove("media"), Some(serde_json::json!("id_a")));

	let loaded: DB = serde_json::from_value(json).unwrap();
	let f = loaded.get(&a).unwrap();
	assert_eq!(f.media, "", "a missing field is its default");
	assert_eq!(f.kind, "image");
	assert_eq!(f.name, "lake.jpg");
	assert_eq!(f.size, 10);
	assert!(f.owners.contains("anna"));
	assert_eq!(
		loaded.facts_len(),
		db.facts_len(),
		"its siblings ride whole"
	);
}

// ── D1: the dup index ────────────────────────────────────────────────

/// What `dup_of` was before the index: a scan for the first cluster key
/// whose members hold `b3`. The map has to answer exactly this, or the
/// look's borrowing and the leaf's `dup_cluster` quietly changed hands.
fn scanned_dup_of<'a>(db: &'a DB, b3: &B3) -> Option<(&'a str, &'a BTreeSet<B3>)> {
	db.clusters
		.iter()
		.find(|(_, members)| members.contains(b3))
		.map(|(name, members)| (name.as_str(), members))
}

/// **D1's gate.** The index answers what the linear scan answered, on
/// every member of a corpus whose clusters *overlap* — which is the
/// shape D2's owner closure made possible and the old scan never met:
/// anna's cut and bob's cut of one component share their co-owned photo.
#[test]
fn the_dup_index_answers_exactly_what_the_old_scan_answered() {
	let mut db = DB::default();
	let mut new = BTreeMap::new();
	let (shared, hers, his) = (b3("11"), b3("22"), b3("33"));
	let alone = b3("44");
	let mut both = photo("IMG_0001.jpg", "id_s", "anna");
	both.owners.insert("bob".into());
	new.insert(shared.clone(), both);
	new.insert(hers.clone(), photo("IMG_0002.jpg", "id_h", "anna"));
	new.insert(his.clone(), photo("IMG_0003.jpg", "id_b", "bob"));
	new.insert(alone.clone(), photo("solo.jpg", "id_x", "anna"));
	db.replace_facts(new);
	// One component, two owner-closed cuts, overlapping on the co-owned
	// shot — exactly what `smuni::clusters` hands over now
	assert!(db.set_clusters(vec![
		[shared.clone(), hers.clone()].into(),
		[shared.clone(), his.clone()].into(),
	]));

	for b3 in [&shared, &hers, &his, &alone] {
		assert_eq!(
			db.dup_of(b3).map(|(n, m)| (n.to_string(), m.clone())),
			scanned_dup_of(&db, b3).map(|(n, m)| (n.to_string(), m.clone())),
			"{b3}"
		);
	}
	// The co-owned shot really does sit in both cuts — otherwise the
	// equivalence above proved nothing about the shape that changed
	assert_eq!(db.dups_of(&shared).count(), 2);
	assert_eq!(db.dups_of(&hers).count(), 1);
	assert_eq!(db.dups_of(&alone).count(), 0);
	// And `dup_of` is the first of them, by cluster key
	let first = db.dups_of(&shared).next().unwrap().0.to_string();
	assert_eq!(db.dup_of(&shared).unwrap().0, first);
}

/// A name collision must never drop a group. Two owner-closed cuts of
/// one component can share their hash-smallest member — same stem, same
/// quint, same name — and the map they go into would keep only the last.
/// Both survive, under names a second machine derives identically.
#[test]
fn two_cuts_sharing_a_first_member_both_survive_with_distinct_names() {
	let mut db = DB::default();
	let mut new = BTreeMap::new();
	let (shared, hers, his) = (b3("11"), b3("22"), b3("33"));
	let mut both = photo("IMG_0001.jpg", "id_s", "anna");
	both.owners.insert("bob".into());
	new.insert(shared.clone(), both);
	new.insert(hers.clone(), photo("IMG_0002.jpg", "id_h", "anna"));
	new.insert(his.clone(), photo("IMG_0003.jpg", "id_b", "bob"));
	db.replace_facts(new.clone());
	let cuts = vec![
		BTreeSet::from([shared.clone(), hers.clone()]),
		BTreeSet::from([shared.clone(), his.clone()]),
	];
	assert!(db.set_clusters(cuts.clone()));

	// Both cuts are there, under two names…
	assert_eq!(db.clusters.len(), 2, "{:?}", db.clusters.keys());
	let names: Vec<&str> = db.clusters.keys().map(String::as_str).collect();
	assert_ne!(names[0], names[1]);
	for name in &names {
		assert!(name.starts_with("img_"), "{name}: the stem is still the UX");
	}
	// …each listing its own members, whole
	let mut sets: Vec<&BTreeSet<B3>> = db.clusters.values().collect();
	sets.sort();
	let mut want: Vec<&BTreeSet<B3>> = cuts.iter().collect();
	want.sort();
	assert_eq!(sets, want);

	// And the names are the corpus's, not the machine's: the same cuts
	// into a fresh DB name the same clusters
	let mut fresh = DB::default();
	fresh.replace_facts(new);
	fresh.set_clusters(cuts.into_iter().rev().collect());
	assert_eq!(
		db.clusters.keys().collect::<Vec<_>>(),
		fresh.clusters.keys().collect::<Vec<_>>(),
		"naming must not depend on the order the ladder handed the cuts over"
	);
}

// ── P4: one rebuild where the pass tail took two ─────────────────────

fn scores(name: &str, b3: &B3) -> BTreeMap<String, BTreeMap<B3, f32>> {
	[(name.to_string(), [(*b3, 0.9)].into())].into()
}

/// **P4's gate.** Landing both rendered maps together answers the same
/// index the old pair answered, and pays for one pass over the facts
/// instead of two — the second was built under the write guard and read
/// by nobody.
#[test]
fn labels_and_events_land_together_in_one_rebuild() {
	let a = b3("aa");
	let (labels, events) = (scores("home/taxes", &a), scores("birthday", &a));

	let mut apart = seeded();
	let before = apart.rebuilds();
	assert!(apart.set_labels(labels.clone()));
	assert!(apart.set_events(events.clone()));
	assert_eq!(apart.rebuilds() - before, 2, "the old pair rebuilt twice");

	let mut together = seeded();
	let before = together.rebuilds();
	assert!(together.set_labels_events(labels.clone(), events.clone()));
	assert_eq!(together.rebuilds() - before, 1, "one swap, one rebuild");

	assert_eq!(apart.index, together.index);
	assert_eq!(apart.labels, together.labels);
	assert_eq!(apart.events, together.events);
	// Landing the same pair again is nothing moved, and nothing rebuilt
	let before = together.rebuilds();
	assert!(!together.set_labels_events(labels, events));
	assert_eq!(together.rebuilds(), before);
}

// ── P6: the sweep lands once ─────────────────────────────────────────

fn dir_of(files: &[&B3], subdirs: u64) -> DirInfo {
	DirInfo {
		files: files.iter().copied().copied().collect(),
		// A dir that gained or lost a child is a different place to
		// group, so the count rides along
		total_files: files.len() as u64,
		subdirs,
		..Default::default()
	}
}

/// The one walked place every group test here shares.
const PICS: &str = "hosts/laptop/pics";

fn a_walk(files: &[&B3]) -> BTreeMap<String, DirInfo> {
	[
		(String::new(), dir_of(&[], 1)),
		("hosts".into(), dir_of(&[], 1)),
		("hosts/laptop".into(), dir_of(&[], 1)),
		(PICS.into(), dir_of(files, 0)),
	]
	.into()
}

/// **P6's gate.** One landing where the sweep took three calls: the same
/// facts, the same index, the same groups — and the groups derived once
/// instead of twice, the throwaway derivation in the middle having been
/// against the dirs this very sweep was about to replace.
#[test]
fn absorbing_a_sweep_lands_what_the_old_trio_landed_and_groups_once() {
	let (a, b) = (b3("aa"), b3("bb"));
	let derived = || -> BTreeMap<B3, Facts> {
		[
			(a.clone(), row("image", JULY4, "lake.jpg", "id_a", "anna")),
			(b.clone(), row("text", JUNE13, "notes.txt", "id_b", "anna")),
		]
		.into()
	};

	// The old trio, as sweep.rs still calls it
	let mut trio = DB::default();
	let mut new = derived();
	trio.fill_looks(&mut new);
	let trio_changed = trio.replace_facts(new);
	trio.set_dirs(a_walk(&[&a, &b]));

	// One landing
	let mut once = DB::default();
	let once_changed = once.absorb_sweep(derived(), a_walk(&[&a, &b]));

	assert_eq!(once_changed, trio_changed, "the same rows changed");
	assert_eq!(once_changed, 2);
	assert_eq!(once.facts, trio.facts);
	assert_eq!(once.index, trio.index);
	assert_eq!(
		once.dirs.keys().collect::<Vec<_>>(),
		trio.dirs.keys().collect::<Vec<_>>()
	);
	assert_eq!(
		once.groups().keys().collect::<Vec<_>>(),
		trio.groups().keys().collect::<Vec<_>>()
	);
	for (id, g) in once.groups() {
		assert_eq!(g.members, trio.groups()[id].members, "{id}");
		assert_eq!(g.owners, trio.groups()[id].owners, "{id}");
	}
	assert!(
		!once.groups().is_empty(),
		"the walk really did group something"
	);

	assert_eq!(trio.rebuilds(), 1);
	assert_eq!(trio.regroups(), 2, "the old trio derived the groups twice");
	assert_eq!(once.rebuilds(), 1);
	assert_eq!(once.regroups(), 1, "one landing, one grouping");

	// A sweep that found nothing new still lands its dirs, and still
	// leaves the index alone — it derives from facts, not from the walk
	let before = (once.rebuilds(), once.regroups());
	assert_eq!(once.absorb_sweep(derived(), a_walk(&[&a, &b])), 0);
	assert_eq!(once.rebuilds(), before.0, "nothing moved, nothing rebuilt");
	assert_eq!(once.regroups(), before.1 + 1);
}

/// **L2's gate.** A sweep that found nothing new must not *write*
/// anything either — not the index, and not the rows.
///
/// The count alone would pass on a landing that swapped the whole table
/// for an equal one, which is exactly the corpus-sized map this lane
/// exists to stop building (docs/ram.md, L-b). So the check is the
/// address: an untouched `BTreeMap` leaves its values exactly where they
/// were, and a wholesale swap cannot.
#[test]
fn a_sweep_that_found_nothing_new_never_rewrites_a_row() {
	let (a, b) = (b3("aa"), b3("bb"));
	let derived = || -> BTreeMap<B3, Facts> {
		[
			(a, row("image", JULY4, "lake.jpg", "id_a", "anna")),
			(b, row("text", JUNE13, "notes.txt", "id_b", "anna")),
		]
		.into()
	};
	let mut db = DB::default();
	assert_eq!(db.absorb_sweep(derived(), a_walk(&[&a, &b])), 2);

	let was = (db.rebuilds(), db.get(&a).unwrap() as *const Facts);
	assert_eq!(db.absorb_sweep(derived(), a_walk(&[&a, &b])), 0, "nothing");
	assert_eq!(db.rebuilds(), was.0, "nothing moved, nothing rebuilt");
	assert_eq!(
		db.get(&a).unwrap() as *const Facts,
		was.1,
		"the row was never rewritten, only compared"
	);

	// …and the same landing, told a row apart, does write that one
	let mut moved = derived();
	moved.get_mut(&a).unwrap().name = "lake (1).jpg".into();
	assert_eq!(db.absorb_sweep(moved, a_walk(&[&a, &b])), 1);
	assert_eq!(db.get(&a).unwrap().name, "lake (1).jpg");
	assert_eq!(db.rebuilds(), was.0 + 1, "and rebuilt the index once");
}

/// **L2's other half.** [`DB::land_sweep`] is what the sweep actually
/// calls, holding only the rows it says something new about: it must land
/// exactly what the wholesale form lands, drops included.
#[test]
fn landing_a_diff_lands_what_landing_the_whole_derivation_lands() {
	let (a, b, c) = (b3("aa"), b3("bb"), b3("cc"));
	let all = || -> BTreeMap<B3, Facts> {
		[
			(a, row("image", JULY4, "lake.jpg", "id_a", "anna")),
			(b, row("text", JUNE13, "notes.txt", "id_b", "anna")),
			(c, row("image", JUNE13, "cat.png", "id_c", "bob")),
		]
		.into()
	};
	let (mut whole, mut diffed) = (DB::default(), DB::default());
	whole.absorb_sweep(all(), a_walk(&[&a, &b, &c]));
	diffed.land_sweep(all(), [a, b, c].into(), a_walk(&[&a, &b, &c]));
	assert_eq!(whole.facts, diffed.facts);

	// One row healed, one gone: the wholesale form is handed the new
	// derivation, the diffing one only what it noticed
	let mut next = all();
	next.remove(&c);
	next.get_mut(&b).unwrap().name = "notes (1).txt".into();
	let one = [(b, next[&b].clone())].into();
	assert_eq!(whole.absorb_sweep(next, a_walk(&[&a, &b])), 2);
	assert_eq!(
		diffed.land_sweep(one, [a, b].into(), a_walk(&[&a, &b])),
		2,
		"one healed, one dropped — the same two"
	);
	assert_eq!(whole.facts, diffed.facts);
	assert_eq!(whole.index, diffed.index);
	assert!(
		whole.get(&c).is_none(),
		"what the sweep stopped saying went"
	);
}

// ── P7/P8: the offset map, and the route to the bytes ────────────────

/// **P7's gate.** The offset map moved behind an `Arc` so opening the
/// sidecar for one question costs a refcount instead of a copy of every
/// offset the box holds — and the savefile must not have noticed. It
/// crosses as the bare map it always was, and comes back the same bytes.
#[test]
fn the_offset_map_still_rides_the_savefile_as_a_bare_map() {
	let mut db = seeded();
	let a = b3("aa");
	db.add_vector("m", 4, a.clone(), 512, Some(7)).unwrap();
	let json = serde_json::to_string(&db).unwrap();
	let value: serde_json::Value = serde_json::from_str(&json).unwrap();
	assert_eq!(
		value["vectors"]["m"]["offsets"][a.to_string()],
		512,
		"{json}"
	);

	let loaded: DB = serde_json::from_str(&json).unwrap();
	assert_eq!(loaded.vec_index("m"), db.vec_index("m"));
	assert_eq!(serde_json::to_string(&loaded).unwrap(), json);
}

/// **The row's own length bounds what it believes** (`VecIndex::wants`).
/// The file's reach is the first bound — an offset past the end is no
/// vector. The length the offsets were written down at is the second: an
/// offset past it was never written down, whatever the file reaches now.
#[test]
fn an_offset_past_what_the_row_wrote_down_is_not_a_vector() {
	let mut index = VecIndex {
		dim: 4,
		..Default::default()
	};
	Arc::make_mut(&mut index.offsets).insert(b3("aa"), 0);
	Arc::make_mut(&mut index.offsets).insert(b3("bb"), 8);
	// No mark: the file's own reach is the bound, as it always was
	assert!(!index.wants(&b3("aa"), 16));
	assert!(index.wants(&b3("aa"), 7));
	// A mark: the last row written down bounds it too
	index.generation = Some(Gen { len: 8, ino: 0 });
	assert!(!index.wants(&b3("aa"), 16));
	assert!(
		index.wants(&b3("bb"), 16),
		"a row past the marked length was never written down"
	);
}

/// **A row no mark can prove is re-embedded, not believed.** Two rows are
/// unprovable and both go: a mark naming a different file (a compaction
/// whose durable write never landed — `pass::tests` drives that one end to
/// end) and a row carrying offsets with no mark at all, written before the
/// mark existed; nothing in it can be told from a row a rewrite left
/// behind. What is left is the file that is here, and the next pass embeds
/// it from nothing.
#[test]
fn a_row_no_mark_can_prove_is_re_embedded_once() {
	let dir = common::test_env::TmpDir::new("lanli_db", "reconcile");
	let file = dir.path().join("db.json.vec.m");
	std::fs::write(&file, vec![0u8; 8]).unwrap();
	let mut db = DB::default();
	db.vectors.insert("m".into(), VecIndex {
		dim: 4,
		..Default::default()
	});
	Arc::make_mut(&mut db.vectors.get_mut("m").unwrap().offsets).insert(b3("aa"), 0);
	assert_eq!(db.vectors_len(), 1);

	// The offsets go, once, and the row is given the file that is here
	assert!(!db.reconcile_sidecar("m", &file, 8));
	assert_eq!(db.vectors_len(), 0);
	assert!(db.vec_index("m").unwrap().generation.is_some());
	// …and from here on the row proves itself: nothing to re-embed
	assert!(db.reconcile_sidecar("m", &file, 8));
}

/// **P8's map half.** A record named by the route to its bytes is a
/// lookup now, and it answers exactly what the full walk of the corpus
/// answered before it: the hash-smallest row carrying that media id.
#[test]
fn a_media_id_finds_its_content_without_walking_the_corpus() {
	let db = seeded();
	for (b3, f) in db.facts_iter() {
		let walked = db
			.facts_iter()
			.find(|(_, r)| r.media == f.media)
			.map(|(b3, _)| b3);
		assert_eq!(db.by_media(&f.media), walked, "{b3}");
	}
	assert_eq!(db.by_media("id_a"), Some(&b3("aa")));
	assert_eq!(db.by_media("nope"), None);

	// A row with no media id files under no id at all: an empty ask must
	// never land on some arbitrary record
	let mut db = DB::default();
	let mut new = BTreeMap::new();
	new.insert(b3("aa"), row("text", JULY4, "n.txt", "", "anna"));
	db.replace_facts(new);
	assert_eq!(db.by_media(""), None);
}

// ── P11: the told inversion ──────────────────────────────────────────

/// What every caller did before the index: a walk of the whole told
/// table, asking each row whether it covers this content — and `covers`
/// walking the targeted group's members linearly to answer.
///
/// Does this row say something about `b3` — named directly, or as a
/// member of the group it targets (resolved live: a group grows, and
/// the word it stands under still covers the new arrivals)?
///
/// A pure predicate over the row and the piles — and household-wide,
/// like the index that replaced it in the hot paths
/// ([`DB::told_reaching`]). Who owns what lives in `facts`, so both
/// the asker's scope and Ruling 3's author-owned reach are joins the
/// door makes ([`DB::told_for`]), never something a row answers about
/// itself.
fn scanned_told(db: &DB, b3: &B3) -> Vec<String> {
	let groups = db.groups();
	let mut rows: Vec<&Told> = db
		.told()
		.values()
		.filter(|t| t.covers(b3, groups))
		.collect();
	rows.sort_by(|a, b| a.when.cmp(&b.when).then(a.id.cmp(&b.id)));
	rows.iter().map(|t| t.id.clone()).collect()
}

fn ids(rows: Vec<&Told>) -> Vec<String> { rows.iter().map(|t| t.id.clone()).collect() }

fn said(id: &str, when: u64, b3s: &[&B3], group: Option<&str>) -> Told {
	Told {
		id: id.into(),
		b3s: b3s.iter().copied().copied().collect(),
		group: group.map(str::to_string),
		text: "something".into(),
		by: "anna".into(),
		when,
		..Default::default()
	}
}

/// **P11's gate.** The index answers exactly what the table scan
/// answered — the rows naming a content outright, and the rows that
/// named the pile it sits in — and it follows the pile rather than
/// freezing it, which is the whole reason `covers()` resolved groups
/// live in the first place.
#[test]
fn the_told_index_answers_what_the_table_scan_answered() {
	let (a, b, c) = (b3("aa"), b3("bb"), b3("cc"));
	let derived = |all: bool| -> BTreeMap<B3, Facts> {
		let mut rows: BTreeMap<B3, Facts> = [
			(a.clone(), row("image", JULY4, "lake.jpg", "id_a", "anna")),
			(b.clone(), row("text", JUNE13, "notes.txt", "id_b", "anna")),
		]
		.into();
		if all {
			rows.insert(c.clone(), row("image", JULY4, "late.jpg", "id_c", "anna"));
		}
		rows
	};
	let mut db = DB::default();
	db.absorb_sweep(derived(false), a_walk(&[&a, &b]));
	assert!(db.groups().contains_key(PICS), "the walk made a place");

	db.told_mut()
		.insert("t1".into(), said("t1", 1, &[&a], None));
	db.told_mut()
		.insert("t2".into(), said("t2", 2, &[], Some(PICS)));

	for b3 in [&a, &b] {
		assert_eq!(ids(db.told_reaching(b3)), scanned_told(&db, b3), "{b3}");
		// …and it is a drop-in for the door, which still scans: same rows,
		// same order, for content the asker owns
		assert_eq!(
			ids(db.told_reaching(b3)),
			ids(db.told_for("anna", b3)),
			"{b3}"
		);
	}
	assert_eq!(ids(db.told_reaching(&a)), ["t1", "t2"]);
	assert_eq!(ids(db.told_reaching(&b)), ["t2"]);

	// A file joins the pile: the word said about the pile reaches it too
	db.absorb_sweep(derived(true), a_walk(&[&a, &b, &c]));
	assert_eq!(ids(db.told_reaching(&c)), scanned_told(&db, &c));
	assert_eq!(ids(db.told_reaching(&c)), ["t2"]);

	// Sharpening a row's words never moves what it reaches
	db.read_into("anna", "t1", crate::when::Reading {
		date: None,
		place: None,
		note: "at the lake".into(),
	});
	assert_eq!(ids(db.told_reaching(&a)), scanned_told(&db, &a));

	// And taking a word back takes it out of the index
	db.told_mut().remove("t2");
	for b3 in [&a, &b, &c] {
		assert_eq!(ids(db.told_reaching(b3)), scanned_told(&db, b3), "{b3}");
	}
	assert!(db.told_reaching(&b).is_empty());
}

/// The shelf stamp is what a memo of the verdicts has to check itself
/// against, so every write that could move one has to bump it — and a
/// read never may.
#[test]
fn every_write_a_shelf_verdict_rests_on_bumps_the_stamp() {
	let a = b3("aa");
	let mut db = seeded();

	let mark = db.shelves_mark();
	assert_eq!(db.facets("anna"), db.facets("anna"));
	assert_eq!(db.shelves_mark(), mark, "reading moves nothing");

	for step in 0..4 {
		let before = db.shelves_mark();
		match step {
			0 => db.remember(b3("k"), smuni::judgment::Judgment::default()),
			1 => db.regroup(),
			2 => {
				db.told_mut()
					.insert("t1".into(), said("t1", 1, &[&a], None));
			},
			_ => {
				db.judged_mut();
			},
		}
		assert!(
			db.shelves_mark() > before,
			"step {step} left the stamp behind"
		);
	}
}

// ── D5 + R7: the ids move, and what leaves is let go ─────────────────

/// A loose arrival — no walked dir, no drop stamp, a clock: what
/// `crate::groups` chains by, and what re-keys when an older one lands.
fn loose(name: &str, created: u64, owner: &str) -> Facts {
	Facts {
		created,
		..row("image", JULY4, name, name, owner)
	}
}

fn one_group(db: &DB) -> String {
	let ids: Vec<&String> = db.groups().keys().collect();
	assert_eq!(ids.len(), 1, "{ids:?}");
	ids[0].clone()
}

/// **D5's gate.** A chain's id is derived from its earliest member, so a
/// record syncing in late re-keys the whole chain. The re-judgment memory
/// used to stay behind under an id nothing derives any more — the rule
/// forgot what it had asked (and paid to ask again). It follows the
/// members now.
#[test]
fn a_chain_that_re_keys_carries_its_memory_with_it() {
	let t = 1_700_000_000;
	let (a, b, early) = (b3("aa"), b3("bb"), b3("11"));
	let mut db = DB::default();
	db.replace_facts(
		[
			(a.clone(), loose("a.jpg", t, "anna")),
			(b.clone(), loose("b.jpg", t + 30, "anna")),
		]
		.into(),
	);
	let old_id = one_group(&db);
	assert!(old_id.starts_with("chain/"), "{old_id}");

	db.judged_mut().insert(old_id.clone(), Judged {
		key: b3("k").to_string(),
		members: 2,
		..Default::default()
	});

	// An older record syncs in, and the chain re-keys off it
	db.replace_facts(
		[
			(a.clone(), loose("a.jpg", t, "anna")),
			(b.clone(), loose("b.jpg", t + 30, "anna")),
			(early.clone(), loose("early.jpg", t - 30, "anna")),
		]
		.into(),
	);
	let new_id = one_group(&db);
	assert_ne!(new_id, old_id, "the id really did move");

	assert!(!db.judged().contains_key(&old_id), "nothing left behind");
	assert_eq!(
		db.judged()[&new_id].key,
		b3("k").to_string(),
		"the memory followed"
	);
}

/// Rows are let go only when there is nothing left they were ever
/// about. A pile that merely scattered keeps them: it may well be back
/// next sweep, and what it was judged on is not ours to throw away on a
/// guess.
#[test]
fn rows_go_only_when_nothing_they_were_about_is_left() {
	let t = 1_700_000_000;
	let (a, b) = (b3("aa"), b3("bb"));
	let chained = || -> BTreeMap<B3, Facts> {
		[
			(a.clone(), loose("a.jpg", t, "anna")),
			(b.clone(), loose("b.jpg", t + 30, "anna")),
		]
		.into()
	};
	let mut db = DB::default();
	db.replace_facts(chained());
	let id = one_group(&db);
	let mark = |db: &mut DB, id: &str| {
		db.judged_mut().insert(id.to_string(), Judged {
			key: b3("k").to_string(),
			..Default::default()
		});
	};
	mark(&mut db, &id);

	// The files are still here, they just sit in no group any more —
	// keep the memory
	let unowned: BTreeMap<B3, Facts> = chained()
		.into_iter()
		.map(|(b3, mut f)| {
			f.owners.clear();
			(b3, f)
		})
		.collect();
	db.replace_facts(unowned);
	assert!(db.groups().is_empty(), "nothing groups a file nobody owns");
	assert!(db.judged().contains_key(&id), "the memory waits for it");

	// Now the content itself leaves: there is nothing to wait for
	let mut db = DB::default();
	db.replace_facts(chained());
	let id = one_group(&db);
	mark(&mut db, &id);
	db.replace_facts([(b3("cc"), loose("c.jpg", t, "bob"))].into());
	assert!(!db.judged().contains_key(&id), "{:?}", db.judged().keys());
}

/// **R7's map half.** What leaves with the facts takes its vector
/// offset, its stamp and its lease with it. Nothing pruned these before,
/// so they only ever grew — tens of megabytes of savefile, at a full
/// corpus, describing content nobody can ask about any more.
#[test]
fn a_departed_hash_takes_its_vector_and_its_lease_with_it() {
	let mut db = seeded();
	let (a, gone) = (b3("aa"), b3("dd"));
	db.add_vector("m", 4, a.clone(), 0, Some(1)).unwrap();
	db.add_vector("m", 4, gone.clone(), 512, Some(2)).unwrap();
	for b3 in [&a, &gone] {
		db.remember_lease(b3.clone(), Lease {
			max: 10,
			head: "head".into(),
			..Default::default()
		});
	}
	assert_eq!(db.vectors_len(), 2);
	assert_eq!(db.leases_len(), 2);

	// The sweep no longer says anything about `dd`
	let mut kept: BTreeMap<B3, Facts> = db
		.facts_iter()
		.map(|(b3, f)| (b3.clone(), f.clone()))
		.collect();
	kept.remove(&gone);
	db.replace_facts(kept);

	let index = db.vec_index("m").unwrap();
	assert_eq!(index.offsets.keys().collect::<Vec<_>>(), vec![&a]);
	assert_eq!(index.stamps.keys().collect::<Vec<_>>(), vec![&a]);
	assert!(db.lease(&a, 10).is_some(), "what stayed keeps its lease");
	assert!(db.lease(&gone, 10).is_none());
	assert_eq!(db.leases_len(), 1);
}

// ── R5: the shape the spine imports and exports ──────────────────────

/// A DB with something in every table that rides the savefile — so the
/// two ways of writing it have every field to disagree about.
fn full() -> DB {
	let a = b3("aa");
	let mut db = seeded();
	db.add_vector("m", 4, a.clone(), 512, Some(7)).unwrap();
	db.remember_lease(a.clone(), Lease {
		max: 10,
		head: "the head".into(),
		..Default::default()
	});
	db.remember(b3("k"), smuni::judgment::Judgment {
		output: serde_json::json!({ "label": "home" }),
		..Default::default()
	});
	db.told_mut()
		.insert("t1".into(), said("t1", 1, &[&a], None));
	db.judged_mut().insert("g".into(), Judged {
		key: b3("k").to_string(),
		..Default::default()
	});
	db.tell_profile("anna", "I file by year", 3).unwrap();
	db
}

/// **P10's gate.** Writing the shape borrows now instead of cloning the
/// whole box first — and the bytes must be the same ones, field for
/// field, in the same order. The spine's export is the caller under test.
#[test]
fn borrowing_the_savefile_writes_the_same_bytes_as_cloning_it() {
	let db = full();
	let borrowed = serde_json::to_string(&db).unwrap();
	let cloned = serde_json::to_string(&DBData::from(&db)).unwrap();
	assert_eq!(borrowed, cloned);
	// And it still comes back: the crossing is a round trip, not a write
	let loaded: DB = serde_json::from_str(&borrowed).unwrap();
	assert_eq!(serde_json::to_string(&loaded).unwrap(), borrowed);
}

/// **The shape still carries everything people said.** The format-7
/// savefile is gone (`db::data`, `db::spine::boot`), but the export the
/// spine checkpoints with is the same table shape — told and profile
/// included, because those are the rows no re-sweep can rebuild.
#[test]
fn the_crossing_carries_the_tables_people_cannot_lose() {
	let db = full();
	let json = serde_json::to_string(&db).unwrap();
	for table in ["\"told\"", "\"profile\"", "\"judged\""] {
		assert!(json.contains(table), "the shape carries {table}: {json}");
	}
	let loaded: DB = serde_json::from_str(&json).unwrap();
	assert_eq!(loaded.told_len(), db.told_len());
	assert_eq!(loaded.profile_len(), db.profile_len());
}

/// **A shape written by the old savefile era still reads.** `format` is a
/// field this build neither writes nor gates on (the format-7 reader is
/// deleted, not ported) — serde simply drops it, and the tables had
/// better arrive keyed by the hash rather than by sixty-four characters
/// that happen to look like one. The shape also carries two things this
/// build no longer knows: an `answers` table (the register is retired)
/// and a `Judged` row's old `answer` mark — both simply drop.
#[test]
fn an_old_shape_with_its_format_field_still_reads() {
	const SAVED: &str = concat!(
		r#"{"format":7,"facts":{"#,
		r#""6161616161616161616161616161616161616161616161616161616161616161":"#,
		r#"{"kind":"image","date":1562198400,"source":"name","name":"lake.jpg","#,
		r#""media":"id_a","size":10,"mtime":1562198400000000000,"owners":["anna"]},"#,
		r#""6262626262626262626262626262626262626262626262626262626262626262":"#,
		r#"{"kind":"text","date":1623542400,"source":"name","name":"notes.txt","#,
		r#""media":"id_b","size":10,"mtime":1623542400000000000,"owners":["anna"]}},"#,
		r#""judgments":{"6b6b6b6b6b6b6b6b6b6b6b6b6b6b6b6b6b6b6b6b6b6b6b6b6b6b6b6b6b6b6b6b":"#,
		r#"{"model":"small","output":{"caption":"a lake"},"tokens":12,"when":9}},"#,
		r#""vectors":{"m":{"dim":4,"offsets":"#,
		r#"{"6161616161616161616161616161616161616161616161616161616161616161":512},"#,
		r#""stamps":{"6161616161616161616161616161616161616161616161616161616161616161":7}}},"#,
		r#""leases":{"6262626262626262626262626262626262626262626262626262626262626262":"#,
		r#"{"max":10,"head":"the head"}},"#,
		r#""told":{"t1":{"id":"t1","b3s":"#,
		r#"["6161616161616161616161616161616161616161616161616161616161616161"],"#,
		r#""text":"grandma rowing","by":"anna","when":9}},"#,
		r#""judged":{"hosts/laptop/pics":"#,
		r#"{"key":"6b6b6b6b6b6b6b6b6b6b6b6b6b6b6b6b6b6b6b6b6b6b6b6b6b6b6b6b6b6b6b6b","#,
		r#""members":2,"evidence":0,"told":0,"told_mark":0,"answer":0,"names":0,"#,
		r#""when":1,"refused_key":"","refused_when":0}},"#,
		r#""answers":{},"profile":{}}"#,
	);
	let db: DB = serde_json::from_str(SAVED).expect("an old shape still parses");
	// …and the tables really arrived, keyed by the hash rather than by
	// sixty-four characters that happen to look like one
	assert_eq!(db.facts_len(), 2);
	assert_eq!(db.get(&b3("aa")).unwrap().name, "lake.jpg");
	assert!(db.judgment(&b3("k")).is_some());
	assert_eq!(db.lease(&b3("bb"), 10).unwrap().head, "the head");
	assert_eq!(db.vec_index("m").unwrap().offsets[&b3("aa")], 512);
	assert_eq!(db.told()["t1"].b3s, vec![b3("aa")]);
	assert_eq!(db.judged()["hosts/laptop/pics"].answered(), Some(b3("k")));
}
