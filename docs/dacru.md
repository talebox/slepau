# dacru — the filesystem door

> **Status: M0–M3 built** (the chunk PR, the mount with writes, clashes,
> scratch, grace names, `.by-id/`, `ENOSPC`, and the kurji room — `media/`
> then, `kurji/` since seam 4 — placeholders, fault-in on `open()`,
> `dacru pin`, upload births) **plus §History, the anchor's verbs**
> (`ingest`, `takeout`, `rehearse`, `adopt`, `trash`, `watch`, the
> `hosts/`/`tree/`/facet rooms — `docs/anchor.md`) **and the house rule's
> refusals** (§Shape) — swept 2026-09-26 at `c79826f0`. **Updated
> 2026-09-16** (`docs/notes.md`, v2): the note's machine header — `id:`,
> `parents:`, `conflict_of:`, the `share:` lines, ordinary props — is a block
> at the tail, set off by a blank line, so line 1 is the title and nothing
> else and a copy of a note is that note wherever it lands (§The chunk room,
> §Names, §Layout, §Clashes). **Before that, 2026-09-08** (`docs/kurji.md`,
> seam 4, first half): the mount contract is now four doors — `.by-id/`,
> `hosts/`, `chunks/`, `kurji/` — the `tree/` door retired into the root
> itself, and the facet rooms moved under `kurji/`
> (§The mount contract). **Built since:** M4, the daemon (2026-09-07),
> and seam 4's second half (the `kurji/` views tier, 2026-09-08) —
> `dacru/src/main.rs` dispatches `Cmd::Daemon` and `dacru/src/kurji.rs`
> renders the views. **The facet room is retired, not owed:** its verbs
> landed as kurji's view fence, rendered by `dacru/src/kurji.rs`, and its
> shelf vocabulary is gone (§The facet room). **The restructure** (dedup,
> robustness, performance — audited 2026-09-09) landed 2026-09-10; its
> named residuals are in §Open questions.

*A mount, not a screen.* This document records the design settled in the
2026-08-28 brainstorm: what dacru is, the chunk room's complete mapping,
the grace-name mechanism that makes editors safe, and the one small PR
chunk owed it — plus, landed since, the history window that makes a
write to a mounted note something you can walk back (§History).

The parent plans already pinned dacru's identity, and nothing here
reopens it (`talebox_plan.md` §dacru, `talebox_implementation.md` §"The
proving consumer"): **a client, forever** — owns no datasets, never in
the placement doc, pins are read caches bounded by the token's rights.
The client core promoted to the OS, adding almost nothing of its own:
FUSE glue, xattr badges, and two rules.

The two rules, inherited verbatim:

- **Quota pressure is `ENOSPC`.** Never evict unacked writes; refuse
  new ones visibly, with the error every program already handles.
- **Placeholder reads never fault-in implicitly.** A thumbnailer,
  indexer or `grep -r` gets metadata and small derivable variants —
  full payloads move only on explicit open or a pin. The want list
  comes from a human gesture, not a crawler.

## Shape — its own binary, sibling to `client`

A root-level workspace member `dacru/` (beside `client/` and `pool/` —
it is not a slepau and does not live under `slepau/`), depending on
`client` with the `conn` feature plus `fuser`. Not a service: a slepau
owns a dataset behind nginx; dacru lives on someone's laptop and owns
nothing. Not inside the app: the app is excluded from the workspace
precisely so system deps don't leak (`Cargo.toml`'s own comment), and
libfuse is a system dep that doesn't exist on the app's mobile targets.
Not a webview: the filesystem *is* the UI.

- **Process model:** a user daemon (systemd user unit; launchd later).
  A mount behaves like a disk — present at login, survives any app
  quitting, unmounts at logout.
- **CLI:** `dacru login`, `dacru mount <dir>`,
  `dacru daemon [dir]` (`--off`; the user unit, so the mount is there at
  login and gone at logout), `dacru status` (`--json` for a reader),
  `dacru logout` (forgets the token, journal untouched), `dacru pin <path>`
  (`--off` lets one go again), `dacru rm <path>` (the explicit delete
  verb — it refuses any path that isn't wearing the mount's
  `user.talebox.id` badge, since 2026-09-10; it used to `remove_file`
  whatever you named while promising your node kept it 30 days),
  `dacru takeout <dir>` (a Google Takeout moved into the gallery —
  albums as `X-Path`, the sidecars' dates on the told rung; promise 9's
  named migration), the three
  that walk it back — `dacru history`, `dacru undo`, `dacru restore`
  (§History) — and the anchor's folder verbs, `dacru ingest <dir>`,
  `dacru rehearse <dir>` (the dry run), `dacru adopt <dir>` (`--undo`;
  cold folders — a live `~` is `watch`'s job, §Open questions),
  `dacru trash`, `dacru watch <dirs…>` (`docs/anchor.md`). Against the
  dev lane: `dev dacru …`.
- **UI surface:** placeholders, xattr badges
  (`user.talebox.id`, `user.talebox.pending`, `user.talebox.placeholder`;
  on the root, `user.talebox.signed_out` — the seconds since the node
  stopped knowing us, absent while signed in), conflict copies as files
  beside their originals, `ENOSPC`. `dacru status` answers `--json` for a
  machine to read — integration by observation, never embedding: no status
  file to go stale, and a run that answers is its own proof dacru is
  installed. (The app's own honesty widget is not that reader — it rides
  the app's `talebox://status`, and nothing under `app/src-tauri/` runs
  dacru; swept 2026-09-26.)
- **The session keeps itself alive.** A token is a day long; a mount is
  up for weeks. The client core renews at the home door
  (`POST /auth/refresh`, D7's mint-request without the pocket) at half
  the token's life and again the moment a reconnect comes back as
  `public` — signed by the device key `dacru login` enrolled, so no
  password is asked. Only when the door says no does the mount say
  anything: one line on its terminal, the root badge, and `dacru status`
  telling the truth: "Signed out since 2h ago, 4 edits waiting.
  `dacru login anna` to reconnect." The mount serves the cache and
  queues edits throughout; a `dacru login` from another terminal is
  picked up by the running mount within seconds and the queue drains.
- **Own device identity.** On a laptop that also runs the app, dacru is
  a second device: own `DeviceKey`, own token, own journal, own data
  dir. Two processes appending one journal is a locking problem; two
  devices sharing a keyboard is the multi-device story that already
  works. Provenance improves: vreji shows `anna-laptop-mount` vs
  `anna-laptop-app`. A shared local daemon both talk to would be a
  broker; the reflex applies.
- **Platform honesty:** `fuser` ships Linux first, and says so. macOS
  (macFUSE/FSKit) and Windows (WinFsp / Cloud Filter API) are doors
  kept open by keeping the path map and blob cache FUSE-agnostic
  modules — not built now.
- **Write paths are the client core's, full stop.** Reads =
  `client::cache` + blob cache; writes = `client::journal` (value
  edits) or `client::upload::Spool` (bytes). Anything the core can't
  express, dacru must not do — that is the design, not a limitation.
- **The ack is the journal.** `fsync` and the last close answer once
  the save is on disk, never sooner: in `chunks/` the mount's outbox
  (`data/outbox`, replayed at the next mount, before anything else); in
  the tree room, mounted at the root, its own journal. A save with
  nobody to carry it (the wire half gone) is `EIO`, not a silent OK. A
  rewrite in the tree room is one journal line — the old entry's `rm`
  folded into the new `link` — so a full queue refuses the whole of it
  and the old version stands. An outbox line leaves only once the core's
  own journal holds the write — no ack ever outruns the disk. (Robustness
  2026-09-06 DACRU-3, DACRU-5.)
- **The syncer owns the wire; a syscall never does.** fuser answers
  every syscall on one thread, so nothing on it may wait for a node.
  Every room answers from what it holds; what it doesn't hold (a listing
  it never had, the bytes behind a placeholder on `open()`) it hands the
  syncer's courier and waits **at most ten seconds** — then the syscall
  answers `EAGAIN`, the fetch keeps going, and the next `ls` or `open`
  finds it landed or still on its way. Never a frozen mount, whatever
  the node does. A listing the room already holds answers at once past
  its freshness and refreshes behind the answer; offline, the mount
  serves the cache and every ask fails fast for a few seconds rather
  than dialing again. Writes never wait for the wire at all — the line
  is down, the syscall is answered, the courier drains — and a delete
  retries like any other write (nobody answering keeps it; the node's
  final no drops it and the resync shows what stood). A payload bigger
  than ten seconds of link needs a second `open` (the placeholder badge
  says the bytes aren't home yet); `dacru pin` (M3) is the verb for
  fetching ahead. Ctrl-C unmounts, and if something inside keeps the
  mount busy it says so and the next Ctrl-C tries again. (Robustness
  2026-09-06 DACRU-2, §5-D9.)
- **What's hashed is sent until the node took it; a ping is the version
  of record.** `dacru watch` keeps a sent mark beside each folder's
  manifest (`sent.txt`, moved only after the send answered) and sends
  while the two differ, so a wire that failed on the pass that saw new
  files comes back for them next pass, quiet folder or not — "next pass
  will try again" is true. And a value that rides a `chunks/<id>/value`
  ping lands in the tree with its hash, so the next save from this
  machine is made against the version the owner actually holds — no
  avoidable conflict fork. (Robustness 2026-09-06 DACRU-6, DACRU-8;
  landed 2026-09-07.)
- **The verbs know the house.** dacru's own footprint is walls, not
  files: the live mountpoint, the data dir (token, journal, the
  adoption trash), and adopted windows. `ingest`, `rehearse` and
  `watch` walk around all three — `watch ~` beside a mount at `~/tale`
  mirrors the home, never the box's own render of it, and the token
  never rides a manifest; `adopt` refuses a root that *contains* any
  of them (the inverse of its inside-the-mount refusal — adopting `~`
  would rename the trash into itself) and shouts, not whispers, when
  receipted skips (git working trees especially) sit under a
  `hosts/`-pointed target. Windows are already safe in any walk: a
  symlink is recorded, never followed. (Decided 2026-09-07;
  built the same day. A wall is matched by device and inode, never by
  name, so a relative path, a symlink or a second name for the same
  directory all hit the same wall; the live mount is found the way the
  kernel knows it — `/proc/self/mountinfo`, which forgets an unmount by
  itself — with a running mount's marker as a second witness, honored only
  while that spot really is a mount. Each wall is its own receipt line
  carrying no byte count: the house was never bytes of yours we declined
  to carry, and weighing a live mount means asking the node for every
  listing it has. The shout is not scoped to a `hosts/`-pointed target in
  the end — a window into your own tree at the root loses the same bytes.)

### Watching from a second box

Already working, no code involved. The dev lane's nginx listens on
every interface (`listen 8000 default_server` in the rendered front
conf), so another machine on the LAN reaches the same doors at
`http://<dev-box-ip>:8000`. dacru speaks one base URL for everything
it does — `/auth/refresh`, `/kurji/ingest/*`, `/chunk/stream` — and
**the family's record is where that base comes from**: `dacru login
--family <key|invite>` boots the family, stores the record as the active
one, and every later verb dials its plan (`door_url`, family first). The
saved `node` file remains only for an install that chose no family, and
`chunk.localhost:8000` is the dev fallback when nobody ever said
(`dacru/src/lib.rs`).

```sh
# on the laptop: the invite blob the admin pasted (its `at` is the LAN door)
dacru login anna --family '<root, secret, at>'
dacru rehearse ~/photos      # the dry run, against that family
dacru watch ~/photos         # the real thing
```

Mind the dev lane's per-IP rate limits (one request per 2 s, a burst
of 5 — `common::utils::rate_limit`): a back-to-back run sees 429s and
lands slowly. Test and corpus runs set `RATE_LIMIT_FACTOR=1000` on the
services, the way the test lanes do.

## Rooms — the standardization that already exists

No server-side "VFS trait." The genres are real
(`docs/ui/interiors.md`: thought / matter / events / people) and a
universal contract would flatten them. The standard surface is the one
every client already eats: socket resources/views + resource pings,
and the client core's verbs. Per slepau, dacru holds a **client-side
`Room`** — `dacru/src/room`'s trait, worn by `world.rs` for the notes and
`kurji.rs` for the counter — which maps views to the six answers a
filesystem needs:

| question | syscall | chunk | kurji |
|---|---|---|---|
| stable id | inode | proquint `ChunkId` | proquint |
| human name | filename | `ref` = `standardize(title)` | `name` on the record |
| bytes | `read()` | `value` *is* the file | blob over HTTP, `size` known |
| hierarchy | `readdir` | `parents` in the tail block | flat at the dock's top; facet rooms and views are folders under it |
| timestamps | `stat` | `created`/`modified` | `taken` when it's dated, `created` otherwise |
| write meaning | `write`+`close` | whole-value replace → journal | upload spool; replace, not patch |

**The discipline rule:** dacru may only consume views the app could
also render. A room missing a field means the view gets richer (the
app wanted it too) — never a dacru-special endpoint.

**Scope:** chunk and kurji are the v1 rooms. vreji is plausible later
as read-only projections (JSONL per day); auth, samn, zarci have no
file-shaped story and dacru owes them no directory.

### The mount contract — four doors, landed 2026-09-08

`docs/kurji.md` "The mount contract" is built (its seam 4, first half):
a fresh mount's root lists exactly `.by-id/`, `hosts/`, `chunks/`,
`kurji/` — nothing else of ours. The `tree/` door retired: the tree
room (journal, clashes, multi-device merge, unchanged internally) now
mounts **at the root itself**, behind a blocklist of the four door
names (`dacru/src/fs.rs`'s `root_doors`/`is_door_name`). `lookup` and
`readdir` at the root try the four doors by literal name first and
fall through to the tree room for everything else — the same shape as
before, minus the `tree/` name in between. `kurji/` was `media/`'s new
FUSE name first; the slepau, the wire and the routes caught up with
kurji's seam 5 rename (2026-09-08) — `/kurji/*` and nothing else, since
dacru ships with the box it talks to. The facet rooms (`by-date/`, `by-kind/`) moved
under it as `kurji/by-date/`, `kurji/by-kind/` — they're views now
(`docs/kurji.md`), and views live where `kurji/` lives. `.by-id/` is
still `World`'s own directory (`world.rs`'s `BY_ID_INO`); the root
merely wears its name too, so `~/tale/.by-id/` and `~/tale/chunks/.by-id/`
are the same inode.

**The collision rule.** A door always wins its bare name at the root —
`hosts/` predates the doors, and people ingest whole home directories,
so this is a real case, not a hypothetical. A user's own top-level
folder that happens to be named `hosts`, `chunks`, `kurji` or `.by-id`
is never hidden: it keeps its place under `<name>_<id>` (its own
node-side id, once the node has acked it; `<name>_pending` for the rare
window before that), so it's still there, still `cd`-able, just not
under the bare name anymore. The transform lives beside the blocklist
(`shadow_root_name`/`unshadow_root_name`, `dacru/src/fs.rs`) and is
exactly reversible, so a shadowed name still resolves. This is a
first-pass mechanism — a renamed folder is a real, if rare, surprise —
and the second half of seam 4 (view rendering under `kurji/`) doesn't
touch it.

### The views tier — `kurji/<view>/`, built 2026-09-08

The mount contract's second half (`docs/kurji.md` seam 4): every view
the asker has renders as a directory under `kurji/`, past real records
and the facet rooms in the fallback chain (`fs.rs`'s `kurji/` lookup:
real record → facet room → view → `ENOENT`). Nothing new renders a
byte — the counter room's own placeholder/open/read machinery (`dacru
ask #3`'s pattern) answers a view's members exactly the way it answers
the flat listing, because they're the same inode either way: `known`
and the shared blob cache neither know nor care which door a syscall
walked in through.

- **Fetched in two sizes.** `client::counter::views` asks the small
  list (id/name/layout) whole; a view's own members page off
  `views/{id}/paged` — the *same* `CursorQuery` cursor
  `views/all/paged` already uses, one optional `view` parameter grown
  onto `client::counter::records_of` rather than a second protocol.
  Content fetches lazily, the first time a syscall actually descends
  into a view — the root listing's own held-or-`EAGAIN` shape, once
  per view. A `tree` layout's page carries where each row lives on the
  row itself (`paths`), read off the same `DB::place_facts_of` the
  snapshot's `facts/places` door answers from: the mount walks a page at
  a time and has no second door to dial, and the same source means the
  two renderers cannot disagree about where a thing is.
- **The single-view collapse.** With exactly one view, its members
  also answer straight at `kurji/`'s own top (`root_view_lookup`/
  `root_view_rows`) — both forms resolve at once. A second view's
  birth never disturbs the first's own `kurji/<name>/` path; the
  bare-root blend is an affordance of there being exactly one, and
  retires on its own once there are two, rather than guessing which
  view a bare name would mean.

  **The home view never collapses — built 2026-09-22** (`docs/kurji.md`,
  "Views"). Every owner now has exactly one stored home view — the
  library (`root: true`, named `library`, minted by the counter for every
  owner, whether or not they already had views) — so it renders as
  `kurji/library/` like any other view's dir, and the mount reaches it by
  name even in a household that deleted everything else. The collapse's
  own count skips it (`collapse_root`): the bare-root blend was for a
  lone view a person *made*, and the home view is the room's floor, not a
  choice. Without that, deleting the starters would silently turn
  `kurji/`'s own top into the library's members — the whole corpus, attic
  included, not the counter's records the root means. In practice this
  retires the collapse: "exactly one view" now means "the home view
  alone", and a lone view a person made arrives as a second view. The
  mechanism and its tests stay for the shape they describe — a counter
  serving one non-home view
  (`the_home_view_renders_and_never_collapses_the_root_into_itself`,
  beside the existing lone-view test).
- **Filenames from immutable facts.** `Layout.name = Given` reuses the
  flat room's own naming; `Datetime` renders
  `2024_08_01_12_01_01.jpg` — extension always kept — off `taken`
  (falling back to `created`), with a **plain `_2`** on collision
  (`naming::suffixed`'s suffix-before-extension shape, reused, not a proquint:
  two different photos can genuinely share a timestamp). `by-date`
  groups into `YYYY_MM/` subdirectories; `by-person`/`group-by-<label>`
  need meaning data dacru has no door of its own for yet, so everything
  lands in one `ungrouped/` bucket — honestly degraded, never a silent
  misgroup (a follow-up once dacru can ask lanli directly), and pinned
  by `an_unshaped_group_lands_in_ungrouped`.
- **`by-kind` buckets by the eight kind words** — `image/`, `video/`,
  `audio/`, `document/`, `text/`, `archive/`, `code/`, `other/`
  (2026-09-09, kurji's hardening, S3 — `docs/kurji.md`,
  "Hardening (2026-09-09)"). It used to fold everything
  into five mime families of its own making, with `text/*` and
  `application/*` both landing in `document/` — so a checkout's worth
  of source and a pile of zips disappeared into the bucket the PDFs
  were in, and the mount's `by-kind/` and the same view's `kind` filter
  meant different things by the word. The eight are
  `smuni::rules::kind_of_parts`' (`docs/kurji.md`, item 4), and the
  mount reads them off `Record::kind_word`: the node's own word where
  the door sent one (`facts/mine` rows carry `kind`), the same
  mime-then-extension mirror otherwise.

  **A word this build doesn't know is re-derived, never rendered.**
  That is a mount rule before it is a parity rule: a kind word here
  becomes a *directory name*, so a string off the wire must never
  reach a path. An unrecognized `kind` is treated as though the door
  had said nothing — derived like any other row, landing in `other` —
  rather than minting a directory nobody asked for
  (`kind_buckets_speak_the_eight_words`).
- **A `tree` layout is real directories** (item 5's mount half, built
  2026-09-25). `Shape::Tree` was on the wire with nothing here to draw
  it, and the tolerance below is why it could wait. Now a tree view's
  members land in directories whose names are the folders' own:

  - **Boxes are keyed by the lowercased *name chain*, never by path** —
    so three machines' `Downloads` are one box, which is the headline.
    The key is what a box's inode hangs off, so a refresh keeps it (and
    the key itself is stable across a remount, the way a record's id is);
    the label is the first real spelling the page named, so `DCIM` stays
    `DCIM`, sanitized like a record's own filename (`dir_name` is
    `file_name`'s own cleaning).
  - **A record lives everywhere it lives** — a record whose paths name
    two chains is a file in both boxes, the same inode in each (a
    hardlink, which is what it is), one row per box.
  - **A corridor is skipped** — a folder holding nothing directly and
    forking nowhere is a step on the way, not a place: its child takes
    its slot, all the way to the first box that holds something or
    forks. Two boxes that land with one name are two boxes (the web
    draws two frames; a filesystem can't), and the second wears a plain
    `_2`.
  - **No place, or a place directly under a machine, is loose** — the
    view root holds it, beside the boxes. `.librarian` and `.status` stay
    at the view root as before, and `.librarian` says what it draws ("a
    tree of folders, merged by name") instead of apologising.

  **The grid's own arithmetic is deliberately not copied.**
  `web/apps/kurji/tree.js`'s `MAX_DEPTH`, `MAX_BOXES`, `FOLD_UNDER` and
  `MAX_ACROSS` are render choices that fold members away to fit a
  screen, and the lone-top-box lift is one too; a mount that hid a
  member would be lying about the corpus, and a directory has room for
  every box the grid hasn't. The rules are the web's; the folding is not.
  (`a_tree_view_merges_boxes_by_name_across_machines`,
  `a_tree_view_nests_and_skips_corridors`,
  `a_tree_view_keeps_its_box_inodes_across_a_refresh`; the wire half is
  `a_tree_views_rows_carry_the_places_the_places_door_names` in
  `slepau/kurji/src/socket.rs` and
  `a_row_carries_its_places_when_the_door_sends_them` in
  `client/src/counter.rs`.)
- **A layout this build can't draw lists flat** (2026-09-09, kurji's
  hardening, S1 — `docs/kurji.md`, "Hardening (2026-09-09)"). The
  client's `Shape` had five variants and no
  catch-all while the server had seven and a documented degrade, so a
  single view with an unknown layout failed the whole `Vec<ViewMeta>`
  parse and took **the entire `kurji/` views tier** to `EIO` with it.
  Two fixes: the wire tolerates an unknown word as `Shape::Unknown` and
  degrades it to flat in `group_key`, the server's own rule (a render
  can fall back; a question cannot), and the views list is parsed **per
  element**, dropping only the items that can't be read, with one warn.
  One hostile view can no longer take the tier down
  (`an_unknown_layout_renders_flat_never_eio`,
  `one_unreadable_view_doesnt_take_the_list_down`).

  **`tree` is no longer one of those words** (2026-09-25): the client
  knows the variant and the dock draws it (the bullet above), while the
  tolerance stays exactly as it was for a shape nobody has heard of —
  `"tree"` used to land here, and a layout a newer Talebox mints will
  land here next.
- **`.librarian` and `.status`, per view root** (dacru asks #3, #4 —
  re-aimed at views): `.librarian` explains the view itself (name,
  layout, member count) the way a shelf explains its inference;
  `.status` carries the honesty line — how many members are in, and,
  when a meaning filter couldn't resolve, why. The near-miss half of
  the honesty line ("9 more look close") is kurji's `GET
  /kurji/views/{id}/edge`, a REST door the mount doesn't dial (it reads
  views over the socket), so `.status` says what the paged answer
  already carries and never claims the rest. **2026-09-09:** it also
  says when the members are all there but the *order* isn't the one the
  view asked for — a `closest` view whose ranking needed a librarian
  that was quiet answers complete, with a reason, and a view silently
  in the wrong order is exactly the kind of small lie this file exists
  to refuse.
- **No verbs that move a user's file.** `create`/`mkdir`/`unlink` under
  a view dir refuse (`EPERM`, one sentence logged); `mv` into or out of
  a view is the generic kurji-room rename refusal, extended with a
  line naming the fence as the door that will eventually take a
  drop-in — not wired in this room, though the fence itself is built
  (`docs/kurji.md`, seam 3).

Validated in-crate against a fake wire, the same shape M3's dock room
already uses (`dacru/src/kurji.rs`'s views-tier tests) — a real kernel
mount is still the only thing that can prove the FUSE syscall wiring
above this surface.

## The chunk room

A slepau is mountable when its canonical value already reads like a
file, and chunk *is* the existence proof: the value is a complete,
self-describing markdown document. Line 1 is the title and nothing
else — `# Groceries`, never `# Groceries -> losab_barub`. Structure is
the props block at the tail: `parents:`, `id:`, `conflict_of:` and the
`share:` lines, then ordinary props (`album: v1`) — a blank-line-set-off
run of `key: value` lines, so prop-shaped prose stays prose. Zero
transformation between wire, storage, and `$EDITOR`, and truer than it
was: the one line a human reads carries nothing machine, and a note
whose block says `id: tikat_furim` is *that note* wherever it lands —
believed at birth, enforced on every write (`docs/notes.md` §Identity).

### Names — the filename is the ref

- **Line 1 is canon; the filename is a derived view:**
  `standardize(title)` — the same `ref` chunk already extracts. One
  vocabulary for linking and for naming on disk. Line 1 is only the
  title now, so the line it reads is entirely the human's: `->`, dashes
  and brackets are prose (`config/regex.toml`'s `TITLE`;
  `slepau/chunk/src/db/tests.rs::extraction_reads_line_one_and_the_block`).
- **The text names the note.** Every stored note's block carries `id:`
  — its own proquint, the thing the inode, `.by-id/` and every link
  stand for. The door believes a claim once, at birth: a file arriving
  with `id: X`, free, is born as `X`, so a copy back in is *the same
  note*; the server refuses a write that doesn't claim the note it is
  writing (`dbchunk::claim_error`), and a re-mint moves the id in the
  path and in the text together (`dacru/src/world.rs::remap`;
  `client::proto::{set_claim, remint}`). The rule whole is
  `docs/notes.md` §Identity; the pins beside this text are `world.rs`'s
  `a_birth_believes_a_free_claim` and
  `a_save_claiming_another_id_is_refused_and_nothing_moves`.
- **Filename → title inference happens exactly once, at birth**, to
  seed line 1: `touch hello_4.md` → `# Hello 4`. Underscores → spaces,
  runs collapsed, sentence case (first letter capitalized). After
  birth dacru never reads meaning from a filename again — it holds the
  (dir, name) → id map.
- **Ids are never minted from filenames.** `touch trip_konud_gabov.md`
  creates a note *titled* "Trip konud gabov", never a note with that
  id — a filename is no claim, and only the block's `id:` line is
  (`world.rs::a_claim_that_is_no_id_is_not_believed`). This makes the
  clash suffix output-only and defuses the underscore ambiguity
  (ordinary words — "human", "sonar" — are valid proquint shapes).
- Notes **materialize on first parsed title**: no half-notes ride the
  journal. `touch` seeds line 1 so the common case materializes
  immediately, the claim stamped in the same act
  (`world.rs::a_save_without_a_claim_is_stamped_with_the_notes_id`); an
  editor that writes empty first is held in scratch until line 1
  parses.

### Layout — option (b), file always, dir derived

- A note is **always** a file: `groceries.md`. Its path never changes
  when it gains or loses children.
- A note with children additionally projects a sibling dir
  `groceries/` — **derived**, never managed, appears and vanishes with
  its children. `mkdir` is `EPERM`: children are made by making files.
- Multi-parent notes appear under each parent as **hard links** — same
  inode, `st_nlink` counts the edges. Chunk forbids cycles
  (`Graph::put`, since D2), so the DAG walk terminates.
- The mount root is exactly the four doors — `.by-id/`, `hosts/`,
  `chunks/` (the notes), `kurji/` (the counter) — and, past them, the
  user's own tree: the canonical root, mounted here directly since the
  `tree/` door retired (§The mount contract, above). While lanli
  answers, the shelves render under `kurji/` — `by-date/`, `by-kind/`,
  `dups/` today; the set grows with `docs/lanli.md` (`around-<era>/`,
  `by-topic/`, `by-person/`…). Nothing is born at the root (`EPERM`).
- `chunks/` = parentless notes, exactly chunk's own root rule
  (`parents.is_empty()`).
- **`.by-id/`** inside `chunks/`: `konud_gabov.md` hardlinks to the
  same inodes — the path that never moves, the filesystem twin of
  `/x/{id}`. The only place a filename is an id, and there it is the
  whole name.

Every syscall is an edit to the note's own text:

| you do | chunk meaning |
|---|---|
| `echo '# Trip' > groceries/trip.md` | create note under Groceries (parent injected into the block, id minted and claimed) |
| `mv trip.md groceries/` | reparent (the block's `parents:` line) |
| `rm groceries/trip.md` | drop *this* edge (unlink; nlink decrements) |
| `rm chunks/trip.md` | the true delete — the room's root is where it's visibly the last name |
| rename `trip.md` → `cabin_trip.md` | title edit (line 1, and only line 1) |
| edit the block's `parents:` and save | also `mv` — self-describing text doing its thing; named here so nobody files it as a bug |
| delete or retype the block's `id:` and save | the door owns that line: a missing claim — or one that is no id at all — comes back at the save; one naming another note refuses there (`EPERM`) |

Each write here is a **splice** into the note's text: what the edit
does not own — the body, the block lines it never named, the claim —
is copied byte for byte, so a held FUSE buffer's body is never
reflowed (`notci/src/note.rs::splices_keep_the_body_byte_for_byte`).

**`rm -r` aligns with chunk's delete semantics by construction:**
unlinking each child drops an edge (children whose last parent vanished
become parentless — i.e. roots, surfacing in `chunks/`), then the
note itself dies. Deleting a note deletes *that* note; children are
orphaned upward, never cascaded. No special-casing.

### Two refusals — decided (2026-09-06)

- **Rename never clobbers.** `mv a.md b.md` onto an existing note
  answers `EPERM`, deliberately: silently replacing a note by rename is
  the exact loss-shape the journal exists to prevent, so POSIX's
  rename-replaces rule loses this one. Want the name? `mv` to a fresh
  name, or `rm` the incumbent and mean it. (Robustness 2026-09-06
  §5-D8.)
- **The chunks room speaks UTF-8.** Notes are text; a `write()` whose
  bytes can never resume into valid UTF-8 answers `EINVAL` at the call
  and moves nothing — never a U+FFFD mangle at commit. The validator
  carries a tail, since a multi-byte char may straddle two `write()`s;
  only a sequence that cannot become valid refuses. Writes land at any
  offset, so it's the merged buffer that's judged — the bytes before
  and after the write count, and growth (`truncate`, a write past the
  end) pads with NULs, which are text unless they'd cut off a char
  left half-written. The save takes the text it has: a char still
  half-written at an fsync isn't text yet, so it doesn't ride — it
  waits in the buffer for the write that finishes it, and one nobody
  finishes is dropped at the last close, with a line in the log. `cp`
  of a binary into `chunks/` failing at the first bad write, honestly,
  is the feature working — binaries don't belong among the notes; the
  tree room takes any bytes, as a file should. (Robustness
  2026-09-06 §5-D7; built 2026-09-07.)

### Clashes — `<name>_<id>.md`

- Scope is **per directory**, and the namespace includes derived dirs
  (a second "Trip" next to `trip.md` + `trip/` becomes
  `trip_<id>.md` / `trip_<id>/`).
- **The incumbent keeps the clean name**, judged **per device-view**:
  the name this mount was already resolving keeps resolving to the
  same note *here*; the arriving note wears the suffix locally. Two
  devices may disagree about who wears the suffix — paths were never
  promised identical across devices (that's `.by-id/`'s job). What
  each mount promises is stronger: *a path never silently changes
  which note it means under your feet.*
- Empty ref (a title `standardize` empties out — punctuation only,
  say — or otherwise unnameable) degrades to the same rule with an
  empty name: `<id>.md`.
- Filenames truncate at **200 bytes**; truncation manufactures
  clashes, and the suffix rule covers those too.

### Scratch — the atomic-save dance

Only `*.md` names are notes. Everything else (`foo.md.tmp`, `.swp`,
`foo.md~`, `.#foo.md`) lives in **local scratch: per-device, never
journaled, invisible to other devices**. Rename scratch → existing
`.md` = content write to that inode; rename scratch → new `.md` =
birth. Without this, every vim save births a note titled "Foo md tmp".

### Grace names — editors are safe

Editors re-resolve paths on every save (`open(O_CREAT|O_TRUNC)` or the
tmp-and-rename dance); only the fd they briefly hold is inode-stable.
So a retitle/reparent/parent-delete between saves wouldn't error — it
would **silently create a duplicate note** via `O_CREAT`. The fix, in
the spirit of NFS's sillyrename:

When a note's canonical (dir, name) changes, the old entry becomes a
**grace name**:

- **Resolvable, not listed.** `lookup()` returns the same inode;
  `readdir()` tells only the truth. Editors keep saving; `ls`, rsync
  and backups see one file, no duplicates.
- **It reserves the namespace.** A new note claiming a grace name gets
  the clash suffix instead — closing the case where a fresh note takes
  the name and the editor's next `O_TRUNC` destroys someone else's
  content.
- **Directories linger too**: a derived dir survives, hidden, while it
  has grace children — covering the deleted-parent scenario
  recursively.
- **Evicted by TTL (~24h) or unmount only**, persisted in dacru's
  local state, never evicted by being claimed. Grace names exist for
  editor sessions; posterity belongs to `.by-id/`.
- **Rename-on-quiescence:** the canonical rename applies on last
  close, so a save session never races its own rename.

The reservation and the listing move together: a grace name that
appears, re-points or goes away is input to the directory projection, so
that rebuild settles the directory's listing against the table it
writes — project, diff, project again while either moves. A listing
built against a table that has already moved hands a stem out twice, or
takes one back on the next quiet rebuild (2026-09-23, closed the same
day; `dacru/src/world.rs::settle_dir`).

Residual hard case, named: the offline name race (two devices create
`trip.md`, sync converges) is exactly what per-device incumbency above
protects — the losing device's open editor keeps meaning the note it
meant. Conflict copies remain the backstop if content actually crosses.

All of this lives in dacru's path-map module — the (dir, name) → id
table with a `grace` flag and a per-device tiebreak. Chunk never learns
any of it happened; the journal sees ordinary value edits.

## The kurji room — the loading dock

Thinner, and mostly reads. `kurji/` at the mount root (the FUSE name
since docs/kurji.md seam 4; the slepau, the wire and the routes followed
in seam 5), the counter's curated wing as files: real
`name`, `size`, and the date a person means
(`taken` when the record is dated, `created` otherwise); **flat** — the
counter refuses folders and so does the dock (`docs/ui/interiors.md`);
hierarchy over matter is chunk's job, and `mkdir` here is `EPERM`. Two
records with one name are the chunk room's clash rule again, per device:
the incumbent keeps `IMG_1234.jpg`, the arriving one wears
`IMG_1234_<id>.jpg`, and an unnamed record wears its id. This is the
room's own flat listing — "the curated wing" is the pre-views name for
what's now one starter view among others (`docs/kurji.md`: "curated"
now means "in somebody's view"); the asker's own views render beside
it, one directory each, per "The views tier" above.

Placeholders carry correct `st_size`; `open()` is the human gesture that
faults the payload in through the blob cache, and a `read` on a file
nobody opened is `EBADF` — never a fetch a crawler asked for, which is
the inherited rule made strict. `dacru pin <path>` prefetches under the
quota (`--off` lets one go again), `ENOSPC` when it's spent, and what is
pinned is never what goes to make room. The room never dials on the
dispatch thread: a listing it has never held waits bounded and answers
`EAGAIN` past it; one it holds answers at once past its freshness and
refreshes behind the answer.

Writes are births only — drop a file, its bytes spool and one fsync'd
line names them (`upload::Spool`, exactly the app's uploads), the syscall
answers there, and the dock's drainer hands it to the gallery's own
upload door with the file's name on it. **The ack is the journal**, so a
birth survives a wire that is down. Mutation of an existing blob is not a
thing the counter sells, so the dock doesn't either: a rewrite, a
truncate and a rename are `EPERM` with a sentence, and taking a photo
*off* the counter stays the gallery's own gesture.

The blob cache itself (content-addressed local store, fault-in,
pinning under a quota) is **`client`'s to grow, not dacru's**: the app
wants it for offline media too. Dacru wires `open()` to it. The counter's
own view is `client::counter` — the gallery's `views/all/paged` walked
flat over one socket, and the upload door for a birth
(`client::media::post_file`, `conn::MEDIA_POST`). kurji serves
no HTTP listing of its records, so the ask had to be a socket ask and
therefore had to live in `client`; that is a missing client module, the
twin of `client::facets`, and not a dacru-special door. The discipline
rule holds: every field comes from a view the app already renders.

## The facet room — the shelves speak

> **Superseded (2026-09-08, `docs/kurji.md`):** shelves retire in
> favor of kurji's user-made views, and the mount contract shrinks to
> four doors (`.by-id/`, `hosts/`, `chunks/`, `kurji/`) with the root
> itself as the user's tree — the `tree/` door retires into it. The
> verb idea below survives whole as the views' *fence* (drop-in /
> drag-out as tolds); the room it lands in is `kurji/<view>/`.

**What shipped of it**, and where: the fence, as the views tier above
(`dacru/src/kurji.rs`); the shelf's self-explanation, as
`kurji/<view>/.librarian` and the `.status` line; and the
`user.talebox.*` badges on entries (`id`, `pending`, `placeholder`,
`signed_out`, `dacru/src/fs.rs`) rather than the richer caption/tags/
told xattrs, which stay a named ask (lanli's dacru #4). Nothing of the
shelf design's own vocabulary — `by-topic/`, `around-<era>/`, the
`mv`-onto-a-shelf matrix — is a door any surface renders, so the design
that stood here is retired with it.

The user's own tree needs none of this — it stays one hundred percent
human (mounted at the root itself since the `tree/` door retired, above),
and a hand move there is already the strongest word the librarian hears
(kurji ask #7: the move carries its mover).

## The chunk-side PR — landed, then overtaken

M0 asked chunk for two things, and both landed: the hyphen-amnesty
regex tune and the Unicode `standardize`. The format then moved under
the first one (`docs/notes.md`, v2), so what holds is a shorter story.

**1. Titles.** There is no arrow grammar left. `TITLE` is
`^# +([^\n]*)(?:\n|$)` (`config/regex.toml`) — `# ` plus one non-empty
line and nothing else — so hyphen amnesty is no longer a carve-out
at all: `# E-mail drafts`, `# 2024-08 log` and `# A->B notes` are all
just titles, and `->`, `=` and brackets are ordinary prose. Parents,
the claim and the shares left the line for the block at the tail;
`extract` reads line 1 for the title only, and the graph walks
`parents:` (`dbchunk::parent_ids`). The pre-v2 test list that stood
here is replaced by the vector corpus — `config/note_vectors.json`,
curated cases and operation vectors in exact bytes — asserted by
`notci/src/note.rs::the_corpus_extracts_exactly`, one home and one suite
now. There is no JS parser to keep in step at all: "One grammar, Rust
once, and nothing in JS" (`docs/notes.md`); the mount speaks bytes,
the views speak fields.

**2. Unicode `standardize`** (`common/src/utils.rs`) holds as sketched:
NFC, Unicode lowercase, Unicode word chars kept, `-`/space → `_`, runs
collapsed. "Café résumé" → `café_résumé`, "日記" → `日記`, so the
empty-ref fallback is only for genuinely unnameable titles (§Clashes).
The rule is pinned by `standardize_speaks_unicode`; the mount's twin,
which moved with the format from `title.rs` to `note.rs` and then into
`notci`'s one implementation, by
`notci/src/note.rs::standardize_speaks_the_whole_vocabulary`. The
audit item closed clean: refs recompute from values on load, so stored
data self-heals, and the one name that persists across versions, the
pool dataset, kept the old ASCII normalization as its own private
`dataset_segment`. The tidier's line-1 and `share:` substitutions
retired with v2 — what renders is the body, and neither is in a body
(`slepau/chunk/src/format.rs`, `web/common/utils/formatting.js`).

### Two more chunk-side asks — from the 2026-09-10 restructure

Both are node-side doors dacru can only work around, not close.

**1. An `at`-pinned restore.** `POST /chunk/history/<id>/<n>` restores by
*position*. A write landing between a client's read of the list and its POST
shifts every position by one, so the node puts back the version next to the one
the person picked and says nothing about it. `dacru restore` mitigates by reading
that step's words first and comparing them with the note's words afterwards —
two extra round trips, and it can still only report the mix-up after it has
happened. The door that closes it takes the step's `at` (or an opaque step id)
instead of its index, and refuses when it no longer names that step.

**2. An op id on the tree write doors.** Uploads already carry `x-talebox-op`.
The tree's `mkdir`/`link` doors don't, so a crash between the node's 200 and
dacru's own journal ack re-sends the op on the next mount — blobs are
content-addressed so the bytes are free, but the *entry* is deduped only by the
node's name-collision refusal. dacru pins that tolerance with a test rather than
assuming it; carrying the op id would make a replay one entry end to end.

## Milestones — each pays alone

1. **M0 — the chunk PR.** Regex tune + tests + unicode `standardize`.
   Ships value with zero dacru code. Gate: `agent test chunk`,
   `agent test common`, tidier audit.
2. **M1 — read-only mount.** `dacru/` crate, chunk room read path:
   cache-backed `readdir`/`read`/`stat`, hard links, `.by-id/`,
   xattrs, resource-ping refresh. The implementation plan's own note
   says the mount starts read-only; zero conflict surface. Gate: mount
   against a `dev up` node; `grep -r` and a file manager behave.
3. **M2 — writes.** Journal-backed saves, birth (materialize on first
   title, `touch` seeding), clash rule, scratch, grace names,
   rename-on-quiescence, `rm` semantics, `ENOSPC`. Gate: the editor
   gauntlet by hand (vim, VSCode, `sed -i`, the atomic-save dance, retitle
   between saves) against a real node; kill -9 mid-queue and remount.
   (Manual: the tree has no editor script — `test drill`'s kill -9 leg,
   `scripts/test.nu`, is an ingest mid-send, not this.)
4. **M3 — the kurji room.** Blob cache in `client`, placeholders,
   fault-in on open, `dacru pin`, upload births. **Built 2026-09-07.**
   Gate: in-crate, no kernel and no node — `dacru/src/kurji.rs`'s dock
   tests (a flat listing with real sizes and dates, `mkdir` refused, a
   crawler that moves no bytes, `open()` faulting in once, `EAGAIN` on a
   slow fetch, `ENOSPC` with the pin holding, a pin outliving the room,
   the clash rule, a birth spooled and drained, a refusal final and a
   dead wire patient) plus `client/src/counter.rs`'s own.
5. **M4 — daemon polish.** The systemd user unit
   (`dacru/pkg/dacru.service`: `Type=notify`, so the mount is only "started"
   once the kernel has it; a flap that gives up instead of restart-looping;
   a lazy unmount at stop, so a busy mount detaches rather than stranding),
   `dacru daemon [dir]` / `--off` to install it and turn it on — rendering
   the binary you actually ran, so a `cargo install` works with no package —
   and `dacru status`, which now says whether your mount is up, in a line
   and the same facts as `--json` for a machine to read. **Built 2026-09-07.**

Validation stays in-crate: the path map, clash, grace and inference
logic are pure and unit-testable; `client` already has the journal's
tests. The fed lanes are not for this — dacru talks to one node like
any client.

## History — the log holds the move, so you can walk it back

The thesis the brainstorm parked, now tested and built: every version
of a value already passes through the owner's one write door, so **a
retention window of superseded values per note at the owner is
history**, and chunk's note history and dacru's trash are two views of
one thing. It lives in chunk (`db/history.rs`); dacru adds verbs, no
state of its own.

- **What is kept.** Per note, the last **32** records a write replaced,
  none older than **30 days** — a *step back* is `{at, by, was}`: when
  it was replaced, by whom, and the record whole. A delete is one more
  superseding: the record it took goes in as the newest step, which is
  what makes a deleted note a trash entry rather than a hole. A save
  that changed nothing is not a step. Both bounds trim on the way in, a
  whole-map sweep runs at boot and on every delete (the only time the
  trash grows), and an emptied ring leaves no row behind — a log that
  grows forever is a box lying about its size.
- **Where it lives.** A `history` table in the spine, one row per note,
  restated whole on every step — the same shape as the dedupe ring —
  and inside `DBData` at checkpoint time, so a pool head carries it.
  **No op of its own:** history is a fold of the `ChunkSet`/`ChunkDel`
  ops already in the log (`DBData::apply` runs the very `supersede`/
  `delete` the writer ran; `ChunkDel` grew an `at` so a replay stamps
  the trash entry the way the writer did). The step and the value that
  replaced it land in one commit — the two never disagree on disk.
- **Restore is a new version, never a rewrite of history.** Step `n`
  becomes the note's value through the ordinary edit door, so the value
  it replaces is itself the next step back: undo an undo and you are
  where you were. A deleted note comes back under its own id, owner and
  `created` intact — the same note, every link to it working again.
- **Access.** A live note's history answers to whoever can read it;
  restoring one takes write access (the edit door checks). A deleted
  note's history answers to whoever could read the record the delete
  took, and only its owner brings it back; the trash listing is the
  owner's own.
- **The API.** Socket: `chunks/<id>/history` (the list, newest first —
  `{id, n, at, by, modified, title?, bytes}`), `chunks/<id>/history/<n>`
  (that step's value; with any value sent, a restore), `views/trash`.
  HTTP, the same rows: `GET /chunk/history/<id>`,
  `GET|POST /chunk/history/<id>/<n>` (the POST fenced like `/chunks`),
  `GET /chunk/trash`. Not dacru-special — the app's doors too.
- **The verbs.** `dacru history <path>` lists a note's steps;
  `dacru undo <path>` steps back one; `dacru restore <path> --to <n>`
  picks. With no path, `dacru history` is the trash, and
  `dacru restore <id>` brings a deleted note back — the id is the only
  handle it has left. A path is resolved by the mount's own
  `user.talebox.id` badge; an id typed as-is passes through. The verbs
  talk HTTP because a one-shot process can't share the mount's journal
  (the true delete's reason too), and the mount hears the ping and
  refreshes the file like any other edit. `dacru rm` still asks, and
  now tells the truth: the owner keeps the note thirty days.

Left out on purpose: history for the kurji room (the counter sells no
mutation, so there is nothing to walk back), and an offline undo — the
window is the owner's, not the cache's.

## Open questions — parked, not lost

- **`mkdir` friendliness:** start `EPERM`; revisit if humans miss it.
- **vreji room:** read-only JSONL projections, after M3, if wanted.
- **macOS/Windows doors:** File Provider / Cloud Filter are the real
  answers there; the FUSE-agnostic module split keeps them possible.
- **Whole-home adoption — declined (2026-09-07).** The posture for a
  home is `watch ~`, a mount at `~/tale`, and adopted *cold* subtrees:
  the same guarantees byte for byte — anchored, deduped, sealed,
  grep-able from the next machine — with none of the login-path risk.
  The hot set (dotfiles, live databases, the current project) must
  stay local anyway for offline and speed, so a whole-home window
  reclaims almost nothing and prices it in a mount that must be up
  before the session and a quiet-check a live home never passes. If
  it ever returns it arrives as FUSE-passthrough writeback (kernel
  6.9+) with a local-only lane and hot-set pinning — a second summit,
  after 1.0, not a phase.
- **The restructure's named residuals (2026-09-10).** Each was found and
  deliberately left, with its price written down: the ack-clears-dirty
  hole narrowed to a note with two queued lines where the first is acked
  while the second is stuck (a flicker, not a fork); `conn::send_body`
  still dials fresh per file, so takeout pays a handshake each (keep-alive
  needs a real response-body parser); the blob quota is honest, not exact
  (two processes that never feel pressure can each land up to their own
  belief, and the first eviction pass trims the directory to the truth); a
  root listing truncated at the page wall still looks whole to the flat
  room (`counter::records()` drops `complete`); no it-suite drives a dock
  birth against a real node; and no kernel mount was exercised by the
  restructure's tracks — the manual gate should be run before a release.
