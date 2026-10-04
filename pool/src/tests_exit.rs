//! The exit hatch, exercised the way a recovery would exercise it.

use std::{fs, path::Path};

use crate::{
	Budget, Pool, PoolError, SECS_IN_DAY,
	exit::{
		ARCHIVE_FORMAT, DrillOptions, ExportOptions, INDEX_FILE, ImportOptions, Index,
		README_FILE, drill, export, human_bytes, import, materialize, parse_as_of, stamp,
		verify,
	},
	head::{Applied, HEAD_FORMAT, Head, NodeKey},
	seal::Address,
	tests::TmpDir,
	tree,
};

/// A throwaway workspace, one per test. Removes itself unless the test
/// failed — see [`TmpDir`].
fn tmp(test: &str) -> TmpDir { TmpDir::new("exit", test) }

/// A pool plus the folder holding it and its keys.
fn pool(test: &str) -> (Pool, TmpDir) {
	let dir = tmp(test);
	(open(&dir), dir)
}

fn open(dir: &Path) -> Pool {
	Pool::open_at(
		dir.join("pool"),
		&dir.join("keys/family.k"),
		&dir.join("keys/node.k"),
	)
	.unwrap()
}

/// The pool's own DB-graph fixture, minus the trailing comma: `--decrypt`
/// only calls a dataset JSON if it actually parses as JSON, and a service's
/// dump does.
fn dbish(records: usize, seed: u64) -> Vec<u8> {
	let mut x = seed | 1;
	let mut out = String::from("[\n");
	for i in 0..records {
		x ^= x << 13;
		x ^= x >> 7;
		x ^= x << 17;
		let y = x.rotate_left(19);
		let comma = if i + 1 < records { "," } else { "" };
		out.push_str(&format!(
			"\t{{\"id\":{i},\"v\":\"{x:016x}{y:016x}\"}}{comma}\n"
		));
	}
	out.push_str("]\n");
	out.into_bytes()
}

/// A folder dataset: the photos-in-folders shape media will seal.
fn album() -> Vec<u8> {
	tree::pack(&[
		(
			"2019/summer/IMG_0041.jpg".into(),
			b"not really a jpeg".to_vec(),
		),
		("2019/summer/IMG_0042.jpg".into(), dbish(200, 61)),
		(
			"2021/birthday/cake.png".into(),
			b"not really a png".to_vec(),
		),
	])
	.unwrap()
}

#[test]
fn a_sealed_export_verifies_with_no_keys() {
	let (pool, dir) = pool("keyless_verify");
	let data = dbish(4_000, 71);
	pool.snapshot("chunk", &data, &Budget::unlimited()).unwrap();
	pool
		.snapshot("media", &album(), &Budget::unlimited())
		.unwrap();

	let kit = dir.join("family.tale");
	let exported = export(&pool, &ExportOptions {
		out: kit.clone(),
		..Default::default()
	})
	.unwrap();
	assert_eq!(exported.datasets.len(), 2);
	assert!(exported.blobs_written > 2);

	// The archive carries no key material at all — that is what makes the
	// next line true on a machine that has never seen this family.
	for name in ["family.k", "node.k", "secret.k"] {
		assert!(!kit.join(name).exists(), "{name} must not be in an archive");
	}
	drop(pool);

	// No Pool, no key paths, no `keys/` folder: a path and nothing else.
	let report = verify(&kit).unwrap();
	assert!(report.ok, "{report}");
	assert_eq!(report.format, ARCHIVE_FORMAT);
	assert_eq!(report.corrupt, vec![]);
	assert_eq!(report.missing, vec![]);
	assert_eq!(report.heads.len(), 2);
	assert!(report.heads.iter().all(|h| h.problem.is_none()));
	assert!(report.bytes > 0);

	// …and it says what it does and does not prove, in its own output
	let text = report.to_string();
	assert!(text.contains("VERIFIED"), "{text}");
	assert!(text.contains("no keys were needed"), "{text}");
	assert!(text.contains("not a trust root"), "{text}");
	assert!(
		text.contains("per-dataset consistent, never transactional"),
		"{text}"
	);
}

#[test]
fn export_import_into_a_fresh_pool_round_trips() {
	let (source, dir) = pool("round_trip");
	let chunk = dbish(6_000, 73);
	source
		.snapshot("chunk", &chunk, &Budget::unlimited())
		.unwrap();
	source
		.snapshot("media", &album(), &Budget::unlimited())
		.unwrap();

	let kit = dir.join("family.tale");
	export(&source, &ExportOptions {
		out: kit.clone(),
		..Default::default()
	})
	.unwrap();

	// Blank hardware: an empty pool folder. The keys come back first —
	// that is the recovery ceremony, and it is why escrow object #0 exists.
	let blank = tmp("round_trip_blank");
	fs::create_dir_all(blank.join("keys")).unwrap();
	for key in ["family.k", "node.k"] {
		fs::copy(dir.join("keys").join(key), blank.join("keys").join(key)).unwrap();
	}
	let fresh = open(&blank);
	assert!(
		fresh.datasets().unwrap().is_empty(),
		"the pool starts empty"
	);

	let report = import(&fresh, &ImportOptions {
		kit: kit.clone(),
		..Default::default()
	})
	.unwrap();
	assert_eq!(report.heads_accepted.len(), 2);
	assert_eq!(report.heads_refused, vec![]);
	assert!(report.blobs_added > 2);
	assert_eq!(report.blobs_present, 0);

	assert_eq!(fresh.restore("chunk").unwrap(), chunk, "byte-identical");
	assert_eq!(fresh.restore("media").unwrap(), album());
	assert_eq!(fresh.high_water("chunk").unwrap().seq, 1);

	// Re-importing the same kit is a no-op, not a rewind and not a duplicate
	let again = import(&fresh, &ImportOptions {
		kit,
		..Default::default()
	})
	.unwrap();
	assert_eq!(again.blobs_added, 0);
	assert_eq!(again.heads_accepted, vec![]);
	assert_eq!(again.heads_present, 2);
}

#[test]
fn a_kit_from_a_stranger_is_refused_until_the_keys_come_back() {
	let (source, dir) = pool("stranger_kit");
	source
		.snapshot("chunk", b"a graph", &Budget::unlimited())
		.unwrap();
	let kit = dir.join("family.tale");
	export(&source, &ExportOptions {
		out: kit.clone(),
		..Default::default()
	})
	.unwrap();

	// A pool that minted its own keys: the blobs land (they are content-
	// addressed and harmless), the heads do not, and the refusal says why.
	let blank = tmp("stranger_kit_blank");
	let other = open(&blank);
	let report = import(&other, &ImportOptions {
		kit,
		..Default::default()
	})
	.unwrap();
	assert!(report.blobs_added > 0);
	assert_eq!(report.heads_accepted, vec![]);
	assert_eq!(report.heads_refused.len(), 1);
	assert!(
		report.heads_refused[0]
			.reason
			.contains("Restore the node key"),
		"{}",
		report.heads_refused[0].reason
	);
	assert!(other.latest_head("chunk").unwrap().is_none());
}

#[test]
fn re_exporting_an_unchanged_pool_appends_nothing() {
	let (pool, dir) = pool("incremental");
	let data = dbish(40_000, 79);
	pool.snapshot("chunk", &data, &Budget::unlimited()).unwrap();
	let kit = dir.join("family.tale");
	let opts = ExportOptions {
		out: kit.clone(),
		..Default::default()
	};

	let first = export(&pool, &opts).unwrap();
	assert!(first.blobs_written > 1);
	assert_eq!(first.blobs_present, 0);

	let second = export(&pool, &opts).unwrap();
	assert_eq!(second.blobs_written, 0, "nothing changed, nothing appended");
	assert_eq!(second.bytes_written, 0);
	assert_eq!(second.blobs_present, first.blobs_written);
	assert!(verify(&kit).unwrap().ok);

	// One small edit costs one or two chunks, not the archive again
	let mut edited = data.clone();
	edited.splice(
		data.len() / 2..data.len() / 2,
		br#"	{"id":999999,"v":"an edit"},"#.iter().copied(),
	);
	pool
		.snapshot("chunk", &edited, &Budget::unlimited())
		.unwrap();
	let third = export(&pool, &opts).unwrap();
	assert!(
		third.blobs_written <= 4,
		"an edit appended {} blobs",
		third.blobs_written
	);
	assert!(third.blobs_present > 10);

	// Both heads are in the archive now, and both still verify
	let report = verify(&kit).unwrap();
	assert!(report.ok, "{report}");
	assert_eq!(report.heads.len(), 2);
}

/// **A kit carries the live blobs no head reaches.** A registered mark
/// source's manifests and every chunk of them ride the export, or a
/// restore of the records finds their bytes nowhere.
#[test]
fn an_export_carries_the_bytes_a_mark_source_registers() {
	let (pool, dir) = pool("marks_export");
	pool
		.snapshot("chunk", &dbish(1_000, 98), &Budget::unlimited())
		.unwrap();
	let plain = dbish(30_000, 99);
	let (manifest, _) = pool
		.seal_file("kurji", plain.as_slice(), &Budget::unlimited())
		.unwrap();
	let marked = pool.expand_marks(vec![manifest]).unwrap();
	assert!(marked.len() > 1, "a manifest and its chunks");
	pool.set_mark_source(std::sync::Arc::new(crate::tests::FakeMarks(vec![manifest])));

	let kit = dir.join("family.tale");
	let report = export(&pool, &ExportOptions {
		out: kit.clone(),
		..Default::default()
	})
	.unwrap();
	assert_eq!(report.marks, marked.len(), "every mark packed");
	assert!(verify(&kit).unwrap().ok);

	// …and the archive really holds every address, manifest and chunks both.
	let index = Index::read(&kit.join(INDEX_FILE)).unwrap();
	let held: std::collections::HashSet<Address> =
		index.blobs.iter().map(|blob| blob.address).collect();
	for address in &marked {
		assert!(held.contains(address), "{address} wasn't packed");
	}
}

#[test]
fn a_flipped_byte_in_an_archive_is_named() {
	let (pool, dir) = pool("flipped");
	let data = dbish(4_000, 83);
	let (head, _) = pool.snapshot("chunk", &data, &Budget::unlimited()).unwrap();
	let kit = dir.join("family.tale");
	export(&pool, &ExportOptions {
		out: kit.clone(),
		..Default::default()
	})
	.unwrap();
	assert!(verify(&kit).unwrap().ok);

	let victim = pool.manifest_of(&head).unwrap().chunks[1];
	let hex = victim.to_hex();
	let path = kit
		.join("blobs")
		.join(&hex[0..2])
		.join(&hex[2..4])
		.join(&hex);
	let mut bytes = fs::read(&path).unwrap();
	bytes[42] ^= 0x01;
	fs::write(&path, &bytes).unwrap();

	let report = verify(&kit).unwrap();
	assert!(!report.ok);
	assert_eq!(report.corrupt, vec![victim]);
	assert!(report.to_string().contains(&hex), "the address is named");
	assert!(report.to_string().contains("FAILED"));

	// …and nothing imports out of a kit that doesn't check out
	let blank = tmp("flipped_blank");
	let fresh = open(&blank);
	assert!(matches!(
		import(&fresh, &ImportOptions {
			kit: kit.clone(),
			..Default::default()
		}),
		Err(PoolError::Refused(_))
	));
	assert!(fresh.store().addresses().unwrap().is_empty());

	// A blob deleted outright is missing, not corrupt — a different remedy
	fs::remove_file(&path).unwrap();
	let report = verify(&kit).unwrap();
	assert_eq!(report.missing, vec![victim]);
	assert_eq!(report.corrupt, vec![]);
}

#[test]
fn an_archive_from_the_future_is_refused_clearly() {
	let (pool, dir) = pool("future_archive");
	pool
		.snapshot("chunk", b"a graph", &Budget::unlimited())
		.unwrap();
	let kit = dir.join("family.tale");
	export(&pool, &ExportOptions {
		out: kit.clone(),
		..Default::default()
	})
	.unwrap();

	let index_path = kit.join(INDEX_FILE);
	let mut index = Index::read(&index_path).unwrap();
	index.format = ARCHIVE_FORMAT + 1;
	index.write(&index_path).unwrap();

	let err = verify(&kit).unwrap_err();
	assert_eq!(err, PoolError::FromTheFuture {
		what: "archive",
		found: ARCHIVE_FORMAT + 1,
		understood: ARCHIVE_FORMAT,
	});
	assert!(
		err.to_string().contains("upgrade first"),
		"a refusal, with a remedy: {err}"
	);

	// Re-exporting into it stops at the same door, before writing a byte
	assert!(matches!(
		export(&pool, &ExportOptions {
			out: kit,
			..Default::default()
		}),
		Err(PoolError::FromTheFuture { .. })
	));
}

#[test]
fn as_of_picks_the_head_at_or_before_the_instant() {
	let (pool, dir) = pool("as_of");
	let node = NodeKey::load_or_mint(&dir.join("keys/node.k")).unwrap();
	let now = crate::now_secs();

	// Three snapshots, backdated: 10 days, 5 days, today
	let versions = [dbish(300, 101), dbish(400, 103), dbish(500, 107)];
	let mut manifests = vec![];
	for data in &versions {
		let (head, _) = pool.snapshot("chunk", data, &Budget::unlimited()).unwrap();
		manifests.push(head.head.manifest);
	}
	for (i, secs) in [now - 10 * SECS_IN_DAY, now - 5 * SECS_IN_DAY, now]
		.into_iter()
		.enumerate()
	{
		let path = pool
			.root()
			.join("heads/chunk")
			.join(format!("{:020}.json", i + 1));
		fs::write(
			&path,
			serde_json::to_string(&node.sign(Head {
				format: HEAD_FORMAT,
				dataset: "chunk".into(),
				manifest: manifests[i],
				seq: i as u64 + 1,
				secs,
				key_epoch: 0,
				applied: Applied::default(),
			}))
			.unwrap(),
		)
		.unwrap();
	}

	let at = |secs: u64| {
		let out = dir.join(format!("cut_{secs}"));
		let report = materialize(&pool, &ExportOptions {
			out: out.clone(),
			as_of_secs: Some(secs),
			decrypt: true,
			..Default::default()
		})
		.unwrap();
		(report.datasets.first().map(|d| d.seq), out)
	};

	assert_eq!(
		at(now - 7 * SECS_IN_DAY).0,
		Some(1),
		"only the oldest is in"
	);
	assert_eq!(at(now - SECS_IN_DAY).0, Some(2));
	assert_eq!(at(now + 1).0, Some(3));
	assert_eq!(
		at(now - 30 * SECS_IN_DAY).0,
		None,
		"nothing had happened yet"
	);

	// The cut is the state at that instant, byte for byte
	let (_, out) = at(now - SECS_IN_DAY);
	assert_eq!(fs::read(out.join("chunk.json")).unwrap(), versions[1]);

	// A sealed cut says which instant it was, so an archive can explain
	// itself years later
	let kit = dir.join("cut.tale");
	export(&pool, &ExportOptions {
		out: kit.clone(),
		as_of_secs: Some(now - SECS_IN_DAY),
		..Default::default()
	})
	.unwrap();
	let report = verify(&kit).unwrap();
	assert!(report.ok, "{report}");
	assert_eq!(report.as_of_secs, Some(now - SECS_IN_DAY));
	assert_eq!(report.heads.len(), 1);
	assert_eq!(report.heads[0].seq, 2);
}

#[test]
fn a_materialized_export_is_ordinary_files() {
	let (pool, dir) = pool("materialized");
	let chunk = dbish(2_000, 109);
	pool
		.snapshot("chunk", &chunk, &Budget::unlimited())
		.unwrap();
	pool
		.snapshot("media", &album(), &Budget::unlimited())
		.unwrap();
	pool
		.snapshot("blobby", &[0xffu8; 4096], &Budget::unlimited())
		.unwrap();

	let out = dir.join("exit");
	let report = materialize(&pool, &ExportOptions {
		out: out.clone(),
		decrypt: true,
		..Default::default()
	})
	.unwrap();
	assert_eq!(report.datasets.len(), 3);

	// A JSON DB is JSON, byte for byte — not a re-serialization of it
	assert_eq!(fs::read(out.join("chunk.json")).unwrap(), chunk);
	assert_eq!(
		fs::read(out.join("chunk.json")).unwrap(),
		pool.restore("chunk").unwrap()
	);
	// Anything that isn't JSON keeps its bytes and says so in its name
	assert_eq!(fs::read(out.join("blobby.bin")).unwrap(), vec![
		0xffu8;
		4096
	]);
	// A folder dataset is photos in folders, with the names they had
	assert_eq!(
		fs::read(out.join("media/2019/summer/IMG_0041.jpg")).unwrap(),
		b"not really a jpeg"
	);
	assert_eq!(
		fs::read(out.join("media/2019/summer/IMG_0042.jpg")).unwrap(),
		dbish(200, 61)
	);
	assert!(out.join("media/2021/birthday/cake.png").is_file());

	// Nothing sealed came along
	assert!(!out.join(INDEX_FILE).exists());
	assert!(!out.join("blobs").exists());

	// And a plain-text note explaining what the human is looking at
	let readme = fs::read_to_string(out.join(README_FILE)).unwrap();
	assert!(readme.contains("binary left in the world"), "{readme}");
	assert!(readme.contains("chunk"), "{readme}");
	assert!(
		readme.contains("per-dataset consistent, never transactional"),
		"{readme}"
	);
}

#[test]
fn import_refuses_a_head_that_would_rewind_the_high_water() {
	let (source, dir) = pool("rewind");
	let old = dbish(1_000, 113);
	source
		.snapshot("chunk", &old, &Budget::unlimited())
		.unwrap();

	// A kit cut a while ago: it holds seq 1 only
	let kit = dir.join("old.tale");
	export(&source, &ExportOptions {
		out: kit.clone(),
		..Default::default()
	})
	.unwrap();

	// The pool has moved on twice since
	let new = dbish(1_200, 127);
	source
		.snapshot("chunk", &new, &Budget::unlimited())
		.unwrap();
	source
		.snapshot("chunk", &new, &Budget::unlimited())
		.unwrap();
	assert_eq!(source.high_water("chunk").unwrap().seq, 3);
	// …and retention has since dropped the head the kit carries, which is the
	// only way a rewind could look plausible to the pool
	source.heads().forget("chunk", 1).unwrap();

	// Importing the old kit must not walk the dataset backwards
	let report = import(&source, &ImportOptions {
		kit,
		..Default::default()
	})
	.unwrap();
	assert_eq!(report.heads_accepted, vec![]);
	assert_eq!(report.heads_refused.len(), 1);
	assert_eq!(report.heads_refused[0].seq, 1);
	assert!(
		report.heads_refused[0]
			.reason
			.contains("not above the high-water"),
		"{}",
		report.heads_refused[0].reason
	);
	assert_eq!(source.high_water("chunk").unwrap().seq, 3);
	assert_eq!(
		source.restore("chunk").unwrap(),
		new,
		"still the newer graph"
	);
	assert!(report.to_string().contains("1 refused"));
}

#[test]
fn a_drill_prints_what_you_would_get_back() {
	let (pool, dir) = pool("drill");
	let chunk = dbish(3_000, 131);
	pool
		.snapshot("chunk", &chunk, &Budget::unlimited())
		.unwrap();
	pool
		.snapshot("media", &album(), &Budget::unlimited())
		.unwrap();
	let kit = dir.join("family.tale");
	export(&pool, &ExportOptions {
		out: kit.clone(),
		..Default::default()
	})
	.unwrap();

	let report = drill(&DrillOptions {
		kit: kit.clone(),
		into: Some(dir.join("rehearsal")),
		family: dir.join("keys/family.k"),
		node: dir.join("keys/node.k"),
		sample: 4,
	})
	.unwrap();

	// It ran the real restore path, not a reading of the index
	assert!(report.verify.ok);
	assert_eq!(report.import.heads_accepted.len(), 2);
	assert_eq!(report.datasets.len(), 2);
	assert_eq!(report.files, 4, "one JSON plus three photos");
	assert!(report.bytes > chunk.len() as u64);
	assert_eq!(
		fs::read(report.files_at.join("chunk.json")).unwrap(),
		chunk,
		"the drill's output is the actual data"
	);

	let text = report.to_string();
	for expected in [
		"chunk",
		"media",
		"2019/summer/IMG_0041.jpg",
		"head 1, sealed",
		"total    4 file(s)",
		"restored into",
		"3 file(s),",
		"looking like your life",
		"per-dataset consistent, never transactional",
		// The rehearsal is plaintext and it is big; say so, and say where
		"When you",
		"delete",
	] {
		assert!(
			text.contains(expected),
			"drill output is missing '{expected}':\n{text}"
		);
	}

	// A drill needs the family's keys — that is half of what it rehearses
	assert!(matches!(
		drill(&DrillOptions {
			kit: kit.clone(),
			into: Some(dir.join("rehearsal2")),
			family: dir.join("keys/nope.k"),
			node: dir.join("keys/node.k"),
			..Default::default()
		}),
		Err(PoolError::NotFound(_))
	));
	// …and it starts from nothing
	assert!(
		drill(&DrillOptions {
			kit: kit.clone(),
			into: Some(dir.join("rehearsal")),
			family: dir.join("keys/family.k"),
			node: dir.join("keys/node.k"),
			..Default::default()
		})
		.is_err()
	);

	// Nobody said where: beside the kit, never in a RAM-backed temp dir.
	// A drill materializes the whole estate in the clear, so the default
	// has to land where an estate's worth of bytes already fits.
	let fallback = crate::exit::drill_into(&kit);
	assert_eq!(fallback.parent(), kit.parent());
	// The old default dropped it straight into the temp root, which on a
	// box with a tmpfs `/tmp` is the estate copied into RAM
	assert_ne!(
		fallback.parent(),
		Some(std::env::temp_dir().as_path()),
		"a drill must not default into the temp root"
	);
	let name = fallback.file_name().unwrap().to_string_lossy().into_owned();
	assert!(
		name.starts_with("family.drill-") && name.len() > "family.drill-".len(),
		"the rehearsal should name the day it happened, got {name:?}"
	);

	let report = drill(&DrillOptions {
		kit,
		into: None,
		family: dir.join("keys/family.k"),
		node: dir.join("keys/node.k"),
		..Default::default()
	})
	.unwrap();
	assert_eq!(report.into, fallback, "the default is what it used");
	assert!(report.files_at.starts_with(&fallback));
}

#[test]
fn a_dataset_filter_packs_only_that_dataset() {
	let (pool, dir) = pool("filter");
	pool
		.snapshot("chunk", &dbish(1_000, 137), &Budget::unlimited())
		.unwrap();
	pool
		.snapshot("media", &album(), &Budget::unlimited())
		.unwrap();

	let kit = dir.join("chunk.tale");
	let report = export(&pool, &ExportOptions {
		out: kit.clone(),
		datasets: vec!["chunk".into()],
		..Default::default()
	})
	.unwrap();
	assert_eq!(report.datasets.len(), 1);
	assert_eq!(report.datasets[0].dataset, "chunk");

	let verified = verify(&kit).unwrap();
	assert!(verified.ok, "{verified}");
	assert_eq!(verified.heads.len(), 1);

	// A dataset that isn't there is an error, not an empty archive
	assert!(matches!(
		export(&pool, &ExportOptions {
			out: dir.join("nope.tale"),
			datasets: vec!["ghost".into()],
			..Default::default()
		}),
		Err(PoolError::NotFound(_))
	));
}

#[test]
fn an_index_that_lies_about_its_contents_fails() {
	let (pool, dir) = pool("lying_index");
	pool
		.snapshot("chunk", &dbish(500, 139), &Budget::unlimited())
		.unwrap();
	let kit = dir.join("family.tale");
	export(&pool, &ExportOptions {
		out: kit.clone(),
		..Default::default()
	})
	.unwrap();

	// A head the index doesn't know about
	let index_path = kit.join(INDEX_FILE);
	let mut index = Index::read(&index_path).unwrap();
	index.heads.clear();
	index.write(&index_path).unwrap();
	let report = verify(&kit).unwrap();
	assert!(!report.ok);
	assert!(
		report
			.index_mismatch
			.iter()
			.any(|m| m.contains("not in the index")),
		"{report}"
	);

	// A blob the index claims but nobody has
	export(&pool, &ExportOptions {
		out: kit.clone(),
		..Default::default()
	})
	.unwrap();
	let mut index = Index::read(&index_path).unwrap();
	let ghost = Address::of(b"never sealed");
	index.blobs.push(crate::exit::IndexBlob {
		address: ghost,
		bytes: 11,
	});
	index.write(&index_path).unwrap();
	let report = verify(&kit).unwrap();
	assert_eq!(report.missing, vec![ghost]);
	assert!(!report.ok);
}

#[test]
fn a_tree_is_a_folder_and_refuses_to_escape_one() {
	let packed = album();
	assert!(tree::is_tree(&packed));
	assert!(!tree::is_tree(b"{\"json\":true}"));

	let (header, _) = tree::header_of(&packed).unwrap();
	assert_eq!(header.format, tree::TREE_FORMAT);
	assert_eq!(header.files.len(), 3);
	assert_eq!(header.files[0].path, "2019/summer/IMG_0041.jpg", "sorted");

	let dir = tmp("tree");
	let written = tree::unpack_into(&packed, &dir.join("out")).unwrap();
	assert_eq!(written.len(), 3);
	assert_eq!(
		fs::read(dir.join("out/2021/birthday/cake.png")).unwrap(),
		b"not really a png"
	);

	// Packing a real folder back gives the same bytes: deterministic, so
	// re-sealing an unchanged album costs nothing
	assert_eq!(tree::pack_dir(&dir.join("out")).unwrap(), packed);

	// An archive is a thing you receive; it does not get to pick where a
	// byte lands.
	for hostile in ["../escape", "/etc/passwd", "a/../../b", ""] {
		assert!(
			tree::pack(&[(hostile.into(), b"x".to_vec())]).is_err(),
			"'{hostile}' should not pack"
		);
	}
}

/// **The folder path end to end, streamed (TO_FIX #1):** a folder seals
/// through `pack_dir_reader` → `snapshot_reader` and restores through
/// `restore_head_reader` → `unpack_reader`, never whole in memory — and
/// lands on the same manifest and the same files as the buffered path.
#[test]
fn a_folder_seals_and_restores_as_a_stream() {
	let (pool, dir) = pool("stream_tree");
	let src = dir.join("src");
	tree::unpack_into(&album(), &src).unwrap();

	let (head, _) = pool
		.snapshot_reader(
			"media",
			tree::pack_dir_reader(&src).unwrap(),
			&Budget::unlimited(),
		)
		.unwrap();
	// The buffered pack of the same folder seals to the same manifest…
	let (again, stats) = pool
		.snapshot(
			"media_buffered",
			&tree::pack_dir(&src).unwrap(),
			&Budget::unlimited(),
		)
		.unwrap();
	assert_eq!(again.head.manifest, head.head.manifest);
	assert_eq!(stats.new_chunks, 0, "every chunk was a dedup hit");

	// …and the streamed restore is the very files that went in.
	let out = dir.join("out");
	let written =
		tree::unpack_reader(pool.restore_head_reader(&head).unwrap(), &out).unwrap();
	assert_eq!(written.len(), 3);
	assert_eq!(tree::pack_dir(&out).unwrap(), album());
}

#[test]
fn a_forged_tree_header_cannot_escape_the_output_folder() {
	// `pack` refuses hostile paths on the way in, so forge the header by
	// hand — the blob a restore unpacks is a thing you *receive*, and the
	// way-out check at `unpack_into` is the one that matters.
	let dir = tmp("hostile_tree");
	let header = br#"{"format":1,"files":[{"path":"../escape","len":1}]}"#;
	let mut blob = Vec::new();
	blob.extend_from_slice(tree::TREE_MAGIC);
	blob.extend_from_slice(&(header.len() as u64).to_le_bytes());
	blob.extend_from_slice(header);
	blob.push(b'x');
	assert!(tree::is_tree(&blob));

	let err = tree::unpack_into(&blob, &dir.join("out")).unwrap_err();
	assert!(matches!(err, PoolError::Format(_)), "{err}");
	assert!(err.to_string().contains("../escape"), "{err}");
	assert!(
		!dir.join("escape").exists(),
		"nothing may land outside the output folder"
	);
}

#[test]
fn a_torn_index_refuses_with_the_one_line_fix() {
	let (pool, dir) = pool("torn_index");
	pool
		.snapshot("chunk", &dbish(300, 149), &Budget::unlimited())
		.unwrap();
	let kit = dir.join("family.tale");
	export(&pool, &ExportOptions {
		out: kit.clone(),
		..Default::default()
	})
	.unwrap();

	// A torn write: half a JSON object where the index was
	fs::write(
		kit.join(INDEX_FILE),
		&b"{\"format\":1,\"kind\":\"sealed\""[..],
	)
	.unwrap();

	// Re-export refuses — and tells the human what to do about it, because
	// the index is derived and the blobs beside it are fine
	let err = export(&pool, &ExportOptions {
		out: kit.clone(),
		..Default::default()
	})
	.unwrap_err();
	let text = err.to_string();
	assert!(text.contains("index"), "{text}");
	assert!(
		text.contains("export again"),
		"the refusal must say the one-line fix: {text}"
	);

	// `verify` hits the same wall with the same advice
	let err = verify(&kit).unwrap_err();
	assert!(err.to_string().contains("export again"), "{err}");

	// …and the fix works: move the index away, export, verified again
	fs::remove_file(kit.join(INDEX_FILE)).unwrap();
	export(&pool, &ExportOptions {
		out: kit.clone(),
		..Default::default()
	})
	.unwrap();
	assert!(verify(&kit).unwrap().ok);
}

#[test]
fn verify_reports_a_stray_head_file_instead_of_aborting() {
	let (pool, dir) = pool("stray_head");
	pool
		.snapshot("chunk", &dbish(300, 151), &Budget::unlimited())
		.unwrap();
	let kit = dir.join("family.tale");
	export(&pool, &ExportOptions {
		out: kit.clone(),
		..Default::default()
	})
	.unwrap();

	// A live pool rsync'd over the archive drops its high-water file in
	fs::write(
		kit.join("heads/chunk/high.json"),
		br#"{"seq":1,"key_epoch":0}"#,
	)
	.unwrap();
	let report = verify(&kit).expect("a stray file is a finding, not an abort");
	assert!(!report.ok);
	assert!(
		report
			.heads_unreadable
			.iter()
			.any(|p| p.contains("high.json")),
		"{report}"
	);
	assert!(report.to_string().contains("PROBLEM"), "{report}");

	// A corrupt escrow envelope is itemized the same way
	fs::remove_file(kit.join("heads/chunk/high.json")).unwrap();
	fs::write(kit.join("escrow.json"), b"not an envelope").unwrap();
	let report = verify(&kit).expect("a corrupt envelope is a finding, not an abort");
	assert!(!report.ok);
	assert!(
		report.problems.iter().any(|p| p.contains("escrow.json")),
		"{report}"
	);
}

/// **"The blobs are intact" and "the heads could not be read" are two
/// different facts, and the report says both.** A format-1/2 head fails the
/// full parse with `missing field \`ops\``; the old summary printed "N blobs,
/// 0 missing" beside it and a reader concluded the pool was fine. Now the
/// head is refused by version, counted on its own line, next to the blobs.
#[test]
fn verify_says_both_the_blobs_are_intact_and_the_heads_were_not_read() {
	let (pool, dir) = pool("verify_old_head");
	pool
		.snapshot("chunk", &dbish(2_000, 163), &Budget::unlimited())
		.unwrap();
	let kit = dir.join("family.tale");
	export(&pool, &ExportOptions {
		out: kit.clone(),
		..Default::default()
	})
	.unwrap();

	// An older layout beside the real head: `applied` with no `ops`, which is
	// what serde calls "missing field `ops`" before any version check.
	let old = format!(
		r#"{{"head":{{"format":{},"dataset":"chunk","manifest":"{}","seq":2,"secs":{},"epoch":0,"applied":{{"marks":{{}}}}}},"node":"{}","sig":"{}"}}"#,
		HEAD_FORMAT - 1,
		Address::of(b"an old snapshot"),
		crate::now_secs(),
		hex::encode([0u8; 32]),
		hex::encode([0u8; 64]),
	);
	fs::write(kit.join("heads/chunk/00000000000000000002.json"), &old).unwrap();
	let full = serde_json::from_str::<crate::head::SignedHead>(&old).unwrap_err();
	assert!(full.to_string().contains("ops"), "{full}");

	let report = verify(&kit).unwrap();
	assert!(!report.ok);
	assert_eq!(report.heads.len(), 1, "the real head read");
	assert_eq!(report.heads_unreadable.len(), 1, "{report}");
	assert!(
		report.heads_unreadable[0].contains("older"),
		"a version question, not corruption: {report}"
	);
	assert_eq!(report.missing, vec![], "the blobs are intact");
	let text = report.to_string();
	assert!(text.contains("0 missing"), "the blob line: {text}");
	assert!(
		text.contains("heads  1 read, 1 not read"),
		"the head line says both facts: {text}"
	);
	assert!(text.contains("FAILED"), "{text}");
}

#[test]
fn an_as_of_cut_names_what_it_left_out() {
	let (pool, dir) = pool("as_of_skips");
	pool
		.snapshot("chunk", &dbish(200, 157), &Budget::unlimited())
		.unwrap();
	pool
		.snapshot("media", &album(), &Budget::unlimited())
		.unwrap();
	let before_everything = crate::now_secs() - 30 * SECS_IN_DAY;

	// Nothing existed then: both datasets are skipped, and the report says
	// so — in the struct and to the human — instead of a log line nobody saw
	let report = export(&pool, &ExportOptions {
		out: dir.join("empty.tale"),
		as_of_secs: Some(before_everything),
		..Default::default()
	})
	.unwrap();
	assert_eq!(report.datasets.len(), 0);
	assert_eq!(report.skipped, vec![
		"chunk".to_string(),
		"media".to_string()
	]);
	let text = report.to_string();
	assert!(text.contains("skipped"), "{text}");
	assert!(text.contains("chunk"), "{text}");

	// …but a dataset the human *named* is an error, not a quiet omission
	let err = export(&pool, &ExportOptions {
		out: dir.join("named.tale"),
		datasets: vec!["chunk".into()],
		as_of_secs: Some(before_everything),
		..Default::default()
	})
	.unwrap_err();
	assert!(matches!(err, PoolError::NotFound(_)), "{err}");
	assert!(err.to_string().contains("chunk"), "{err}");
}

#[test]
fn dates_parse_the_way_a_human_writes_them() {
	// Midnight UTC going *into* that day
	assert_eq!(parse_as_of("2026-01-01").unwrap(), 1_767_225_600);
	assert_eq!(parse_as_of(" 2026-01-01 ").unwrap(), 1_767_225_600);
	assert_eq!(parse_as_of("2026-01-01T00:00:00").unwrap(), 1_767_225_600);
	assert_eq!(parse_as_of("2026-01-01T00:00:00Z").unwrap(), 1_767_225_600);
	assert_eq!(parse_as_of("2026-01-01 00:00:00").unwrap(), 1_767_225_600);
	assert_eq!(parse_as_of("1767225600").unwrap(), 1_767_225_600);
	for bad in ["", "yesterday", "2026-13-01", "01/01/2026"] {
		assert!(parse_as_of(bad).is_err(), "'{bad}' should not parse");
	}
	assert_eq!(stamp(1_767_225_600), "2026-01-01T00:00:00Z");
	assert_eq!(human_bytes(0), "0 B");
	assert_eq!(human_bytes(1023), "1023 B");
	assert_eq!(human_bytes(1024), "1.0 KiB");
	assert_eq!(human_bytes(5 * 1024 * 1024), "5.0 MiB");
}

/// **A walk follows no links.** A `MEDIA_FOLDER` is user content, and a
/// link in it used to be followed: `loop -> ..` recursed until the walk
/// died, and a link out of the folder sealed foreign files into the
/// family's pool and every export (POOL-6). Links are skipped, cycle or
/// not — a tree has no entry for one, so a restore couldn't put it back
/// anyway — and the packed bytes are exactly the folder's own.
#[cfg(unix)]
#[test]
fn a_folder_walk_follows_neither_a_cycle_nor_an_escape() {
	use std::os::unix::fs::symlink;
	let dir = tmp("tree_links");
	let src = dir.join("src");
	tree::unpack_into(&album(), &src).unwrap();
	let outside = dir.join("outside.txt");
	fs::write(&outside, b"not the family's").unwrap();
	// A cycle, a file out of the folder, and a folder out of it that has
	// the folder itself somewhere inside
	symlink("..", src.join("2019/loop")).unwrap();
	symlink(&outside, src.join("2019/escape.txt")).unwrap();
	symlink(&*dir, src.join("elsewhere")).unwrap();

	let packed = tree::pack_dir(&src).expect("the walk completes");
	let (header, _) = tree::header_of(&packed).unwrap();
	let paths: Vec<&str> = header.files.iter().map(|f| f.path.as_str()).collect();
	assert_eq!(
		paths,
		[
			"2019/summer/IMG_0041.jpg",
			"2019/summer/IMG_0042.jpg",
			"2021/birthday/cake.png"
		],
		"the folder's own files, and nothing a link points at"
	);
	assert_eq!(
		packed,
		album(),
		"links change nothing: same bytes, same addresses"
	);
}
