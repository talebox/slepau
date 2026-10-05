//! F1's own cells: the store's layout and torn-write rule, the source
//! ladder (with a real loopback HTTP stub for the shipped GET — no live
//! lane), the rollback fence and first-contact repair, and the reach-card
//! cache with the seed-before-card roads rule. In-process, no globals, no
//! sleeps.

use std::{
	collections::BTreeMap,
	fs,
	io::{self, Read, Write},
	net::TcpListener,
	path::PathBuf,
	sync::Arc,
	thread::JoinHandle,
};

use ed25519_dalek::{Signer, SigningKey};

use super::{
	Boot, BootError, BootOrigin, Cached, FamilyCell, Fence, adopt, boot, fence,
	reach::{CardError, ReachCache, roads},
	source::{AtBase, Directory, File, RecordSource, SourceError, bases_from},
	store::{self, Store, StoreError},
};
// The boot door lives behind the `conn` feature (`client/src/lib.rs`); a
// `-p client` run without it has no `conn` to ask, so the no-road cells below
// ride the same gate — the workspace run carries it.
#[cfg(feature = "conn")]
use crate::conn::Config;
use crate::{
	reach::{
		ADDR_LEN_MAX, REACH_MAX_BYTES, RELAY_LEN_MAX, ReachCard, ReachError, SignedReach,
	},
	record::{Record, RecordError, SignedRecord, family_name},
	test_env::TmpDir,
};

// ── the test's own pens and bodies ──────────────────────────────────────

fn a_pen() -> SigningKey { SigningKey::from_bytes(&rand::random()) }

fn key_of(pen: &SigningKey) -> [u8; 32] { pen.verifying_key().to_bytes() }

fn scratch(test: &str) -> (TmpDir, Store) {
	let tmp = TmpDir::new("test_client_family", test);
	let store = Store::open(&*tmp).unwrap();
	(tmp, store)
}

/// A body as a box writes it: `pen` is the family root, and every `(name,
/// pen, at)` is a box it names.
fn a_body(
	pen: &SigningKey,
	epoch: u64,
	boxes: &[(&str, &SigningKey, &[&str])],
) -> String {
	let mut body = format!(
		"format = 1\nepoch = {epoch}\nroot = \"ed25519:{}\"\n",
		hex::encode(key_of(pen))
	);
	for (name, box_pen, at) in boxes {
		let at = at
			.iter()
			.map(|addr| format!("\"{addr}\""))
			.collect::<Vec<_>>()
			.join(", ");
		body.push_str(&format!(
			"\n[boxes.{name}]\nkey = \"ed25519:{}\"\nat = [{at}]\nroot = true\n\
			 blind = false\nmobile = false\n",
			hex::encode(key_of(box_pen))
		));
	}
	body
}

fn sign(text: &str, pen: &SigningKey) -> SignedRecord {
	// `talebox-doc-v1 ‖ len ‖ text` — `SignedRecord::signing_payload` is
	// private to `record` (the client never signs), so the test spells the
	// domain itself; `record::tests` pins it.
	let mut payload = b"talebox-doc-v1".to_vec();
	payload.extend_from_slice(&(text.len() as u32).to_le_bytes());
	payload.extend_from_slice(text.as_bytes());
	SignedRecord {
		doc: text.to_string(),
		root: key_of(pen),
		sig: pen.sign(&payload).to_bytes(),
	}
}

fn verified(signed: &SignedRecord) -> Record { signed.verify(&signed.root).unwrap() }

/// One real one-box family, already signed and verified.
struct OneBox {
	_tmp: TmpDir,
	store: Store,
	root: [u8; 32],
	north: SigningKey,
	signed: SignedRecord,
	record: Record,
}

fn one_box_at(test: &str, at: &[&str]) -> OneBox {
	let (tmp, store) = scratch(test);
	let pen = a_pen();
	let north = a_pen();
	let signed = sign(&a_body(&pen, 1, &[("north", &north, at)]), &pen);
	let record = verified(&signed);
	OneBox {
		_tmp: tmp,
		store,
		root: key_of(&pen),
		north,
		signed,
		record,
	}
}

fn one_box(test: &str) -> OneBox { one_box_at(test, &["north.example:4000"]) }

// ── reach cards, signed by the test (the client never signs one) ────────

fn signed_card(card: ReachCard, pen: &SigningKey) -> SignedReach {
	let json = card.to_json().unwrap();
	SignedReach {
		card,
		sig: pen.sign(&SignedReach::signing_payload(&json)).to_bytes(),
	}
}

fn a_card_with(pen: &SigningKey, at: &[&str], relay: &str, secs: u64) -> SignedReach {
	signed_card(
		ReachCard {
			key: key_of(pen),
			at: at.iter().map(|addr| addr.to_string()).collect(),
			relay: relay.to_string(),
			secs,
		},
		pen,
	)
}

fn a_card(pen: &SigningKey, at: &[&str], secs: u64) -> SignedReach {
	a_card_with(pen, at, "", secs)
}

/// A card whose serialized JSON is exactly `len` bytes — the reach tests'
/// same trick: two maximum-length addresses of quotes, a relay filling the
/// rest, every field still inside its own bound.
fn card_of_json_len(key: [u8; 32], len: usize) -> ReachCard {
	let mut card = ReachCard {
		key,
		at: vec!["\"".repeat(ADDR_LEN_MAX), "\"".repeat(ADDR_LEN_MAX)],
		relay: String::new(),
		secs: 0,
	};
	let base = card.to_json().unwrap().len();
	assert!(
		len >= base,
		"the two max addresses alone serialize to {base}"
	);
	card.relay = "x".repeat(len - base);
	assert!(card.relay.len() <= RELAY_LEN_MAX);
	card
}

// ── the loopback stub the shipped GET speaks to ─────────────────────────

/// One real loopback HTTP answer: a `std` listener on an ephemeral port, one
/// thread, one connection, the request line pinned to the path a directory
/// would be asked for. Nothing is faked below `Fetch`: the plain fetcher
/// under test dials this listener for real.
fn stub(expected_path: String, status: u16, body: String) -> (String, JoinHandle<()>) {
	let listener = TcpListener::bind("127.0.0.1:0").unwrap();
	let base = format!("http://{}", listener.local_addr().unwrap());
	let handle = std::thread::spawn(move || {
		let (mut stream, _) = listener.accept().unwrap();
		let mut raw = Vec::new();
		let mut buf = [0u8; 1024];
		while !raw.windows(4).any(|window| window == b"\r\n\r\n") {
			let n = stream.read(&mut buf).unwrap();
			if n == 0 {
				break;
			}
			raw.extend_from_slice(&buf[..n]);
		}
		let request = String::from_utf8_lossy(&raw);
		let line = request.lines().next().unwrap_or_default();
		assert_eq!(
			line,
			format!("GET {expected_path} HTTP/1.1"),
			"the shipped GET"
		);
		let response = format!(
			"HTTP/1.1 {status} X\r\ncontent-type: application/json\r\n\
			 content-length: {}\r\nconnection: close\r\n\r\n{body}",
			body.len()
		);
		stream.write_all(response.as_bytes()).unwrap();
	});
	(base, handle)
}

fn sources(directory: Directory) -> Vec<Box<dyn RecordSource>> {
	vec![Box::new(directory)]
}

/// A booted cell over the same family a [`OneBox`] holds — what `conn`
/// wraps, so a test can drive `plan`/`take_cards` exactly as the dialer
/// does.
fn cell_of(f: &OneBox) -> Arc<FamilyCell> {
	FamilyCell::from_boot(f.store.clone(), Boot {
		signed: f.signed.clone(),
		record: f.record.clone(),
		origin: BootOrigin::Source("test".into()),
		behind: Vec::new(),
	})
}

// ── the key alone, and the ladder ───────────────────────────────────────

#[test]
fn a_key_alone_boots_from_a_directory_with_no_url_typed() {
	let (_tmp, store) = scratch("key_alone");
	let pen = a_pen();
	let north = a_pen();
	let root = key_of(&pen);
	let signed = sign(
		&a_body(&pen, 3, &[("north", &north, &["north.example:4000"])]),
		&pen,
	);
	let (base, stub) = stub(
		format!("/f/{}", hex::encode(root)),
		200,
		serde_json::to_string(&signed).unwrap(),
	);

	let booted = boot(&root, &store, &sources(Directory::new(vec![base])));
	stub.join().unwrap();

	let booted = booted.unwrap();
	assert!(matches!(booted.origin, BootOrigin::Source(_)));
	assert_eq!(booted.record.epoch, 3);
	assert_eq!(booted.record.boxes["north"].at, vec!["north.example:4000"]);
	assert!(booted.behind.is_empty());
	// The bytes stay for the next boot, verbatim.
	assert_eq!(store.cached(&root).unwrap().signed, signed);
}

#[test]
fn with_no_source_the_cache_boots() {
	let f = one_box("cache_only");
	f.store.save_record(&f.root, &f.signed, &f.record).unwrap();
	let booted = boot(&f.root, &f.store, &[]).unwrap();
	assert_eq!(booted.origin, BootOrigin::Cache);
	assert_eq!(booted.record, f.record);
}

#[test]
fn a_key_with_no_road_anywhere_gets_the_honest_sentence() {
	let (_tmp, store) = scratch("nowhere");
	let root = key_of(&a_pen());
	let err = boot(&root, &store, &[]).unwrap_err();
	assert_eq!(
		err.to_string(),
		"I have your key but nowhere to ask for it yet. Ask your admin for the invite \
		 link, or the box's address."
	);
}

#[test]
fn a_stale_record_is_refused_and_the_source_marked_behind() {
	let (_tmp, store) = scratch("stale");
	let pen = a_pen();
	let north = a_pen();
	let root = key_of(&pen);
	let five = sign(
		&a_body(&pen, 5, &[("north", &north, &["north.example:4000"])]),
		&pen,
	);
	store.save_record(&root, &five, &verified(&five)).unwrap();
	let four = sign(
		&a_body(&pen, 4, &[("north", &north, &["north.example:4000"])]),
		&pen,
	);
	let (base, stub) = stub(
		format!("/f/{}", hex::encode(root)),
		200,
		serde_json::to_string(&four).unwrap(),
	);

	let booted = boot(&root, &store, &sources(Directory::new(vec![base])));
	stub.join().unwrap();

	let booted = booted.unwrap();
	assert_eq!(booted.origin, BootOrigin::Cache);
	assert_eq!(booted.record.epoch, 5);
	assert_eq!(booted.behind.len(), 1, "{:?}", booted.behind);
	assert!(booted.behind[0].starts_with("directory "));
	assert_eq!(store.cached(&root).unwrap().record.epoch, 5);
}

#[test]
fn a_higher_epoch_is_adopted_and_written_down() {
	let (_tmp, store) = scratch("higher");
	let pen = a_pen();
	let north = a_pen();
	let root = key_of(&pen);
	let five = sign(
		&a_body(&pen, 5, &[("north", &north, &["north.example:4000"])]),
		&pen,
	);
	store.save_record(&root, &five, &verified(&five)).unwrap();
	let six = sign(
		&a_body(&pen, 6, &[("north", &north, &["north.example:6000"])]),
		&pen,
	);
	let (base, stub) = stub(
		format!("/f/{}", hex::encode(root)),
		200,
		serde_json::to_string(&six).unwrap(),
	);

	let booted = boot(&root, &store, &sources(Directory::new(vec![base])));
	stub.join().unwrap();

	let booted = booted.unwrap();
	assert!(matches!(booted.origin, BootOrigin::Source(_)));
	assert_eq!(booted.record.epoch, 6);
	assert_eq!(booted.record.boxes["north"].at, vec!["north.example:6000"]);
	assert_eq!(store.cached(&root).unwrap().record.epoch, 6);
}

#[test]
fn the_fork_winner_is_the_lower_digest() {
	let pen = a_pen();
	let north = a_pen();
	let root = key_of(&pen);
	let one = sign(
		&a_body(&pen, 7, &[("north", &north, &["north.example:4000"])]),
		&pen,
	);
	let two = sign(
		&a_body(&pen, 7, &[("north", &north, &["south.example:4000"])]),
		&pen,
	);
	let (lower, higher) = if one.digest() < two.digest() {
		(one, two)
	} else {
		(two, one)
	};

	let held_higher = Cached {
		signed: higher.clone(),
		record: verified(&higher),
		fetched_at: 1,
	};
	assert_eq!(
		fence(&root, &lower, Some(&held_higher)).unwrap().verdict,
		Fence::Adopt
	);
	let held_lower = Cached {
		signed: lower.clone(),
		record: verified(&lower),
		fetched_at: 1,
	};
	assert_eq!(
		fence(&root, &higher, Some(&held_lower)).unwrap().verdict,
		Fence::Loses
	);
	assert_eq!(
		fence(&root, &lower, Some(&held_lower)).unwrap().verdict,
		Fence::Same
	);

	// Behind is by epoch, before any digest comparison.
	let four = sign(
		&a_body(&pen, 4, &[("north", &north, &["x.example:4000"])]),
		&pen,
	);
	assert_eq!(
		fence(&root, &four, Some(&held_lower)).unwrap().verdict,
		Fence::Behind
	);
	// And a stranger's record never reaches a fence at all.
	let stranger = a_pen();
	let theirs = sign(&a_body(&stranger, 99, &[]), &stranger);
	assert!(matches!(
		fence(&root, &theirs, Some(&held_lower)),
		Err(RecordError::WrongRoot)
	));
}

#[test]
fn a_fork_winner_replaces_the_cache_and_the_loser_leaves_it() {
	let (_tmp, store) = scratch("fork_boot");
	let pen = a_pen();
	let north = a_pen();
	let root = key_of(&pen);
	let one = sign(
		&a_body(&pen, 8, &[("north", &north, &["north.example:4000"])]),
		&pen,
	);
	let two = sign(
		&a_body(&pen, 8, &[("north", &north, &["south.example:4000"])]),
		&pen,
	);
	let (lower, higher) = if one.digest() < two.digest() {
		(one, two)
	} else {
		(two, one)
	};
	store
		.save_record(&root, &higher, &verified(&higher))
		.unwrap();
	let path = format!("/f/{}", hex::encode(root));

	let (base, stub_one) = stub(path.clone(), 200, serde_json::to_string(&lower).unwrap());
	let booted = boot(&root, &store, &sources(Directory::new(vec![base])));
	stub_one.join().unwrap();
	let booted = booted.unwrap();
	assert!(matches!(booted.origin, BootOrigin::Source(_)));
	assert_eq!(store.cached(&root).unwrap().signed, lower);

	let (base, stub_two) = stub(path, 200, serde_json::to_string(&higher).unwrap());
	let booted = boot(&root, &store, &sources(Directory::new(vec![base])));
	stub_two.join().unwrap();
	let booted = booted.unwrap();
	assert_eq!(booted.origin, BootOrigin::Cache);
	assert_eq!(store.cached(&root).unwrap().signed, lower);
}

#[test]
fn a_cache_holding_another_familys_bytes_is_never_booted() {
	let (_tmp, store) = scratch("wrong_family");
	let mine = a_pen();
	let theirs = a_pen();
	let theirs_signed = sign(
		&a_body(&theirs, 9, &[("north", &a_pen(), &["north.example:4000"])]),
		&theirs,
	);
	// A file swapped into this family's directory: verifiable, but not
	// under the key that names it.
	store
		.save_record(&key_of(&mine), &theirs_signed, &verified(&theirs_signed))
		.unwrap();
	assert!(store.cached(&key_of(&mine)).is_none());
}

#[test]
fn a_corrupt_family_json_heals_by_re_fetch() {
	let (_tmp, store) = scratch("heal");
	let mine = a_pen();
	let theirs = a_pen();
	let north = a_pen();
	let root = key_of(&mine);
	let theirs_signed = sign(
		&a_body(&theirs, 9, &[("north", &north, &["north.example:4000"])]),
		&theirs,
	);
	store
		.save_record(&root, &theirs_signed, &verified(&theirs_signed))
		.unwrap();
	assert!(store.cached(&root).is_none());

	let mine_signed = sign(
		&a_body(&mine, 1, &[("north", &north, &["north.example:4000"])]),
		&mine,
	);
	let (base, stub) = stub(
		format!("/f/{}", hex::encode(root)),
		200,
		serde_json::to_string(&mine_signed).unwrap(),
	);
	let booted = boot(&root, &store, &sources(Directory::new(vec![base])));
	stub.join().unwrap();

	let booted = booted.unwrap();
	assert_eq!(booted.record.root, root);
	assert_eq!(store.cached(&root).unwrap().record.epoch, 1);
}

#[test]
fn a_first_contact_repairs_a_stale_cache() {
	let f = one_box("repair");
	let pen = a_pen();
	let root = key_of(&pen);
	let five = sign(
		&a_body(&pen, 5, &[("north", &f.north, &["north.example:4000"])]),
		&pen,
	);
	f.store.save_record(&root, &five, &verified(&five)).unwrap();

	let six = sign(
		&a_body(&pen, 6, &[("north", &f.north, &["north.example:6000"])]),
		&pen,
	);
	let (base, stub) = stub(
		format!("/f/{}", hex::encode(root)),
		200,
		serde_json::to_string(&six).unwrap(),
	);
	// The box that just answered, asked for its own record — AtBase.
	let candidate = AtBase::new(base).record(&root).unwrap();
	stub.join().unwrap();

	let (record, verdict) = adopt(&root, &f.store, &candidate).unwrap();
	assert_eq!(verdict, Fence::Adopt);
	assert_eq!(record.epoch, 6);
	assert_eq!(f.store.cached(&root).unwrap().record.epoch, 6);

	// An older record from the next contact is refused; the cache stands.
	let four = sign(
		&a_body(&pen, 4, &[("north", &f.north, &["north.example:4000"])]),
		&pen,
	);
	let (record, verdict) = adopt(&root, &f.store, &four).unwrap();
	assert_eq!(verdict, Fence::Behind);
	assert_eq!(record.epoch, 6);
	assert_eq!(f.store.cached(&root).unwrap().record.epoch, 6);
}

#[test]
fn a_directory_steps_to_the_next_base_when_one_answers_nothing() {
	let (_tmp, store) = scratch("bases");
	let pen = a_pen();
	let root = key_of(&pen);
	let signed = sign(
		&a_body(&pen, 1, &[("north", &a_pen(), &["north.example:4000"])]),
		&pen,
	);
	let path = format!("/f/{}", hex::encode(root));
	let (first, first_stub) = stub(path.clone(), 404, String::new());
	let (second, second_stub) = stub(path, 200, serde_json::to_string(&signed).unwrap());

	let booted = boot(&root, &store, &sources(Directory::new(vec![first, second])));
	first_stub.join().unwrap();
	second_stub.join().unwrap();
	assert_eq!(booted.unwrap().record.epoch, 1);
}

#[test]
fn a_404_is_a_status_not_a_record() {
	let root = key_of(&a_pen());
	let (base, stub) = stub(format!("/f/{}", hex::encode(root)), 404, String::new());
	let err = Directory::new(vec![base]).record(&root).unwrap_err();
	stub.join().unwrap();
	match err {
		SourceError::Status { status, .. } => assert_eq!(status, 404),
		other => panic!("a 404 should be a status: {other:?}"),
	}
}

#[test]
fn a_record_file_is_the_json_fed_doc_json_carries() {
	let (tmp, _store) = scratch("file");
	let pen = a_pen();
	let root = key_of(&pen);
	let signed = sign(
		&a_body(&pen, 4, &[("north", &a_pen(), &["north.example:4000"])]),
		&pen,
	);
	let path = tmp.join("doc.json");
	fs::write(&path, serde_json::to_string(&signed).unwrap()).unwrap();
	assert_eq!(File::new(&path).record(&root).unwrap(), signed);

	fs::write(&path, "{ not json").unwrap();
	assert!(matches!(
		File::new(&path).record(&root),
		Err(SourceError::Json { .. })
	));
}

#[test]
fn the_directory_list_is_compiled_in_and_the_env_overrides_it() {
	assert_eq!(bases_from(None), vec!["https://talebox.dev"]);
	assert_eq!(bases_from(Some("http://a:1, http://b:2")), vec![
		"http://a:1",
		"http://b:2"
	]);
	assert!(bases_from(Some("")).is_empty());
	assert!(bases_from(Some("0")).is_empty());
	assert!(bases_from(Some("off")).is_empty());
}

#[test]
fn a_plain_fetcher_refuses_https_by_name() {
	let root = key_of(&a_pen());
	let err = Directory::new(vec!["https://directory.example".into()])
		.record(&root)
		.unwrap_err();
	match err {
		SourceError::NeedsTls { base } => assert_eq!(base, "https://directory.example"),
		other => panic!("https should name TLS: {other:?}"),
	}
}

// ── the reach cache and the roads rule ──────────────────────────────────

#[test]
fn a_card_off_disk_is_verified_and_bounded() {
	let (_tmp, store) = scratch("card_disk");
	let pen = a_pen();
	let north = a_pen();
	let south = a_pen();
	let root = key_of(&pen);
	let signed = sign(
		&a_body(&pen, 1, &[
			("north", &north, &["north.example:4000"]),
			("south", &south, &["south.example:4000"]),
		]),
		&pen,
	);
	let record = verified(&signed);

	let over = signed_card(
		card_of_json_len(key_of(&north), REACH_MAX_BYTES + 1),
		&north,
	);
	let good = a_card(&south, &["south.example:5000"], 9);
	let mut held = BTreeMap::new();
	held.insert(hex::encode(key_of(&north)), &over);
	held.insert(hex::encode(key_of(&south)), &good);
	fs::create_dir_all(store.family_dir(&root)).unwrap();
	fs::write(
		store.reach_path(&root),
		serde_json::to_string(&held).unwrap(),
	)
	.unwrap();

	let cache = ReachCache::open(store.reach_path(&root), &record);
	assert!(
		cache.get(&key_of(&north)).is_none(),
		"over the bound is dropped"
	);
	assert_eq!(cache.get(&key_of(&south)), Some(&good));
}

#[test]
fn a_card_over_the_bound_is_refused_on_the_way_in() {
	let f = one_box("card_bound");
	let over = signed_card(
		card_of_json_len(key_of(&f.north), REACH_MAX_BYTES + 1),
		&f.north,
	);
	let mut cache = ReachCache::open(f.store.reach_path(&f.root), &f.record);
	let err = cache.accept(over, &f.record).unwrap_err();
	assert!(matches!(err, CardError::Reach(ReachError::CardTooBig(_))));
}

#[test]
fn a_card_is_accepted_only_for_a_key_the_record_names() {
	let f = one_box("card_stranger");
	let stranger = a_pen();
	let mut cache = ReachCache::open(f.store.reach_path(&f.root), &f.record);
	let err = cache
		.accept(a_card(&stranger, &["stranger.example:4000"], 9), &f.record)
		.unwrap_err();
	assert!(matches!(err, CardError::NotInRecord { .. }));
	assert!(cache.get(&key_of(&stranger)).is_none());
}

#[test]
fn the_newest_card_wins_and_an_older_one_is_ignored() {
	let f = one_box("card_newest");
	let mut cache = ReachCache::open(f.store.reach_path(&f.root), &f.record);
	assert!(
		cache
			.accept(a_card(&f.north, &["one.example:4000"], 10), &f.record)
			.unwrap()
	);
	assert!(
		!cache
			.accept(a_card(&f.north, &["two.example:4000"], 9), &f.record)
			.unwrap()
	);
	assert_eq!(cache.get(&key_of(&f.north)).unwrap().card.at, vec![
		"one.example:4000"
	]);
	assert!(
		cache
			.accept(a_card(&f.north, &["three.example:4000"], 11), &f.record)
			.unwrap()
	);

	// The winner is what the next open reads back off disk.
	let reopened = ReachCache::open(f.store.reach_path(&f.root), &f.record);
	assert_eq!(reopened.get(&key_of(&f.north)).unwrap().card.at, vec![
		"three.example:4000"
	]);
}

#[test]
fn the_seed_is_dialed_before_the_card_and_a_dead_seed_yields_to_it() {
	// Dialable seeds: a seed nobody can parse is spent by definition, so
	// only a real one can be an untried road ahead of the card.
	let f = one_box_at("roads", &[
		"http://north.example:4000",
		"http://backup.example:4000",
	]);
	let north_key = key_of(&f.north);
	let mut cache = ReachCache::open(f.store.reach_path(&f.root), &f.record);
	cache
		.accept(
			a_card_with(
				&f.north,
				&["http://elsewhere.example:5000"],
				"https://relay.example",
				9,
			),
			&f.record,
		)
		.unwrap();

	// Both seeds are still ahead of the card.
	assert_eq!(roads(&f.record, &cache, &north_key, &[]), vec![
		"http://north.example:4000",
		"http://backup.example:4000"
	]);
	// One seed left: still no card.
	assert_eq!(
		roads(&f.record, &cache, &north_key, &[
			"http://north.example:4000".to_string()
		]),
		vec!["http://backup.example:4000"]
	);
	// Every seed spent: the card, then its relay.
	assert_eq!(
		roads(&f.record, &cache, &north_key, &[
			"http://north.example:4000".to_string(),
			"http://backup.example:4000".to_string(),
		]),
		vec!["http://elsewhere.example:5000", "https://relay.example"]
	);
	// A key the record doesn't name gets nothing, card or no card.
	assert!(roads(&f.record, &cache, &key_of(&a_pen()), &[]).is_empty());
}

#[test]
fn a_blind_or_a_mobile_box_is_not_dialed() {
	for flag in ["blind", "mobile"] {
		let pen = a_pen();
		let north = a_pen();
		let body = a_body(&pen, 1, &[("north", &north, &["north.example:4000"])]);
		let body = body.replace(&format!("{flag} = false"), &format!("{flag} = true"));
		let record = sign(&body, &pen).verify(&key_of(&pen)).unwrap();
		let cache = ReachCache::open(std::env::temp_dir().join("no-reach.json"), &record);
		assert!(
			roads(&record, &cache, &key_of(&north), &[]).is_empty(),
			"a {flag} box"
		);
	}
}

#[test]
fn a_card_whose_only_road_is_its_relay_is_dialed_when_the_seed_is_empty() {
	// North's record entry is the NAT'd shape — no address to seed with —
	// and its card carries no address either: the relay is the only road.
	let f = one_box_at("relay_only", &[]);
	let north_key = key_of(&f.north);
	let mut cache = ReachCache::open(f.store.reach_path(&f.root), &f.record);
	assert!(
		roads(&f.record, &cache, &north_key, &[]).is_empty(),
		"no card is still no road"
	);

	cache
		.accept(
			a_card_with(&f.north, &[], "https://relay.example", 9),
			&f.record,
		)
		.unwrap();
	assert_eq!(roads(&f.record, &cache, &north_key, &[]), vec![
		"https://relay.example"
	]);

	// A road already tried this cycle is not offered again.
	assert!(
		roads(&f.record, &cache, &north_key, &[
			"https://relay.example".to_string()
		])
		.is_empty()
	);
}

// ── the directory's cards, and the dead-seed repair that reads them ────

/// **The directory is asked for the family's cards at the right path.**
/// `GET <base>/f/<hex root>/at` — the stub pins the request line — and the
/// answer is a `Vec<SignedReach>` handed back as bytes (the caller verifies).
#[test]
fn a_directory_answers_the_familys_reach_cards() {
	let f = one_box("cards_fetch");
	let card = a_card(&f.north, &["http://elsewhere.example:5000"], 9);
	let path = format!("/f/{}/at", hex::encode(f.root));
	let (base, handle) = stub(
		path,
		200,
		serde_json::to_string(&vec![card.clone()]).unwrap(),
	);
	assert_eq!(Directory::new(vec![base]).cards(&f.root), vec![card]);
	handle.join().unwrap();
}

/// **A base that holds no cards is stepped past.** A directory that doesn't
/// hold the family (`404`) is a debug line and the next base; a known family
/// with no cards answers `[]`, which is an answer and not a miss; nobody at
/// all is an empty list, never an error.
#[test]
fn a_base_with_no_cards_is_step_past_and_the_next_base_answers() {
	let f = one_box("cards_step");
	let card = a_card(&f.north, &["http://elsewhere.example:5000"], 9);
	let path = format!("/f/{}/at", hex::encode(f.root));

	let (missing, missing_handle) = stub(path.clone(), 404, String::new());
	let (holding, holding_handle) = stub(
		path.clone(),
		200,
		serde_json::to_string(&vec![card.clone()]).unwrap(),
	);
	assert_eq!(
		Directory::new(vec![missing, holding]).cards(&f.root),
		vec![card],
		"the second base answers after the first misses"
	);
	missing_handle.join().unwrap();
	holding_handle.join().unwrap();

	let (empty, empty_handle) = stub(path, 200, "[]".into());
	assert!(Directory::new(vec![empty]).cards(&f.root).is_empty());
	empty_handle.join().unwrap();
}

/// **Cards from a directory fill the cache, but only under the cache's own
/// rules.** A card for a key the record doesn't name is refused by name, an
/// older card never beats the newer one held, and the newest is a road
/// exactly one seed failure away — the dead-seed repair, end to end through
/// the fetch the dialer runs.
#[test]
fn cards_from_a_directory_are_taken_only_for_the_record_and_only_newer() {
	let f = one_box_at("dir_cards", &["http://north.example:4000"]);
	let cell = cell_of(&f);
	let stranger = a_pen();
	let newer = a_card(&f.north, &["http://new.example:4000"], 9);
	let older = a_card(&f.north, &["http://old.example:4000"], 5);
	let foreign = a_card(&stranger, &["http://evil.example:4000"], 99);
	let path = format!("/f/{}/at", hex::encode(f.root));

	// A list carrying a stranger's card with the *highest* `secs` of all:
	// it must be refused by name, and only the named box's card taken.
	let (base, handle) = stub(
		path.clone(),
		200,
		serde_json::to_string(&vec![foreign.clone(), newer.clone()]).unwrap(),
	);
	assert_eq!(
		cell.take_cards(&Directory::new(vec![base])),
		1,
		"the stranger is refused; only north's card moves the cache"
	);
	handle.join().unwrap();

	// The held card is the newer one: an older card never beats it.
	let (base, handle) = stub(
		path,
		200,
		serde_json::to_string(&vec![older.clone()]).unwrap(),
	);
	assert_eq!(
		cell.take_cards(&Directory::new(vec![base])),
		0,
		"an older card never beats the newer one held"
	);
	handle.join().unwrap();

	// And the card it took is a road only once every record seed has failed.
	let spent = vec!["http://north.example:4000".to_string()];
	let plan: Vec<String> = cell.plan(&spent).into_iter().map(|t| t.base).collect();
	assert_eq!(plan, vec!["http://new.example:4000"]);
}

/// **A seed nobody can parse is spent, so the card is the road.** `plan`
/// skips an `at` that doesn't parse, never fatally — and nothing can ever
/// try it either, so it must not hold the box's card back forever. The
/// NAT'd shape with a typo'd seed, not just the empty one.
#[test]
fn an_unparseable_seed_is_spent_and_yields_to_the_card() {
	let f = one_box_at("unparseable_seed", &["north.example:4000"]);
	let cell = cell_of(&f);
	assert!(
		cell.first_target().is_none(),
		"a scheme-less seed is no road"
	);
	cell
		.accept_card(a_card(&f.north, &["http://card.example:5000"], 9))
		.expect("the record names north");
	let plan: Vec<String> = cell.plan(&[]).into_iter().map(|t| t.base).collect();
	assert_eq!(plan, vec!["http://card.example:5000"]);
}

// ── the no-road door: the directory's card is the road ─────────────────

/// **A record that names nowhere to dial, and a directory holding the
/// box's card.** `conn::Config::over` is the boot door; with no road in the
/// record it asks the directory, takes what verifies and re-plans, so the
/// connection stands on the card's address instead of answering `NoRoad` —
/// the box whose peer published a card is reachable.
#[cfg(feature = "conn")]
#[test]
fn a_record_with_no_road_stands_on_the_card_the_directory_holds() {
	let f = one_box_at("no_road_card", &[]);
	let cell = cell_of(&f);
	let card = a_card(&f.north, &["http://card.example:5000"], 9);
	let path = format!("/f/{}/at", hex::encode(f.root));
	let (base, handle) = stub(path, 200, serde_json::to_string(&vec![card]).unwrap());
	let cfg = Config::over_with(
		cell.clone(),
		"/chunk/stream",
		false,
		true,
		&Directory::new(vec![base]),
	)
	.expect("the card's road, not NoRoad");
	assert_eq!(cfg.target.base, "http://card.example:5000");
	assert_eq!(
		cell.first_target().unwrap().base,
		"http://card.example:5000",
		"the plan itself moved, not just the one target"
	);
	handle.join().unwrap();
}

/// **A stranger's card does not open the no-road door.** The cache refuses a
/// card for a key the record doesn't name, so the plan stays empty and the
/// connection is still `NoRoad` — taking a directory's word can never widen
/// the family.
#[cfg(feature = "conn")]
#[test]
fn a_strangers_card_leaves_the_no_road_door_shut() {
	let f = one_box_at("no_road_stranger", &[]);
	let cell = cell_of(&f);
	let stranger = a_pen();
	let card = a_card(&stranger, &["http://evil.example:5000"], 9);
	let path = format!("/f/{}/at", hex::encode(f.root));
	let (base, handle) = stub(path, 200, serde_json::to_string(&vec![card]).unwrap());
	let err = Config::over_with(
		cell,
		"/chunk/stream",
		false,
		true,
		&Directory::new(vec![base]),
	)
	.unwrap_err();
	assert_eq!(err, super::TargetError::NoRoad);
	handle.join().unwrap();
}

/// **No card anywhere, and the sentence says what was tried.** A known
/// family with no cards answers `[]`; the boot door then refuses, and the
/// `NoRoad` sentence names the directory as the road it asked, so the app's
/// screen is not a lie about a record that names no box.
#[cfg(feature = "conn")]
#[test]
fn with_no_card_the_no_road_sentence_names_the_directory() {
	let f = one_box_at("no_road_empty", &[]);
	let path = format!("/f/{}/at", hex::encode(f.root));
	let (base, handle) = stub(path, 200, "[]".into());
	let sentence = Config::over_with(
		cell_of(&f),
		"/chunk/stream",
		false,
		true,
		&Directory::new(vec![base]),
	)
	.unwrap_err()
	.to_string();
	assert!(sentence.contains("record"), "{sentence}");
	assert!(sentence.contains("directory"), "{sentence}");
	handle.join().unwrap();
}

// ── the store's layout and its write rule ───────────────────────────────

#[test]
fn the_layout_is_one_directory_per_root() {
	let (tmp, store) = scratch("layout");
	let root = key_of(&a_pen());
	let hex = hex::encode(root);
	let family = tmp.join("families").join(&hex);
	assert_eq!(store.family_dir(&root), family);
	assert_eq!(store.record_path(&root), family.join("family.json"));
	assert_eq!(store.token_path(&root), family.join("token"));
	assert_eq!(store.journal_path(&root), family.join("journal"));
	assert_eq!(store.cache_path(&root), family.join("cache.json"));
	assert_eq!(store.reach_path(&root), family.join("reach.json"));
	assert_eq!(store.pocket_dir(&root), family.join("pocket"));
	assert_eq!(store.spool_dir(&root), family.join("spool"));
	assert_eq!(store.deletes_path(&root), family.join("deletes.json"));
	assert_eq!(store.media_blobs_dir(&root), family.join("media_blobs"));
	assert_eq!(store.notices_path(&root), family.join("notices.json"));
	assert_eq!(
		store.kurji_cache_path(&root),
		family.join("kurji_cache.json")
	);
	assert_eq!(
		store.tavla_cache_path(&root),
		family.join("tavla_cache.json")
	);
	// The device key is above `families/` — one identity per install.
	assert_eq!(store.device_key_path(), tmp.join("device.key"));
	assert_eq!(store.index_path(), tmp.join("families.json"));
}

#[test]
fn a_write_that_dies_halfway_leaves_the_old_record_whole() {
	let f = one_box("torn");
	f.store.save_record(&f.root, &f.signed, &f.record).unwrap();
	let path = f.store.record_path(&f.root);
	let err = store::write_atomic_with(&path, |file| {
		file.write_all(b"{\"doc\": \"half")?;
		Err(io::Error::other("the write died"))
	})
	.unwrap_err();
	assert!(matches!(err, StoreError::Io { .. }));
	assert_eq!(f.store.cached(&f.root).unwrap().record, f.record);
	assert!(
		!store::tmp_path(&path).exists(),
		"the half-written tmp is gone"
	);
}

#[test]
fn a_leftover_from_a_killed_write_is_never_read() {
	let f = one_box("leftover");
	f.store.save_record(&f.root, &f.signed, &f.record).unwrap();
	let tmp = store::tmp_path(&f.store.record_path(&f.root));
	fs::write(&tmp, "{\"doc\":\"stale bytes\"").unwrap();
	assert_eq!(f.store.cached(&f.root).unwrap().record, f.record);
}

#[test]
fn the_index_remembers_the_family_and_which_one_is_active() {
	let (_tmp, store) = scratch("index");
	let a = key_of(&a_pen());
	let b = key_of(&a_pen());
	assert!(store.active().is_none());
	let first = store.switch(&a).unwrap();
	assert_eq!(first.name, family_name(&a));
	assert_eq!(store.active().unwrap().root, a);
	store.switch(&b).unwrap();
	assert_eq!(store.active().unwrap().root, b);
	// Switching back moves it to the front of the choice, even in the same
	// second, and the list keeps both.
	store.switch(&a).unwrap();
	assert_eq!(store.active().unwrap().root, a);
	assert_eq!(store.families().len(), 2);
	// A corrupt index heals to empty rather than wedging.
	fs::write(store.index_path(), "not json").unwrap();
	assert!(store.families().is_empty());
	store.switch(&b).unwrap();
	assert_eq!(store.active().unwrap().root, b);
}

#[test]
fn every_refusal_speaks_a_sentence() {
	let json = serde_json::from_str::<SignedRecord>("{ not json").unwrap_err();
	for err in [
		SourceError::NoBase,
		SourceError::NeedsTls {
			base: "https://d.example".into(),
		},
		SourceError::Transport {
			base: "http://d.example".into(),
			detail: "refused".into(),
		},
		SourceError::Status {
			base: "http://d.example".into(),
			status: 404,
		},
		SourceError::Json {
			at: "/tmp/doc.json".into(),
			err: json,
		},
		SourceError::File {
			path: PathBuf::from("/nope"),
			err: io::Error::from(io::ErrorKind::NotFound),
		},
	] {
		let sentence = err.to_string();
		assert!(sentence.ends_with('.'), "not a sentence: {sentence}");
		assert!(
			sentence.len() > 20,
			"too terse to be a sentence: {sentence}"
		);
	}

	let store_err = StoreError::Io {
		path: PathBuf::from("/nope"),
		err: io::Error::from(io::ErrorKind::PermissionDenied),
	};
	assert!(store_err.to_string().ends_with('.'));

	let card_err = CardError::NotInRecord { key: [7u8; 32] };
	assert!(card_err.to_string().ends_with('.'));

	let nowhere = BootError::Nowhere { behind: Vec::new() };
	assert_eq!(
		nowhere.to_string(),
		"I have your key but nowhere to ask for it yet. Ask your admin for the invite \
		 link, or the box's address."
	);
}
