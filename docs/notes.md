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

## Why

A note's file carried no identity. Ids are proquints minted at birth
(`client::proto::mint_op()`, a random `u32` — never derived from bytes or
names, `dacru/src/world.rs::try_birth`: "Ids are never minted from filenames
— always fresh"), and refs on line 1 named parents *by id*. Copy a note out
and back in and the copy is a stranger with a fresh id, its `->` refs dead —
and structure (`# Title -> losab_barub`) was welded into the one line a human
reads, so the tales' corpus rules exist to apologize for it
(`docs/tales/README.md:80`).

Two devices want opposite things, and both are right:

- **The mount and the desktop** want the metadata *in the file*: a `cat`, a
  `grep`, a copy to a USB stick, and the note is still self-describing. That
  is already the promise — "the value is a complete, self-describing markdown
  document… zero transformation between wire, storage and `$EDITOR`"
  (`docs/dacru.md` §The chunk room).
- **The phone and the tablet** want a field editor and a relationship picker:
  small screens, no cursor, and copy-pasting an id is the worst gesture there
  is.

One format answers both: **line 1 is the human's title; the machine header
lives at the end of the note; the views read fields, never text.**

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

Rules:

- **Line 1 is the title**, `# ` + one non-empty line. Nothing else, ever. It
  is still what `standardize(title)` turns into the mount's filename (`ref`),
  still the birth gate (no parsed title, no note), and under v2 it may
  contain `->`, `=` or brackets as ordinary prose.
- **The props block is the tail.** The block is the trailing run of
  `key: value` lines, and it counts **only if the line above it is blank**.
  The scan is from the end: walk back over lines matching
  `^([a-z0-9_]+): (.*)$`, then require a blank line before them. No blank
  line, no block — those lines are the human's prose. That single rule is
  what keeps a body ending in `deadline: friday` from becoming metadata, and
  it replaces today's hazard where a prop-shaped line *anywhere* in the value
  shadows a derived field (`config/regex.toml:8` compiled `(?m)`,
  `DBChunk::extract` scanning the whole value: a typed `title:` overwrites
  the heading's, a typed `parents: a, b` silently empties the graph).
- **Reserved keys** — `id`, `parents`, `conflict_of`, `share`/`access`.
  Everything else in the block is an ordinary prop (`album: v1` in kurji's
  albums keeps working). Derived fields (`title`, `ref`) are computed from
  line 1 and are **never** shadowed by text.
- **`parents: a, b`** — comma-separated proquints in text order, the same
  split the arrow used. A note is parentless until one says otherwise.
- **`id:` is the note's own id** — every stored note names itself.
- Canonical bytes: `# Title\n\n<body>\n\n<block lines>\n`, one blank line
  before the block, one trailing newline. A note with no props ends at its
  body. Splices preserve every byte they do not own; `build` emits canonical.
- **No version marker.** There is no old data to tell ours apart from. The
  growth rule is `docs/doc_format.toml:16-20`'s, kept for the day there is
  real data: a field added with a default sense does not raise a format;
  changing what a field means does, and a newer format is refused by name.

## Identity — a claim, believed once, enforced always

`id:` is the note's identity written into its own bytes, and the invariant is
total:

- **Every stored note's text names its own id.** A write whose value has no
  claim, or a claim that disagrees with the record id, is **refused** by the
  server (chunk). Loud, at the door, on every write — the write path already
  extracts on every op, so the check is free.
- **A claim is believed only at birth, by the door.** A file arriving with
  `id: X`: free → the note is born as `X` (this is the whole point — a copy
  back in is *the same note*); taken and byte-identical → nothing happens;
  taken and different → the ordinary conflict copy, chosen by the ordinary
  base machinery, never a silent overwrite and never an alias.
  The door's comparison ignores the parent edge the destination directory
  implies (`add_parent` is idempotent, so the same parent is not a diff).
- **The door is forgiving locally, the server is strict.** dacru rewrites a
  missing claim before sending (a desktop user who deletes the line gets it
  back, like any other field the door owns) and **refuses** a save that
  claims a *different* id — that is an alias attempt, and it fails at save
  with a message, not at sync.
- **A re-mint rewrites the text in the same breath.** `remint_resource`
  (`client/src/proto.rs`) moves the path only; its callers
  (`conn/session.rs` on `IdTaken`, `demote.rs` on a Fresh conflict landing)
  and `dacru/src/world.rs::remap` must carry the new `id:` in the same
  journal entry. `remap` already corrects children; under v2 it corrects
  their `parents:` instead of their line 1, and its own `id:` too.
- **A conflict copy names itself and its origin.** `conflict_value`
  (`slepau/chunk/src/db/conflict.rs`) builds `# Title (op)` plus
  `conflict_of: <original>` plus the copy's own derived id — today it copies
  the loser's line 1 wholesale, which would be a copy claiming the original's
  identity.

`id:` is not a name and cannot be typed into existence: only a birth adopts
one, and only for an id whose owner said so. `.by-id/` stays a read door
("the only place a filename is an id, and there it is the whole name") —
with the claim in the text, a plain `cp` back works through any path, which
is the gesture that started this.

## One grammar, Rust once, and nothing in JS

The grammar lives once, in `config/regex.toml`, baked by each crate that
needs it and inlined into the web by Parcel. The *region logic* — walking the
tail, splicing a line, rebuilding the block — lives once too, in **`notci`**:
a small pure-Rust crate (regex, serde, unicode-normalization; no axum, so the
Android build and the mount can both link it) that owns `extract`, `build`,
the splices, `standardize` and the claim's `set_claim`. `common` re-exports
it — `common::note` and `common::utils::standardize` are those same functions
— and `dacru` and `client` link it directly. That is what retired dacru's
hand-written twin, the pin test that kept the twins honest, and the client's
narrow claim-only copy: one implementation, three consumers, with
`config/note_vectors.json` asserting it.

**The web and the app never parse a note's text.** They are field clients:
they read the fields a view carries and they write fields, and the text is
assembled where the bytes are. There is no JS twin and no drift to fear,
because there is nothing in JS that could drift. Four things make that true:

- **Views carry the fields.** `ChunkView` already carries `props.title` and
  `props.parents` (the parent ids). It grows **`body`** — the note with the
  title line and the block removed, the terminator the last body line owes the
  block included — and `value_short` becomes a *body* excerpt, so a card, a
  search row and a notification render without the block ever being in their
  hands. That terminator is the *frame's*, not the writer's: a field editor
  takes exactly one newline off it (`pages/fields.js`'s `fields_of`), because
  `build`/`set_body` write it back for a body whose last line has none — so a
  save of the stripped body changes no byte of the value, while echoing the
  frame would be a real change to a control the writer is typing in.
- **Writes are field-shaped.** The resource table grows one row under
  `chunks/{id}/`: a patch (`title?`, `body?`, `parents?`, `base`) that the
  server assembles into a value with the note's own block kept intact —
  `id:`, `conflict_of:`, shares and unknown props preserved. A field op
  queues like any other op, so editing offline still works, and the assembly
  happens where the value lives.
- **The conflict page's "keep this copy" is a patch too**, instead of a JS
  line-1 splice (`web/apps/chunk/pages/conflicts.js::keep_value`, which
  reimplements in JS what `db/conflict.rs` does in Rust).
- **The mount remains the only whole-value writer** — it holds the text, it
  splices the block, and it is the one place a human sees the metadata.
  That is the division: *the mount speaks bytes, the views speak fields.*

The vector corpus, `config/note_vectors.json`, is checked in for that one
implementation: curated cases (plain notes, notes with blocks, prop-shaped
prose with and without the blank line, multi-parent, empty bodies, emoji/CJK
titles, `->` inside a title, unknown keys, CRLF, missing trailing newline)
plus **operation vectors** — `{value, op, args, expect}`, in bytes — and the
round-trip properties `extract(build(n)) == n` and `build` idempotent on
canonical values. `notci`'s own tests assert it.

## The primitive

There was no props-splice in the stack when this was written:
`notci/src/note.rs::splice` knew line 1 only, `dbchunk::r#override` strips
and appends at EOF, and `conflict_value` string-formats whole values. v2
needed one, with three constraints that are not negotiable:

1. **Never re-emit the block from the props map.** Props are a
   `HashMap<String, Value>`; iteration order would differ between replicas,
   and these bytes feed `fnv1a` bases, `Edit.value_hash` and `conflict_id`.
   The block is edited as text, in place, with canonical key order when it is
   built.
2. **Never reflow the body.** `line1_edits_keep_the_body_byte_for_byte` is
   what lets the mount splice into a held FUSE buffer and keep the base
   chain; it stays true for the block.
3. **Every writer produces the same bytes.** The live path, the relay,
   `DBData::apply` and `fold_chunks` must derive identical text for a copy's
   value, or one conflict forks into two ids.

## The touch editor

The raw textarea is **the mount's editor**, where the block is text and the
file is the interface — and in an island it is a **device setting**, tucked
into chunk's drawer (`web/apps/chunk/comps/Drawer.svelte`) and offered on
every screen, the phone included (owner's ruling, 2026-09-25): that row is the
backdoor from any device, and `Edit.svelte`'s `raw` is the setting alone — no
width turns it off. What every screen opens unless you ask for the textarea is
the field editor: title input, parent chips, and a body that takes emoji and
media like the raw door always could. That is honest
because **the body is the note's body**: `(image/<id>)`, `(video/<id>)` and
`/kurji/<id>` are body text, and the server splices the fields into the note
that is there — the same words, typed at the body's own caret, land exactly
where the raw textarea would have put them, and the syntax does not change.

Nothing the field editor hides can be lost on save, because it never
assembles a value — it sends the fields it changed and the server keeps the
block. Candidate parents come from `views/notes` (cached, offline-safe)
first, then search while typing, then the graph for "around me"; the ids the
chips need already ride `props.parents`. Offline, a field edit queues like
any other op and is assembled on drain.

A diff stays raw on purpose — it is a repair tool and should show the
whole truth, block included.
