# dacru — the filesystem door

> **Status: the mount, built — swept 2026-09-26 at `c79826f0`.** Four doors
> (`.by-id/`, `hosts/`, `chunks/`, `kurji/`), the views tier, the note v2 tail
> block (2026-09-16, `docs/notes.md`), the anchor's verbs (`ingest`, `takeout`,
> `rehearse`, `adopt`, `trash`, `watch`) and the history window. The facet room
> is retired, not owed: its verbs shipped as kurji's view fence (§The facet
> room). `docs/kurji.md` owns the views design, `docs/anchor.md` the ingest
> pipeline, `docs/notes.md` the note's identity.

*A mount, not a screen.* dacru is **a client, forever** — owns no datasets,
never in the placement doc; pins are read caches bounded by the token's
rights. The client core promoted to the OS, adding almost nothing of its own:
FUSE glue, xattr badges, and the two inherited rules below.

- **Quota pressure is `ENOSPC`.** Never evict unacked writes; refuse new ones
  visibly, with the error every program already handles.
- **Placeholder reads never fault-in implicitly** — the **crawler rule**: a
  thumbnailer, indexer or `grep -r` gets metadata and small derivable
  variants; full payloads move only on an explicit open or a pin.

## Shape — its own binary, sibling to `client`

A root-level workspace member `dacru/` (not a slepau), depending on `client`
with the `conn` feature plus `fuser`: not a service (a slepau owns a dataset;
dacru owns nothing), not inside the app (system deps would leak; libfuse
doesn't exist on mobile), not a webview — the filesystem *is* the UI.

- **Process model.** A user daemon (systemd user unit; launchd later): present
  at login, surviving any app quitting, unmounted at logout.
- **CLI.** `login`, `mount <dir>`, `daemon [dir]` (`--off`), `status`
  (`--json`), `logout`, `pin <path>` (`--off`), `rm <path>` (the explicit
  delete; it refuses any path not wearing the mount's `user.talebox.id`
  badge), `takeout <dir>` (a Takeout into the library — albums as `X-Path`),
  `history`/`undo`/`restore` (§History), `versions` (a tree entry's prior
  versions) and `machines` (`--json`, `rename
  <name> <to>`) for this box's machine registry, and the anchor's folder verbs
  `ingest <dir>` (`--adopt <nice name>`, `--as <name>`), `rehearse <dir>`
  (dry run), `adopt <dir>` (`--undo`; cold folders —
  a live `~` is `watch`'s job), `trash`, `watch <dirs…>` (`docs/anchor.md`).
- **UI surface.** Placeholders; badges `user.talebox.id`, `.pending`,
  `.placeholder`, and `.signed_out` on the root (seconds since the node
  stopped knowing us, absent while signed in); conflict copies as files beside
  their originals; `ENOSPC`. `status --json` is integration by observation —
  no status file to go stale. The app's honesty widget rides
  `talebox://status`.
- **The session keeps itself alive.** A token is a day, a mount weeks: the
  core renews at `POST /auth/refresh` at half its life and when a reconnect
  comes back `public`, signed by the enrolled device key. Only a no from the
  door is spoken: one line, the root badge, and `status` telling the truth —
  "Signed out since 2h ago, 4 edits waiting. `dacru login anna` to reconnect."
- **Own device identity.** Own device key, token, journal, data dir: two
  processes appending one journal is a locking problem, and two devices
  already work. `fuser` ships Linux first; macOS and Windows stay doors kept
  open by a FUSE-agnostic path map and blob cache.
- **Ingest presents this install.** The device key (minted once at
  `device.key`, `0600`, beside the token) is opened for every ingest:
  `/kurji/ingest/tree` carries `{host, device, key, proof}` — `host` the nice
  name (the hostname, or `--as <name>`), `device` the proquint of the public
  half, `key` the public half, `proof` a signature over `device + "\n" + <the
  run's X-Batch>` — and the tree lands keyed by that id, not the name.
  `dacru ingest --adopt <nice name>` is the owner's explicit yes: the tree
  moves to this install and the previous key is revoked. `dacru machines`
  lists your machines (id, nice name, last seen) and `dacru machines rename
  <name> <to>` relabels — the tree does not move. A refusal is a sentence
  with both roads in it, never a silent clobber.

- **Write paths are the client core's, full stop.** Reads = `client::cache` +
  blob cache; writes = `client::journal` or `client::upload::Spool`; anything
  the core can't express, dacru must not do.
- **The ack is the journal.** `fsync` and the last close answer once the save
  is on disk: in `chunks/` the mount's outbox (`data/outbox`, replayed first
  at the next mount); in the tree room, its own journal. A save with nobody to
  carry it is `EIO`, not a silent OK. A tree-room rewrite is one journal line
  (the old `rm` folded into the new `link`), so a full queue refuses the whole
  of it.
- **The syncer owns the wire; a syscall never does.** A miss (a listing never
  held, the bytes behind a placeholder on `open()`) goes to the syncer's
  courier and waits **at most ten seconds**, then `EAGAIN` — the fetch keeps
  going, and the next `ls`/`open` finds it landed or on its way. Never a
  frozen mount. A held listing answers at once past its freshness. Writes
  never wait for the wire, and `dacru pin` fetches ahead.
- **What's hashed is sent until the node took it; a ping is the version of
  record.** `dacru watch` keeps `sent.txt` beside each folder's manifest
  (moved only after the send answered) and sends while the two differ; a value
  riding a `chunks/<id>/value` ping lands in the tree with its hash, so the
  next save is made against the version the owner holds.
- **The verbs know the house.** dacru's footprint is walls, not files: the
  live mountpoint, the data dir (token, journal, adoption trash), adopted
  windows. `ingest`, `rehearse` and `watch` walk around all three; `adopt`
  refuses a root that *contains* any of them and shouts about receipted skips
  (git trees especially) under a `hosts/`-pointed target. A symlink is
  recorded, never followed; a wall is matched by device and inode, never name;
  the live mount is found in `/proc/self/mountinfo`.
- **One base URL per box.** `dacru login --family <key|invite>` stores the
  family's record active, and every later verb dials its plan (`door_url`,
  family first; the saved `node` file is only for an install that chose no
  family — `dacru/src/lib.rs`); the dev lane listens on every interface, so a
  second box on the LAN reaches the same doors.

## Rooms — the standardization that already exists

No server-side "VFS trait": the genres are real (`docs/ui/plan.md`) and a
universal contract would flatten them. The standard surface is what every
client already eats — socket resources/views + resource pings, and the client
core's verbs. Per slepau, dacru holds a **client-side `Room`**
(`dacru/src/room/mod.rs`, worn by `dacru/src/world.rs` and
`dacru/src/kurji.rs`), mapping views to the six answers a filesystem needs:

| question | syscall | chunk | kurji |
|---|---|---|---|
| stable id | inode | proquint `ChunkId` | proquint |
| human name | filename | `ref` = `standardize(title)` | `name` on the record |
| bytes | `read()` | `value` *is* the file | blob over HTTP, `size` known |
| hierarchy | `readdir` | `parents` in the tail block | flat; facet rooms and views are folders under it |
| timestamps | `stat` | `created`/`modified` | `taken` when dated, `created` otherwise |
| write meaning | `write`+`close` | whole-value replace → journal | upload spool; replace, not patch |

**The discipline rule:** dacru may only consume views the app could also
render. A room missing a field means the view gets richer (the app wanted it
too) — never a dacru-special endpoint. **Scope:** chunk and kurji are the v1
rooms; vreji is plausible later as read-only projections; auth, samn and zarci
owe no directory.

### The mount contract — four doors, landed 2026-09-08

A fresh mount's root lists exactly `.by-id/`, `hosts/`, `chunks/`, `kurji/` —
nothing else of ours. The `tree/` door retired: the tree room (journal,
clashes, multi- device merge) mounts **at the root itself**, behind a
blocklist of the four door names (`dacru/src/fs.rs`'s
`root_doors`/`is_door_name`), and root `lookup`/`readdir` try the four doors
by literal name first, then fall through to the tree room. `kurji/` was
`media/`'s FUSE name first; the slepau, wire and routes caught up with kurji's
seam-5 rename — `/kurji/*` and nothing else. The facet rooms (`by-date/`,
`by-kind/`) moved under it as views (`docs/kurji.md`). `.by-id/` is still
`World`'s own directory; the root merely wears its name too, so
`~/tale/.by-id/` and `~/tale/chunks/.by-id/` are the same inode.

**The collision rule.** A door always wins its bare name at the root —
`hosts/` predates the doors, and people ingest whole home directories. A
user's own top-level folder named `hosts`, `chunks`, `kurji` or `.by-id` is
never hidden: it keeps its place under `<name>_<id>` (its node-side id, once
acked; `<name>_pending` before that), via the exactly-reversible
`shadow_root_name`/`unshadow_root_name`.

### The views tier — `kurji/<view>/`, built 2026-09-08

Every view the asker has renders as a directory under `kurji/`, past real
records and the facet rooms in **the fallback chain** (`fs.rs`'s `kurji/`
lookup: real record → facet room → view → `ENOENT`). Nothing new renders a
byte: the counter room's placeholder/open/read machinery answers a view's
members exactly as it answers the flat listing, the same inode either way.

- **Fetched in two sizes.** `client::counter::views` asks the small list
  (id/name/layout) whole; a view's members page off `views/{id}/paged`, the
  same `CursorQuery` cursor every page walks — one protocol, not two;
  content fetches lazily, once per view.
- **The single-view collapse.** With exactly one view, its members also answer
  at `kurji/`'s own top; the blend retires once there are two. **The home view
  never collapses:** every owner has exactly one stored home view (the
  library, `root: true`, minted by the counter), rendered as `kurji/library/`
  like any other, and the collapse's count skips it (`collapse_root`) — the
  home view is the room's floor, not a choice, else deleting the starters
  would turn `kurji/`'s top into the whole corpus, attic included
  (`the_home_view_renders_and_never_collapses_the_root_into_itself`).
- **Filenames from immutable facts.** `Given` reuses the flat room's naming;
  `Datetime` renders `2024_08_01_12_01_01.jpg` (extension kept) off `taken`,
  falling back to `created`, with a **plain `_2`** on collision — two photos
  can share a timestamp. `by-date` groups into `YYYY_MM/`;
  `by-person`/`group-by-<label>` lack meaning data, so everything lands in one
  `ungrouped/` — honestly degraded, never a silent misgroup
  (`an_unshaped_group_lands_in_ungrouped`).
- **`by-kind` buckets by the eight kind words** — `image/`, `video/`,
  `audio/`, `document/`, `text/`, `archive/`, `code/`, `other/` —
  `smuni::rules::kind_of_parts`' (`docs/kurji.md`). **A word this build
  doesn't know is re-derived, never rendered:** a kind word becomes a
  directory name, so a string off the wire never reaches a path — an
  unrecognized `kind` is derived like any other row, landing in `other`
  (`kind_buckets_speak_the_eight_words`).
- **A `tree` layout is real directories.** Boxes are keyed by the lowercased
  *name chain*, never by path (three machines' `Downloads` are one box, stable
  across a remount); a record lives everywhere it lives — a file in each box
  its paths name, the same inode (a hardlink), one row per box; a corridor
  (nothing directly, forking nowhere) is skipped to the first real box; no
  place, or a place directly under a machine, is loose at the view root. **The
  grid's arithmetic is deliberately not copied:** `web/apps/kurji/tree.js`'s
  `MAX_DEPTH`, `MAX_BOXES`, `FOLD_UNDER`, `MAX_ACROSS` fold members away to
  fit a screen, and a mount that hid a member would lie about the corpus
  (`a_tree_view_merges_boxes_by_name_across_machines`,
  `a_tree_view_nests_and_skips_corridors`).
- **A layout this build can't draw lists flat.** The wire tolerates an unknown
  word as `Shape::Unknown` and degrades it to flat (a render can fall back; a
  question cannot); the views list parses **per element**, dropping only
  unreadable items with one warn — one hostile view can no longer take the
  tier down (`an_unknown_layout_renders_flat_never_eio`,
  `one_unreadable_view_doesnt_take_the_list_down`).
- **`.librarian` and `.status`, per view root.** `.librarian` explains the
  view (name, layout, member count); `.status` carries the honesty line — how
  many members are in and, when a meaning filter couldn't resolve, why — and
  says when the members are all there but the *order* isn't the one the view
  asked for. The near-miss half ("9 more look close") is kurji's `GET
  /kurji/views/{id}/edge`, a REST door the mount doesn't dial, so `.status`
  never claims the rest.
- **No verbs that move a user's file.** `create`/`mkdir`/`unlink` under a view
  dir refuse (`EPERM`, one sentence logged); `mv` in or out is the kurji-room
  rename refusal, naming the fence as the door that will take a drop-in
  (`docs/kurji.md`, seam 3).

Validated in-crate against a fake wire (`dacru/src/kurji.rs`'s views-tier tests); a real kernel mount is the only thing that can prove the wiring above.

## The chunk room

A slepau is mountable when its canonical value already reads like a file, and
chunk *is* the proof: the value is a complete, self-describing markdown
document. Line 1 is the title and nothing else — `# Groceries`, never `#
Groceries -> losab_barub`. Structure is the props block at the tail:
`parents:`, `id:`, `conflict_of:` and the `share:` lines, then ordinary props
— a blank-line-set-off run of `key: value` lines, so prop-shaped prose stays
prose. Zero transformation between wire, storage and `$EDITOR`; a note whose
block says `id: tikat_furim` is *that note* wherever it lands, believed at
birth and enforced on every write (`docs/notes.md` §Identity).

### Names — the filename is the ref

- **Line 1 is canon; the filename is a derived view:** `standardize(title)` —
  the same `ref` chunk already extracts, Unicode (NFC, lowercase, `-`/space →
  `_`, runs collapsed) (`config/regex.toml`'s `TITLE`;
  `notci/src/note.rs::standardize_speaks_the_whole_vocabulary`).
- **The text names the note.** Every stored note's block carries `id:` — its
  own proquint, the thing the inode, `.by-id/` and every link stand for. The
  door believes a claim once, at birth: a file arriving with `id: X`, free, is
  born as `X`, so a copy back in is *the same note*; the server refuses a
  write that doesn't claim the note it is writing (`dbchunk::claim_error`),
  and a re-mint moves the id in path and text together (`dacru/src/world.rs`'s
  `remap`; pins: `a_birth_believes_a_free_claim`,
  `a_save_claiming_another_id_is_refused_and_nothing_moves`).
- **Filename → title inference happens exactly once, at birth**, to seed line
  1: `touch hello_4.md` → `# Hello 4`. After birth dacru never reads meaning
  from a filename again — it holds the (dir, name) → id map.
- **Ids are never minted from filenames.** `touch trip_konud_gabov.md` creates
  a note *titled* "Trip konud gabov", never a note with that id; this makes
  the clash suffix output-only and defuses the underscore ambiguity
  (`a_claim_that_is_no_id_is_not_believed`).
- **No parsed title, no note.** Notes materialize on the first parsed title:
  no half-notes ride the journal. `touch` seeds line 1 so the common case
  materializes immediately, the claim stamped in the same act
  (`a_save_without_a_claim_is_stamped_with_the_notes_id`); an editor that
  writes empty first is held in scratch until line 1 parses.

### Layout — option (b), file always, dir derived

- A note is **always** a file: `groceries.md`; its path never changes when it
  gains or loses children.
- A note with children additionally projects a sibling dir (`groceries/`) —
  **derived**, never managed, appearing and vanishing with its children;
  `mkdir` is `EPERM`, children are made by making files.
- Multi-parent notes appear under each parent as **hard links** — same inode,
  `st_nlink` counts the edges; chunk forbids cycles, so the DAG walk
  terminates.
- The mount root is exactly the four doors, and past them the user's own tree
  (the canonical root). While lanli answers, the shelves render under `kurji/`
  — `by-date/`, `by-kind/`, `dups/` today; the set grows with `docs/lanli.md`.
  Nothing is born at the root (`EPERM`).
- `chunks/` = parentless notes (chunk's own root rule, `parents.is_empty()`);
  **`.by-id/`** inside it hardlinks `konud_gabov.md` to the same inodes — the
  path that never moves, the filesystem twin of `/x/{id}`, and the only place
  a filename is an id.

Every syscall is an edit to the note's own text:

| you do | chunk meaning |
|---|---|
| `echo '# Trip' > groceries/trip.md` | create note under Groceries (parent injected into the block, id minted and claimed) |
| `mv trip.md groceries/` | reparent (the block's `parents:` line) |
| `rm groceries/trip.md` | drop *this* edge (unlink; nlink decrements) |
| `rm chunks/trip.md` | the true delete — the room's root is where it's visibly the last name |
| rename `trip.md` → `cabin_trip.md` | title edit (line 1, and only line 1) |
| edit the block's `parents:` and save | also `mv` — self-describing text doing its thing; not a bug |
| delete or retype the block's `id:` and save | the door owns that line: a missing claim — or one that is no id — comes back at the save; one naming another note refuses there (`EPERM`) |

Each write is a **splice** into the note's text: what the edit does not own —
body, unnamed block lines, the claim — is copied byte for byte
(`notci/src/note.rs::splices_keep_the_body_byte_for_byte`). **`rm -r` aligns
with chunk's delete semantics by construction:** unlinking each child drops an
edge (children whose last parent vanished become roots, surfacing in
`chunks/`), then the note dies; children are orphaned upward, never cascaded.

### Two refusals — decided (2026-09-06)

- **Rename never clobbers.** `mv a.md b.md` onto an existing note answers
  `EPERM`: silently replacing a note by rename is the loss-shape the journal
  exists to prevent. Want the name? `mv` to a fresh name, or `rm` the
  incumbent and mean it.
- **The chunks room speaks UTF-8.** A `write()` that can never resume into
  valid UTF-8 answers `EINVAL` and moves nothing — never a U+FFFD mangle at
  commit; the validator carries a tail, and a char half-written at an fsync
  waits for the write that finishes it. The tree room takes any bytes;
  binaries don't belong among the notes.

### Clashes — `<name>_<id>.md`

- Scope is **per directory**, and the namespace includes derived dirs (a
  second "Trip" next to `trip.md` + `trip/` becomes `trip_<id>.md`).
- **The incumbent keeps the clean name**, judged **per device-view**: the name
  this mount was already resolving keeps resolving to the same note *here*;
  the arriving note wears the suffix locally. Two devices may disagree about
  who wears it — paths were never promised identical (that's `.by-id/`'s job).
  What each mount promises is stronger: *a path never silently changes which
  note it means under your feet.*
- Empty ref (a title `standardize` empties out) degrades to `<id>.md`;
  filenames truncate at **200 bytes**, and truncation-manufactured clashes are
  covered by the same suffix rule.

### Scratch — the atomic-save dance

Only `*.md` names are notes. Everything else (`foo.md.tmp`, `.swp`, `foo.md~`,
`.#foo.md`) lives in **local scratch: per-device, never journaled, invisible
to other devices**. Rename scratch → existing `.md` = content write to that
inode; rename scratch → new `.md` = birth.

### Grace names — editors are safe

Editors re-resolve paths on every save (`open(O_CREAT|O_TRUNC)` or the
tmp-and-rename dance); only the fd they briefly hold is inode-stable. So a
retitle/reparent/parent-delete between saves wouldn't error — it would
**silently create a duplicate note** via `O_CREAT`. When a note's canonical
(dir, name) changes, the old entry becomes a **grace name** (NFS sillyrename's
spirit):

- **Resolvable, not listed.** `lookup()` returns the same inode; `readdir()`
  tells only the truth — editors keep saving, `ls`/rsync/backups see one file.
- **It reserves the namespace** — a new note claiming a grace name gets the
  clash suffix, so no fresh note takes the name and no editor's `O_TRUNC`
  destroys someone else's content. **Directories linger too**, a derived dir
  surviving while it has grace children — the deleted-parent case,
  recursively.
- **Evicted by TTL (~24h) or unmount only**, persisted in dacru's local state,
  never by being claimed; grace names exist for editor sessions, posterity
  belongs to `.by-id/`. **Rename-on-quiescence:** the canonical rename applies
  on last close, so a save session never races its own rename.

The reservation and the listing move together: a grace name that appears,
re-points or goes away is input to the directory projection, so the rebuild
settles the listing against the table it writes — project, diff, project again
while either moves (2026-09-23; `dacru/src/world.rs`'s `settle_dir`). Residual
hard case, named: the offline name race (two devices create `trip.md`, sync
converges) is what per-device incumbency protects — the losing device's open
editor keeps meaning the note it meant; conflict copies remain the backstop if
content crosses. Chunk never learns any of this happened.

## The kurji room — the loading dock

*(The media room — its name before kurji's seam-5 rename; `dacru/src/kurji.rs`
and `client/src/counter.rs` still cite it that way.)* `kurji/` at the mount
root, the counter's curated wing as files: real `name`, `size`, and the date a
person means (`taken` when dated, `created` otherwise); **flat** — the counter
refuses folders and so does the dock (`docs/ui/plan.md`), and `mkdir` is
`EPERM`. Two records with one name are the chunk room's clash rule again, per
device. The room's own flat listing is **the home view's answer**
(`root`) — the room's floor, whose question is everything, the attic
included — and the asker's views render beside it, one directory each
(§The views tier).

Placeholders carry correct `st_size`; `open()` is the human gesture that
faults the payload in through the blob cache, and a `read` on a file nobody
opened is `EBADF` — never a fetch a crawler asked for, **the crawler rule**
made strict. `dacru pin <path>` prefetches under the quota (`--off` lets one
go), `ENOSPC` when it's spent, and what is pinned is never what goes to make
room. The room never dials on the dispatch thread: an unheld listing waits
bounded and answers `EAGAIN` past it; a held one answers at once past its
freshness.

Writes are births only — drop a file, its bytes spool and one fsync'd line
names them (`client::upload::Spool`, exactly the app's uploads), the syscall
answers there, and the dock's drainer hands it to the box's own upload
door with the file's name on it. **The ack is the journal**, so a birth
survives a wire that is down. Mutation of an existing blob is not a thing the
counter sells: a rewrite, a truncate and a rename are `EPERM` with a sentence,
and taking a photo *off* the counter stays the box's own gesture.

The blob cache (content-addressed local store, fault-in, pinning under a
quota) is **`client`'s to grow, not dacru's** — the app wants it for offline
media too; dacru wires `open()` to it. The room's own view is
`client::counter`: the home view's page flat over one socket, plus
`client::media::post_file` for a birth.

## The facet room — the shelves speak

> **Superseded (2026-09-08, `docs/kurji.md`):** shelves retire in favor of
> kurji's user-made views, and the mount contract shrinks to four doors with the
> root itself as the user's tree. The verbs survive whole as the views' **fence**
> (drop-in / drag-out as tolds), rendered by `dacru/src/kurji.rs`; the room they
> land in is `kurji/<view>/`.

**What shipped of it:** the fence, as the views tier above; the shelf's
self-explanation, as `kurji/<view>/.librarian` and `.status`; and the
`user.talebox.*` badges on entries (`dacru/src/fs.rs`) rather than the richer
caption/tags/told xattrs, which stay a named ask (lanli's dacru #4). Nothing
of the shelf vocabulary — `by-topic/`, `around-<era>/`, the `mv`-onto-a-shelf
matrix — is a door any surface renders; the user's own tree stays one hundred
percent human.

## History — the log holds the move, so you can walk it back

Every version of a value passes through the owner's one write door, so **a
retention window of superseded values per note at the owner is history** —
chunk's note history and dacru's trash are two views of one thing. It lives in
chunk (`slepau/chunk/src/db/history.rs`); dacru adds verbs, no state.

- **What is kept.** Per note, the last **32** records a write replaced, none
  older than **30 days** — a *step back* is `{at, by, was}`: when it was
  replaced, by whom, and the record whole. A delete is one more superseding
  (the record it took goes in as the newest step, which makes a deleted note a
  trash entry rather than a hole); a save that changed nothing is not a step;
  both bounds trim on the way in.
- **Where it lives.** A `history` table in the spine, one row per note,
  restated whole on every step, inside `DBData` at checkpoint time. **No op of
  its own:** history is a fold of the `ChunkSet`/`ChunkDel` ops already in the
  log (`ChunkDel` grew an `at` so a replay stamps the trash entry the way the
  writer did), and the step and the value that replaced it land in one commit.
- **Restore is a new version, never a rewrite of history.** Step `n` becomes
  the note's value through the ordinary edit door, so the value it replaces is
  itself the next step back — undo an undo and you are where you were. A
  deleted note comes back under its own id, owner and `created` intact.
- **Access.** A live note's history answers to whoever can read it; restoring
  takes write access. A deleted note's history answers to whoever could read
  the record the delete took, and only its owner brings it back.
- **The API.** Socket: `chunks/<id>/history` (newest first — `{id, n, at, by,
  modified, title?, bytes}`), `chunks/<id>/history/<n>` (that step's value;
  with any value sent, a restore), `views/trash`. HTTP, the same rows: `GET
  /chunk/history/<id>`, `GET|POST /chunk/history/<id>/<n>`, `GET /chunk/trash`
  — the app's doors too.
- **The verbs.** `dacru history <path>` lists steps; `dacru undo <path>` steps
  back one; `dacru restore <path> --to <n>` picks. With no path, `history` is
  the trash and `restore <id>` brings a deleted note back — the id is the only
  handle left. A path is resolved by the mount's `user.talebox.id` badge. The
  verbs talk HTTP (a one-shot process can't share the mount's journal); `dacru
  rm` still asks, and tells the truth: the owner keeps the note thirty days.

**Rewind is built — an entry's prior versions, as pointers.** An update
whose bytes differ (a re-scan of a changed file) pushes the state it
displaced onto the entry's `history` — newest first, `{blob, size, mtime,
by, at}` plus the sealed manifest the bytes were held under, never bytes
copied (`docs/anchor.md`, "Rewind is prior pointers"; the box's budget is
there too). `dacru versions <path>` lists them (the pin, how long ago,
size, the short blake3, who) and `dacru restore <path>@<pin>` puts one
back — the pin being a version's stamp (`20260926-144110`, as listed) or
the front of its blake3. Without a pin, `restore` is the note verb above.
A path is resolved by the mount's `user.talebox.id` badge.

**A restore is itself a normal write.** The state it displaces becomes the
newest version, the entry's provenance names the restorer, and the journal
row is an ordinary upsert — so an undo of an undo is where you were, and
the mount hears the ping like any other edit. The verbs talk HTTP (a
one-shot process can't share the mount's journal), the same road `history`
takes; the doors are the tree's own (`GET /kurji/tree/{id}/versions`,
`POST /kurji/tree/restore`).

Left out on purpose: history for the kurji room (the counter sells no
mutation, nothing to walk back), and an offline undo — the window is the
owner's, not the cache's.

## Open questions — parked, not lost

- **`mkdir` friendliness:** start `EPERM`; revisit if humans miss it. **vreji
  room:** read-only JSONL projections, if wanted. **macOS/Windows doors:**
  File Provider / Cloud Filter are the real answers there; the FUSE-agnostic
  split keeps them possible.
- **Whole-home adoption — declined (2026-09-07).** The posture for a home is
  `watch ~`, a mount at `~/tale`, and adopted *cold* subtrees — the same
  guarantees byte for byte, with none of the login-path risk. If it returns it
  arrives as FUSE-passthrough writeback with a local-only lane and hot-set
  pinning, after 1.0.
- **The restructure's named residuals (2026-09-10).** Found and left, with the
  price written down: the ack-clears-dirty hole narrowed to a note whose first
  queued line is acked while the second is stuck (a flicker, not a fork);
  `conn::send_body` dials fresh per file, so takeout pays a handshake each;
  the blob quota is honest, not exact; a root listing truncated at the page
  wall still looks whole to the flat room (the room's listing drops
  `complete`); no it-suite drives a dock birth against a real node; and no
  kernel mount was exercised by the restructure's tracks — run the manual gate
  before a release.
