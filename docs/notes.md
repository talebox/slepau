# The note — its shape, its identity, and the two devices

> **Status: built, 2026-09-16; swept 2026-09-26 at `c79826f0`** — the
> foundation, `chunk`, `dacru`, the `client`, the app and the web all
> speak v2, the grammar lives in one crate
> (`notci`) that every Rust consumer links, and the tales' own copies under
> `docs/tales/` moved to the block, pinned by
> `slepau/talebox/tests/it/tales.rs`. `agent test`, the web suite and
> `app check` are green — the one dacru failure this line carried
> (`world::tests::the_incremental_rebuild_lands_where_the_full_one_does`)
> was the incremental rebuild leaving a listing built against a grace
> name that moved in the same rebuild; fixed 2026-09-23.
> Supersedes the line-1 grammar in `docs/dacru.md` §The chunk room (title,
> props and parents all move; the mount contract and the syscall table are
> rewritten there to match). Nothing is deployed with real data, so there is
> **no migration**: v2 is the format.

## The format (v2)

```
# The spine 🦴

> 🚪 Side room.

The power went at 2 a.m. — something on the desk had been humming…

id: tikat_furim
parents: nivid_barop
conflict_of: tikat_furim
album: v1
share: public read
```

- **Line 1 is the title**, `# ` + one non-empty line, nothing else ever:
  `standardize(title)` is the mount's filename (`ref`), and no parsed title,
  no note. `->`, `=` and brackets are ordinary prose in it.
- **The props block is the tail**: the trailing run of `key: value` lines,
  counting **only if the line above is blank** — scan back over
  `^([a-z0-9_]+): (.*)$` lines, then require the blank. No blank, no block:
  a body ending in `deadline: friday` keeps those lines as prose.
- **Reserved keys** — `id`, `parents`, `conflict_of`, `share`/`access`;
  everything else in the block is an ordinary prop. Derived fields (`title`,
  `ref`) are computed from line 1 and are **never** shadowed by text.
- **`parents: a, b`** — comma-separated proquints in text order, the same
  split the arrow used. A note is parentless until one says otherwise.
- **`id:` is the note's own id** — every stored note names itself.
- Canonical bytes: `# Title\n\n<body>\n\n<block lines>\n`, one blank line
  before the block, one trailing newline. A note with no props ends at its
  body. Splices preserve every byte they do not own; `build` emits canonical.
- **No version marker.** The growth rule is `docs/doc_format.toml`'s, kept
  for the day there is real data: a field added with a default sense does not
  raise a format; changing what a field means does, and a newer format is
  refused by name.

## Identity — a claim, believed once, enforced always

`id:` is the note's identity in its own bytes; the invariant is total:

- **Every stored note's text names its own id.** A write whose value has no
  claim, or a claim that disagrees with the record id, is **refused** by the
  server (chunk) — loud, at the door, on every write; extraction is already
  on every op, so the check is free.
- **A claim is believed only at birth, by the door.** A file arriving with
  `id: X`: free → the note is born as `X`; taken and byte-identical → nothing
  happens; taken and different → the ordinary conflict copy, never a silent
  overwrite and never an alias. The door's comparison ignores the parent edge
  the destination directory implies (`add_parent` is idempotent, so the same
  parent is not a diff).
- **The door is forgiving locally, the server is strict.** dacru rewrites a
  missing claim before sending (a desktop user who deletes the line gets it
  back) and **refuses** a save that claims a *different* id — an alias
  attempt, failing at save, not at sync.
- **A re-mint rewrites the text in the same breath.** `remint_resource`
  (`client/src/proto.rs`) moves the path only; its callers
  (`conn/session.rs` on `IdTaken`, `demote.rs` on a Fresh conflict) and
  `dacru/src/world.rs::remap` must carry the new `id:` in that same entry.
- **A conflict copy names itself and its origin.** `conflict_value`
  (`slepau/chunk/src/db/conflict.rs`) builds `# Title (op)`,
  `conflict_of: <original>` and the copy's own derived id.

`id:` is not a name and cannot be typed into existence: only a birth adopts
one, and only for an id whose owner said so. `.by-id/` stays a read door.

## One grammar, Rust once, and nothing in JS

The grammar lives once, in `config/regex.toml`, baked by each crate that
needs it and inlined into the web by Parcel. The *region logic* — walking the
tail, splicing a line, rebuilding the block — lives once too, in **`notci`**,
a small pure-Rust crate (no axum: the Android build and the mount link it)
owning `extract`, `build`, the splices, `standardize` and the claim's
`set_claim`. `common` re-exports it (`common::note`,
`common::utils::standardize`), `dacru` and `client` link it directly: one
implementation, three consumers, `config/note_vectors.json` asserting it.

**The web and the app never parse a note's text.** They are field clients —
they read the fields a view carries, they write fields, and the text is
assembled where the bytes are. Four things make that true:

- **Views carry the fields.** `ChunkView` carries `props.title` and
  `props.parents` (the parent ids) and grows **`body`** — the note minus
  title line and block, the last body line's terminator included — and
  `value_short` becomes a *body* excerpt, so a card, a search row and a
  notification render without the block. A field editor takes one newline
  off that terminator (`pages/fields.js`'s `fields_of`); `build`/`set_body`
  write it back, so a save of the stripped body changes no byte of the value.
- **Writes are field-shaped.** The resource table grows one row under
  `chunks/{id}/`: a patch (`title?`, `body?`, `parents?`, `access?`, `base`)
  the server assembles into a value with the note's own block kept intact —
  `id:`, `conflict_of:`, shares and unknown props preserved. A field op
  queues like any other op, and the assembly happens where the value lives.
- **The conflict page's "keep this copy" is a patch too** — not a JS line-1
  splice (`web/apps/chunk/pages/conflicts.js::keep_value`).
- **The mount remains the only whole-value writer**: it holds the text and
  splices the block, and it is the one place a human sees the metadata:
  *the mount speaks bytes, the views speak fields.*

The corpus, `config/note_vectors.json`, pins that implementation: curated
cases (blocks, prop-shaped prose with and without the blank line,
multi-parent, empty bodies, emoji/CJK titles, CRLF, missing trailing
newline), **operation vectors** (`{value, op, args, expect}`, in bytes) and
round-trip properties (`extract(build(n)) == n`, `build` idempotent on
canonical values); `notci`'s own tests assert it.

## The primitive

The v2 splice has three constraints that are not negotiable:

1. **Never re-emit the block from the props map.** Props are a
   `HashMap<String, Value>`; iteration order would differ between replicas,
   and these bytes feed `fnv1a` bases, `Edit.value_hash` and `conflict_id`.
   Edit the block as text, in place, in canonical key order.
2. **Never reflow the body.** `line1_edits_keep_the_body_byte_for_byte` is
   what lets the mount splice into a held FUSE buffer and keep the base
   chain; it stays true for the block.
3. **Every writer produces the same bytes.** The live path, the relay,
   `DBData::apply` and `fold_chunks` must derive identical text for a copy's
   value, or one conflict forks into two ids.

## What is new for me — the member's read

**"Is there anything new?" is a member's question, not a device's, and it
is now asked of one note at a time.** It used to be a single `u64` second per
member for the whole island: two notes shared in the same second could not
both be represented, so opening the newer raised the place past the other and
the other was missed for ever; and because opening a parent raised the place
past every child it drew, *listing* a note read it. The owner's ruling closed
both holes: **listing a note is not reading it; only opening it (the editor)
is.** A read is now one row per (member, note).

**The value is the `modified` second the member saw of that note** — not the
id alone, because a chunk note is edited in place where a tavla node is
immutable: an id-only mark could not bold a note rewritten after the member
read it. Each row answers for itself, judged past when `note.modified >
reads[me][note]` — the same strictly-past rule #304 pinned, now per note. The
second-granularity fight of #304 dissolves: a note is read or not by *its*
row, so two notes in one second cannot shadow one another, and opening a
parent leaves every child it drew untouched.

### The wire

- **`POST /chunk/read {chunk, modified}`** — "this member opened this note
  and saw this second", written by the member, for the member
  (`slepau/chunk/src/db/mark.rs::DB::read_note`). Idempotent and monotone
  **per note**: a second at or before the one held for that note is a no-op
  (`moved: false`) that writes no fact. Answers `{modified, moved}` — the read
  now held. A read is of a note that is the member's to open: `public` is
  refused, and so is a note they may not read (no row is written that could
  clear it the day it is shared).
- **`views/mark → {place, reads}`** (`slepau/chunk/src/socket.rs`,
  `Chunk::ViewMark`) — `place` is the legacy watermark (below); `reads` is the
  member's own rows, keyed by the note's quint. Both are the member's alone.
- `GET /chunk/since → {place, ids}` and `POST /chunk/mark {place}` are
  unchanged (#304's meaning); see "the legacy floor" below.

**`unread` rides every view row** — `ViewType::Notes | Well | Graph | Edit`
(`db/view.rs::ChunkView`), skipped when absent like the house style: `true`
iff this note, or anything below it, is past what the calling member has read.
The walk is `db/graph.rs::Graph::unread`'s, the same descent
`modified_dynamic` takes (children the member may see, once each), but each
note is judged against **its own** read — so a parent row is honest for as
long as a child is new, and a note the member may not read is filtered and
never counted. A row with no member's read state riding it (a public page, a
shared `chunks/<id>` echo) carries no `unread` at all: absent, not `false`.

### The legacy floor, and no rewrite of anyone's past

`marks` is not retyped and no past read is rewritten: a member with no `reads`
row for a note keeps their old `marks` place —
`unread(note) = note.modified > reads[me][id].unwrap_or(place ?? 0)`. So a
member's existing place still means "everything up to that second is read",
and a member who never reads again degrades exactly to today's behaviour. The
legacy `place` keeps #304's own price for those notes: a note stamped in the
place's own second and landing after it is not named, and a clock behind a
place cannot look new.

### What pings, and what is not here

A read that moves pings the member's own devices and nobody else's
(`ends.rs::read_post`, `author = member` so `common::push::news` wakes no
one): `views/mark` (their place and rows) and a bare `chunks` ping, which
makes a client re-ask **every** view it holds — `views/notes` (home's gear
and the cards' bolds) and `views/well/<id>` (the well's crumb bolds, rooted or
not), both of which read `unread` off their rows now
(`web/apps/chunk/store.js::on_message`). A bare `views/notes`/`views/well`
ping would miss every rooted well, which is why the whole-view ping is the
one sent. A no-op writes nothing and pings nobody.

**A deletion is not here.** `Op::ChunkDel` is a real fact, and `/trash` is
where it shows — that listing *is* the deleted notes (`db/def.rs::trash`,
`views/trash`, and a delete's own receipt is filed from it,
`web/apps/chunk/store.js::file_receipt`) — but this read cannot report one: a
deleted note is simply absent from `views/notes`, so nothing in the unread
machinery notices it, and no id-diff does either (the receipt is the client's
delete detector). A clock behind a read is the other remaining hole: a note
written on a box whose clock trails the member's read for it will never look
new.

### What it costs

A read is a fact (`slepau/chunk/src/db/spine.rs::Op::Read`), one log entry per
move, durable and carried in a backup like the rest of chunk's log; a no-op
writes none. The rows live in a table of their own, `reads` (`user → JSON`,
one row per member restated whole like `op_ring`/`history`), read through
`common::spine::table_or_empty` so a spine written before it holds none —
never a retype of `marks`, whose `&str → u64` redb has stored and would refuse
to change. The no-op check reads the live `Reads`
(`db/mark.rs::Reads::raise`) — already in memory. `views/mark` and the
`unread` field are per member: they come off the caller's own claims, and no
other member's view reads them.

### The client half

**A read is the note open in front.** The web writes it
(`web/apps/chunk/read.js`) only while the editor has a note open and the
window is visible and focused (`in_front`, the browser half of the app's
`notify::in_front`), debounced about a second and flushed on the way out — *a
read you did not do is worse than a dot you did not clear*. It marks one note
(`{chunk, modified}`), never a place rounded past what was shown.

**One answer, two surfaces.** Home's gear and chunk's own page both take the
news from the rows themselves: `apps/chunk/store.js::unread$` is
`any_unread(views/notes)`, and the well's crumb and each card are drawn bold
when their row is unread (`@utils/news::has_news`, the one word the gear
uses). No device holds a watermark: the box folds the member's read into each
row, and reading a note anywhere clears the bold everywhere in the same
breath.

**The write road, and the app.** A read is a `POST /chunk/read {chunk,
modified}`, sent quietly (no save indicator). A browser reaches it directly;
the app reaches it the way it already reaches `/tavla/seen` — the web UI's own
`fetchJson` (`web/common/utils/network.ts`) falls through to the bridge's
`fetch` (`app/src/bridge.js`), which carries the request over Tauri IPC to the
core (`app/src-tauri/src/http.rs::forward`), cookie and all. No app-side code
is needed for chunk's read: it is the one road the app's `/seen` already
takes.

## The touch editor

The raw textarea is **the mount's editor** — the block is text and the file
is the interface — and in an island it is a **device setting**, in chunk's
drawer (`web/apps/chunk/comps/Drawer.svelte`) and offered on every screen,
the phone included (owner's ruling, 2026-09-25): `Edit.svelte`'s `raw` is
the setting alone, no width turns it off. What every screen opens unless you
ask for the textarea is the field editor: a title input, one chip row, and a
body that takes emoji and media like the raw door always could.

The editor is an **overlay, not a route**: it opens over whichever screen you
are on, and its address is a query on that same page — `?edit=<id>`, the
note's id. Opening and closing are history moves of their own, so Back closes
the editor and lands where you were and Forward reopens it, and a reload of
that URL comes back with the page **and** the editor open on the note
(`web/apps/chunk/pages/edit_url.js`). The query, not a path, because the
editor also opens from the well's root (`/well/`), where the path names no
note while `/well/<id>` means the note's own page.

That is honest because **the body is the note's body**: `(image/<id>)`,
`(video/<id>)`, `(audio/<id>)` and `/kurji/<id>` are body text, and the server
splices the fields into the note that is there — the same words land exactly
where the raw textarea would have put them.

The chip row is **one row for two kinds of fact** — a parent and a reader —
because both are a name at a thing, each a tap. A share chip is the parent
chip's shape, same `×` and all: it names the person and their level
(`r`/`w`/`a`), and the level is a real button — a tap cycles it. `+ parent`
and `+ share` open the same floating picker; the share one offers the
household's members first (`GET /auth/fed`'s people, asked on the tap that
opens it — auth's own roster, nothing new stored), then the users the notes
already name, the owners they carry and `public` (the one name a note answers
to at `/page/<id>`, the rail's "Copy Static Page Link"), plus whatever is
typed. A roster that cannot be fetched — a signed-out device, no auth,
offline, chunk's own guest door with nobody home — leaves the rows' names as
the floor, and the picker says nothing extra; the menu scrolls, so a household
of twenty is offered whole. Only the note's owner, or someone an `Admin`
share names, gets the editable row; everyone else sees the shares as words
and a sentence saying who may change them. The fence itself is
`DBChunk::try_clone_to`'s — the screen does not offer a write the box would
refuse, and a refusal the box still makes is shown as the box's own word.

Nothing the field editor hides can be lost on save: it sends its fields
(title, body, parents, access) and the base, and the server splices them into
the note that is there — the claim, `conflict_of:`, the props nobody edited
and every block line it didn't name all stay. `access` rides every save like
the rest, collapsed to one entry per user; an unchanged set is written back
as the same `share:` line, so naming it always costs no bytes. Candidate
parents come from `views/notes` (cached, offline-safe), then search while
typing, then the graph for "around me"; offline, a field edit queues like any
other op.

A diff stays raw on purpose — it is a repair tool and should show the whole
truth, block included.
