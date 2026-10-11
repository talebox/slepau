# where a box writes

A box has one home, and every path below is that home plus a name. There is
no per-path environment any more: `<SVC>_DB_PATH`, `POOL_FOLDER`, `K_FAMILY`,
`MEDIA_FOLDER`, `KNOBS_PATH` and the rest are gone as readers, because a name
that decides one file is a name that can disagree with the home about where
the box lives. **One function reads the environment** —
`pool/src/home.rs::home`, re-exported as `common::home` — and everything else
is a function of it.

`<home>` resolves in this order:

1. `TALEBOX_DATA`, when it is set — a lane, a test or an operator saying where
   the box lives;
1. else, in a **release** build, `<the folder the binary is in>/node`, with
   `TALEBOX_BINARY` naming the binary when a supervisor puts it somewhere else
   (`pool/src/home.rs::home`; `slepau/talebox/src/update.rs::Paths::resolve`
   reads the same name for `<binary>.next`);
1. else, in a **debug** build, `<workspace>/.tmp/node`.

Beside-the-binary is deliberate and it is tavla's call, made once
(`slepau/tavla/src/config.rs::data_dir`): it is true however the process was
started, and the cwd trap is silent — a service started from `/` makes a
second, empty home, and every conversation on the box looks gone. The update
lane already requires a writable folder beside the binary, so the box has one
requirement instead of two.

`<home>` is read on **every call**, never cached, so a harness that points
`TALEBOX_DATA` at a scratch folder is obeyed by the very next path.

## the five names

| function | path | what it is |
|---|---|---|
| `common::home::spine(svc)` | `<home>/<svc>.spine.redb` | a service's live truth |
| `common::home::local(name)` | `<home>/<name>/` | what a deletion would hurt |
| `common::home::cache(name)` | `<home>/cache/<name>/` | bytes a deletion cannot hurt |
| `common::home::pool()` | `<home>/pool/` | the sealed store |
| `common::home::file(name)` | `<home>/<name>` | a flat file: keys, registries |

## the table

| path | the function that produces it | what holds it |
|---|---|---|
| `<home>/<svc>.spine.redb` — `auth`, `chunk`, `kurji`, `lanli`, `progra`, `samn`, `tavla`, `vreji`, `zarci` | `common::home::spine` | the service's truth — redb, write-through, committed at ack time (`common/src/conf.rs::Conf::spine_path`; `slepau/{auth,chunk,kurji,lanli,progra,samn}/src/db/spine.rs::path`, `slepau/zarci/src/store/spine.rs::path`, `slepau/tavla/src/conversation/spine.rs::path`, `slepau/vreji/src/db/mod.rs`) |
| `<home>/pool/blobs/<aa>/<bb>/<address>` | `common::home::pool()` | sealed chunks, manifests and artifacts, content-addressed (`pool/src/store.rs::path_of`) |
| `<home>/pool/heads/<dataset>/<seq>.json` and its `high.json` | same | one file per retained signed head, and the seq high-water with its epoch byte (`pool/src/head.rs::high_path`) |
| `<home>/pool/heads/release_<channel>/`, `<home>/pool/heads/escrow/` | same | a release channel — a dataset like any other (`pool/src/release.rs::CHANNEL_PREFIX`) — and the recovery ceremony's snapshot (`pool/src/escrow.rs::ESCROW_DATASET`) |
| `<home>/pool/heal.json`, `<home>/pool/enrolled.json` | same | blobs seen short and since when (`pool/src/scrub.rs::HEAL_FILE`), and every node key a record ever enrolled here (`pool/src/head.rs::ENROLLED_FILE`) |
| `<home>/pool/fed/doc.json`, `<home>/pool/fed/epoch.json` | same | the record in force and its epoch (`common/src/federation.rs::FED_DIR`) |
| `<home>/family.k`, `<home>/node.k`, `<home>/root.k`, `<home>/root.pub`, `<home>/secret.k`, `<home>/public.k` | `common::home::file` | the box's own secrets, flat: the sealing key and node key, minted at pool open (`pool/src/lib.rs::Pool::open_at`); the family root that signs the record, minted at first boot (`slepau/talebox/src/first_boot.rs::ensure_doc`); auth's PASETO pair (`slepau/auth/src/keys.rs::generate`) |
| `<home>/family.k.retired` | `family.k`'s own name, suffixed | the key this box stopped sealing under when the household's arrived (`pool/src/lib.rs::retired_key_path`) |
| `<home>/vreji/` — `main`, `.compact`, `tx.<hex>` | `common::sonnerie::log_dir` = `local("vreji")` | the sonnerie log every service writes its events to (`common/src/sonnerie.rs::log_dir`, read per call) |
| `<home>/devices.json` | `common::home::file` (`slepau/auth/src/device.rs`) | the device registry auth writes and chunk attributes writes against |
| `<home>/push.json` | `common::push::path` | the push registrations auth publishes and every service reads (`common/src/push.rs::registrations`) |
| `<home>/revoked.json`, `<home>/revoked.lock` | `common::gossip::revoked_path` | the per-user revocation table every service verifies a token against, and the lock a writer takes beside it (`common/src/gossip.rs::lock_path`) |
| `<home>/revoked.carry.json` | `common::gossip::revoked_carry_path` | the signed watermark this box last took off an edge, kept verbatim to hand on — written when a box absorbs a carry, never by founding |
| `<home>/pocket/` | `common::gossip::pocket_dir` | the gossip spool: `pocket.json` and `blobs/<address>` of carried payload (`client/src/pocket.rs::Pocket::open`); the box's beacon loop opens it (`slepau/talebox/src/fed/transport.rs::beacons`), so a serving box grows one within a few ticks rather than at first boot |
| `<home>/knobs.json`, `<home>/knobs.state.json` | `common::knobs::path`, `common::knobs::state_path` | the box's turned choices, and what happened last time each address was dialled; neither exists until something is turned or tried |
| `<home>/directory/<64-hex>.json`, `<home>/directory/<hex>.at/<box>.json` | `common::home::local("directory")` (`slepau/talebox/src/directory.rs::open`) | the records this box holds as a directory, and the reach cards filed for them; the folder is made by the first accepted record, and a box that only answers for its own family writes none |
| `<home>/join.pending` | `common::home::file` (`slepau/talebox/src/fed/join.rs::pending_file`) | a join in progress: the root, the one-time secret and the door that answered |
| `<home>/stage/` | `common::home::local("stage")` (`slepau/chunk/src/serve.rs::stage_dir`) | the journal a **shared stage** writes, beside the spines it fences; it exists only where a human elected the stage posture |
| `<home>/kurji/blobs/<aa>/<bb>/<hex>` | `common::home::local("kurji")` (`slepau/kurji/src/db/blobs.rs::dir`) | kurji's own originals, content-addressed two nibbles deep, write-once and verified on land — **the pool seals from these**, so the filesystem is the live truth and the pool is the backup |
| `<home>/kurji/spine.redb` | see the spine row | kurji's record table, flat in the home with every other spine |
| `<home>/cache/kurji/` | `common::home::cache("kurji")` (`slepau/kurji/src/lib.rs::cache_folder`) | derived renders and conversions, named by the request's quint — rebuildable, never backed up (`slepau/kurji/src/db/task/convert.rs`) |
| `<home>/cache/lanli/` | `common::home::cache("lanli")` (`smuni/src/vectors.rs::VectorFile`) | the flat f16 vectors, one file per model, and the compaction scratch it renames over the live one from (`slepau/kurji/src/derive/pass.rs` — the loop is a kurji task since stage 3). **One home now**: there is no second process to split it |
| `<home>/cache/derived/` | `common::home::cache("derived")` (`slepau/kurji/src/lib.rs::derived_folder`) | a record's **derived artifacts, each a version**: the f16 row the sidecar's offsets point into, a transcript (canonical WebVTT), its plain-text projection, and the listen's excerpt. The key is `@<kind>:<of>` off the artifact they came from (`slepau/kurji/src/db/version.rs::derived`), so it carries no capability of its own and never parses as a media version. A version is written `part → fsync → rename` before its row, which is what lets a boot keep every durable artifact and still reap a wreck; the budget counts them and a record's delete takes them (`slepau/kurji/src/ends.rs::remove_media_files`) |
| `<home>/tavla/conversations/<user>/<id>.md` | `common::home::local("tavla")` (`slepau/tavla/src/config.rs::data_dir`, `conversation/spine.rs::conversation_path`) | one materialized transcript per member. **Three writers land here** (`slepau/tavla/src/conversation/manager.rs`): a save, another box's adoption materialized locally, and a human with an editor — which is why this is not under `cache/` |
| `<home>/tavla/claims_scratch/` | same | what a claim being shaped by hand is written to before it is published (`slepau/tavla/src/claims.rs`) |
| `<home>/schedule.txt` | `common::home::file("schedule.txt")` (`slepau/samn/src/db/schedule.rs::schedule_file`) | the schedule's plain-text view; the log's register is the truth, and a boot restates the file |

Every writer stages and renames, so a reader walks past half-names: the pool
writes `<name>.<pid>-<n>.part` (`pool/src/store.rs::part_of`), everything else
a `.tmp` sibling through the box's one atomic write
(`common/src/init/mod.rs::write_atomic`) — the registries, the record, the
knobs, the directory's records and cards, the device and push projections,
the schedule — and kurji `.part` files under its two folders.
Founding leaves the home, the spines of the services carried, the keys, the
pool with its `enrolled.json` and `fed/`, and the log folder; `knobs.json`,
`directory/` and `heal.json` come only when something is turned, accepted or
scrubbed, `revoked.carry.json` only when a box that is not the pen absorbs a
carried watermark, and `pocket/` as soon as the box serves.

## what the pool is

A service's live truth is its spine; the pool holds that spine's sealed
snapshots — checkpoint plus ops-since, chained and deduplicated
(`common/src/init/backup.rs`) — and `docs/persistence.md` owns that story.

**Which dataset a service seals under is not configuration.** It is the
service's own name (`common::conf::Conf::pool_dataset`), a `&'static str` on
the handle and on the service's own `SERVICE` const, which is what made
`{SERVICE}_POOL_DATASET` deletable and a carried service with no dataset
structurally impossible. `common::conf::SEALS` is the list of services that
seal at all.

## two deliberate exceptions

**The update files sit beside the binary, not in the home.** The box stages
`<binary>.next` with `<binary>.next.json` beside it, keeps `<binary>.prev`,
journals a flip at `<binary>.flip.json` and its boot state at
`<binary>.boots.json` (`slepau/talebox/src/update.rs::Paths`,
`pool/src/release.rs`). A promote renames the running binary and the box
re-execs into the file beside it, so they cannot be home files — and the home
is beside that binary anyway (the "one requirement instead of two" above).

**The publisher's key material is read, never written, and keeps its own
spelling.** `K_RELEASE`, `K_RELEASE_PUB`, `K_APK_KEYSTORE` and `K_APK_PASS`
still resolve off the environment with `keys/` code defaults
(`pool/src/lib.rs`) — `release.k`, `release.pub`, `apk-release.jks`,
`apk-release.pass` — are placed by hand, are read by a box and never written
by one, and moving where an existing key is *read* from would switch a working
box's release check off. They are not the box's files; they are the
publisher's, and the home has no opinion about them.
