# chunk's editor — an audit

> **Status: report** (dated audit, 2026-09-23). A *read-and-run* audit of what
> the owner hit when the note editor opened: "the id is showing", "a
> completely empty chunk that doesn't have ANY of the content I put in the
> raw", "editing the name shows nothing on the right side", "typing things
> moves the cursor … again the right side never moves". Each symptom is traced
> to the commit that introduced it, the mechanism at file:line, and the
> smallest version of the fix.
>
> Read at `d4788ddc` (master), in the `mush/96` fork. **No product source
> changed**: the diff is this doc, one row in `docs/readme.md`, and **three
> test files that are red on purpose** — `web/apps/chunk/comps/field_editor.test.js`
> (CH-1), `web/apps/chunk/bindings.test.js` (CH-2) and
> `web/e2e/lane2_store_import.test.mjs` (§6's shared-store breakage, which is
> the lane-2 test `test app` dies of, not a new one). Before them the whole
> unit suite was green (1,057 tests, `node --test "common/**/*.test.js"
> "apps/**/*.test.js" lint_islands.test.js`, 7.7 s); with the two unit pins it
> is 1,060 tests, 1,058 pass, **2 fail** — the pins, and nothing else (the
> third new test is the field editor's own baseline, and it passes). The third
> pin lives in `web/e2e/`, which that glob does not cover: run it by hand
> (`node --test --import ./e2e/aliases.mjs e2e/lane2_store_import.test.mjs`),
> and `scripts/test.nu:250` was deliberately left alone.
>
> Parents to read beside this: `docs/notes.md` (the v2 note, and what the
> field editor owes), `docs/ui/audit_apps.md` (the 2026-09-21 audit of every
> non-kurji app — its **C1** "the editor throws on open", **C3/C4/C5** are
> fixed and not re-reported here; **C2** and **C6** are still owed, §5), and
> `docs/ui/chrome.md` (the tick contract the save reports to).

> **Since fixed** (2026-09-23, `mush/98`, forked from this audit's `mush/96`).
> The findings above are kept as read, evidence and all; each line here says
> what changed.
>
> - **CH-1** — fixed. `typed` means the writer typed: it starts `false`
>   (`FieldEditor.svelte:78`), so a create's seed yields to the note's own view
>   and `fields = fields_of(view)` lands (`:97`). The wipe was this same
>   mechanism — a stale editor saving all three of its fields over a valid base
>   — and it went with it.
> - **CH-2** — fixed. `fields` is an exported prop (`FieldEditor.svelte:48`),
>   assigned (or written through a `bind:`) rather than silently kept, so
>   `Edit.svelte:706`'s `bind:fields` is real and the right pane follows the
>   editor; the bind scan (`bindings.test.js`) is green.
> - **CH-4** — the shape, not a claimed cure: both editable controls are
>   `bind:value` and carry `autocapitalize`/`autocorrect` off
>   (`FieldEditor.svelte:311,367`). **The caret jump is still unmeasured**:
>   chromium shows none (§2.3), WebKit is not on this machine (§8), and the
>   commit says so rather than claiming the symptom.
> - **CH-5** — fixed. The draft retires when the note's view lands
>   (`store.js:430`'s `draft_answered`, called where the view is adopted,
>   `FieldEditor.svelte:92`). A *refused* create never gets a view, so its
>   words stay and `store.test.js`'s two expectations are untouched.
> - **§6** — fixed at the seam, not with another stub. `card` is a name
>   (`"upload"`, `"ingest"`), resolved by the stack through
>   `common/comps/cards.js`; no store an island reads names a `.svelte` any more
>   (pinned in `notifications.test.js`, whose one named exception is
>   `islands.js`, the shell's own loader), and lane 2's command passes.
>   The resolution is a registry rather than a map in `Notifications.svelte`
>   that imports `apps/kurji/Ingest.svelte`, because that import makes kurji's
>   `views.js` reachable as "always on" from six other islands — an atlas
>   render of that shape showed it, so it was not done; the only atlas movement
>   is the honest one (`@utils/utils.js` reaches auth, emojis and login through
>   the stack's own `Upload.svelte`). The lane-2 pin now also installs the four
>   globals a webview has before that import, as `webview.test.js` does — with
>   the `.svelte` edge gone it would otherwise stop at `window is not defined`,
>   which is not the seam it is about.
> - **CH-3** and **CH-6** — untouched; still the owner's calls (§9).

> **Since fixed** (2026-09-24, `mush/103`). The owner's rulings on the two
> items that were theirs to make (§9, items 3 and 4); the findings above stay
> as read.
>
> - **CH-3** — answered: the raw door leaves the hot path. The `<>` toggle is
>   gone from the editor's side column (`Edit.svelte`), and the whole-note
>   textarea is a device setting in chunk's drawer (`comps/Drawer.svelte`) — a
>   labelled row with its state in words, **hidden on a phone** (`is_phone$`).
>   `Edit.svelte`'s `raw` is the setting *and* the pose
>   (`$local_settings$.raw_editor && !$is_phone$`), so the door a phone opens
>   is the field editor, which renders no block: the `id:` line is only ever
>   seen by someone who asked the drawer for the whole note.
> - **CH-6** — partly answered. The raw toggle's missing words are moot on a
>   phone: the phone is never offered the door, and a resize across the 768px
>   line swaps doors on its own (the outgoing editor is flushed first —
>   `Edit.svelte`'s `swap_door`). The field editor — the only door a phone
>   gets — now carries the emoji and media affordances that were `{#if raw}`:
>   `Edit.svelte`'s `editor_typeout` routes to `FieldEditor.typeout`, which
>   types into the body at its caret by the same rule the raw textarea uses
>   (`pages/editor.js`'s `splice_selection`), and the ordinary patch autosave
>   carries the words. The eye toggle still has no words on a phone; that half
>   of CH-6 stands.

> **Since fixed** (2026-09-25, `mush/104`). The owner's caret report, taken as
> the measurement the audit did not have; the findings above stay as read.
>
> - **CH-4** — the guard is in. The body is no longer a `bind:value` control:
>   `FieldEditor.svelte`'s `keep_value` action writes it on an update pass,
>   and only when the value really differs (`typeout` writes it too, by the
>   same rule, plus the selection). So a pass that changes nothing cannot
>   write the control, which makes **a caret move over an unchanged value
>   impossible on any engine** — the title never jumped for the same reason
>   (Svelte guards a text input's write with `input.value !== …`; a textarea
>   gets no such guard, which is what CH-4 flagged). `typeout` and a real
>   external edit still write the control: a change is a change, and its caret
>   move is honest. This is **not** a claim that the owner's engine was
>   measured — WebKit is still not on this machine; what is measured is that
>   the unchanged-value write is gone. `field_editor.test.js` pins both halves
>   (a counting setter sees no write on a no-op pass; an echo with different
>   words still lands), and the same rule holds through a typeout.
>   `Edit.svelte`'s raw textarea needed nothing: it carries no bound value at
>   all, and every write of its `.value` was already conditional (initial
>   fill, hash-heal, diff).
>
> Not audit items, but the same session pinned the other caret routes the
> audit had not traced. **The field body carried the format's frame newline**:
> a view's `body` is the value's body *region* and ends with the terminator
> `build`/`set_body` owe the last body line (`config/note_vectors.json`'s
> `plain_note`: `"# Trip\n\nPack socks\n"` reads back as `"Pack socks\n"`),
> so the echo of every save was a *real* value change to a control holding the
> writer's own text — and a real change moves a caret to the end, down one
> line, on an engine that keeps an equal write still (the owner's).
> `fields_of` now takes exactly one trailing newline off (`pages/fields.js`),
> which the server's own framing makes byte-neutral, pinned pure in
> `fields.test.js` and behaviourally in the DOM lane. And a save's confirmation
> retired `typed` unconditionally, so a keystroke that landed while its save
> was in flight could be replaced by the save's own echo (a real value change
> — the caret goes to the end — and, since the fields and the confirmation
> then read equal, the words were never sent). The confirmation now retires
> `typed` only when the writer is still on what it confirmed
> (`FieldEditor.svelte`'s `save`), pinned by the race test in the same file.

> **Since fixed** (2026-09-25, `master`, direct commits on the owner's
> report). Two of the rulings above are reversed by the owner, in their words:
> the drawer's raw-editor row *"should never be gated (that's the backdoor
> from any device)"*, and gating it by width was *"FORCING the field editor
> onto the user"*. Asked about the preview pane — the same width-decides call,
> one function over — they answered with a device setting,
> `explicit_preview`.
>
> - **CH-3 / CH-6, the phone half — undone.** `comps/Drawer.svelte` offers the
>   row on every screen (`is_phone$` no longer hides it, and the import is
>   gone), and `Edit.svelte`'s `raw` is the setting alone: the width decides
>   nothing about which editor you get. What the 2026-09-24 ruling took for a
>   design — "a phone is never offered the door" — read to the owner as a bug:
>   the stored preference is the writer's, and a small screen must not silently
>   overrule it. `swap_door` stays, and is now simpler to justify: the drawer
>   row is the only thing that can flip the door, and the outgoing editor's
>   words still land before it unmounts.
> - **CH-6's eye, and the pane behind it.** The preview pane was the wide
>   screen's by default (`wants_preview || !is_phone$`): forced open on a
>   desktop, shut on a phone, and the eye that flips it was offered to phones
>   alone because nowhere else could turn it *off*. It is a device setting now
>   — `local_settings$.explicit_preview`, default off — read by `Edit.svelte`'s
>   `showing_preview` and nothing else; the eye is rendered on every screen,
>   and a wide screen with the pane down is one full-width column rather than
>   a half column with a blank half (`.container.previewing`).
>   `edit_preview.test.js` pins both poses on both screens.

## 1. The answer in five lines

1. **The field editor never takes the box's answer for a note a create opened
   on.** `let typed = !!seed` (`FieldEditor.svelte:63`) counts *the create's
   own seed* as the writer having typed, so the view that arrives with the
   note's real words takes the `else if (!base && hash)` branch
   (`:80`) and `fields = fields_of(view)` (`:77`) is never reached. The note
   the owner wrote is exactly this case: created 23:11 UTC, written in the raw
   editor at 23:13 — and the field editor still holds the create's
   `{title:"New Chunk", body:""}`. That is "a completely empty chunk that
   doesn't have ANY of the content I put in the raw".
2. **The right pane can never move, for any note.** `Edit.svelte:706` binds
   `fields` to a component that does not export it, and a `bind:` to a name
   the child's `$$.props` does not carry is a **silent no-op**
   (`svelte/src/runtime/internal/Component.js:23-29`). The preview reads
   `fields?.title ?? seed?.title` (`Edit.svelte:170`) — `fields` is forever
   `undefined`, so the pane renders the *seed* when a create made one
   ("New Chunk", nothing else) and nothing at all otherwise. This is a
   regression from 2026-09-16: before `4e9e6387` the preview read the same
   `value` the textarea held.
3. **The `id:` line is the note's own machine block, and the only surface
   that shows it is the raw textarea** — which `docs/notes.md` reserves for
   *the mount*, not the web island. No component in the tree renders an id
   (grepped); the note's stored value ends `…\n\nid: riguh_habuf\n` and the
   textarea holds the whole value. The raw-mode preview and History's step
   panels show the same block, by the same design.
4. **Typing jank is one unguarded write.** The field editor's body is a
   one-way `value={fields.body}` plus an `on:input` that reassigns `fields`,
   so the compiled update assigns `textarea.value` on **every keystroke** —
   and, unlike its sibling `<input class="title">`, the textarea's write has
   no `node.value !== value` guard (`FieldEditor.svelte` compiled: `:437` vs
   `:458`). Measured in the harness: chromium does *not* move the caret for
   an identical assignment; WebKit — the phone's browser and the Tauri
   webview — is where that write reloads the edit state, and it is not on
   this machine. The one fixable phone defect on the same control is real and
   needs no measurement: the field editor sets neither
   `autocapitalize="off"` nor `autocorrect="off"`, which the raw textarea
   does (`Edit.svelte:685-686`).
5. **Nothing here is mysterious and nothing here is a rewrite.** Three
   one-liners and one small wave (CH-1/CH-5, CH-2, CH-3); the caret is a
   second one-liner (CH-4). And the newest thing in chunk's world — the shared
   store that now imports a Svelte component (`beba0b6d`, §6) — is **not** a
   cycle or an init-order trap: it is clean in the browser and broken for
   `test app`, whose hook cannot load chunk's store any more. The media
   picker's dead-looking "scroll for more" was my fourth finding until the
   runtime disagreed (§2.4) — the scan now proves it works.

## 2. The method — what was read, run and measured

**2.1 Read.** Every file the editor path touches (`pages/Edit.svelte`,
`pages/fields.js`, `store.js`, `comps/FieldEditor.svelte`,
`comps/ChunkCard.svelte`, `comps/ChunkDetails.svelte`, `pages/Views.svelte`,
`pages/Well.svelte`, `pages/History.svelte`, `common/routing/*`), the v2
grammar (`docs/notes.md`), the field's server half
(`slepau/chunk/src/db/view.rs` — the Edit view carries `props`, `body` with
line 1 and the block off, and `value_hash`; a Notes row carries neither
props nor title), and the ten days of history
`git log --since="10 days ago" -- web/apps/chunk` plus `git log -S` per line
(hits listed in §3's table).

**2.2 The owner's own screen, read out of the box.** Read-only, from the dev
lane's chunk db (`/home/rubend/p/talebox/.tmp/chunk.spine.redb`, `grep -a`):
the note was born `# New Chunk\n\nid: riguh_habuf\n`, was written twice
(23:13, 23:16 UTC), and its value now ends with the owner's pasted words
followed by `\n\nid: riguh_habuf\n`. Created 1790118715 = **2026-09-22
23:11 UTC**, i.e. through `actions.chunks.new()` — which is what makes the
seed live: `draft$` rides the create (`store.js:314`).

**2.3 Run.**

| what | command | result |
|---|---|---|
| chunk's own tests | `cd web && node --test "apps/chunk/**/*.test.js"` | 59 pass, 0 fail (3.2 s) — the three pins below are what this audit added |
| the whole suite, before the pins | `node --test "common/**/*.test.js" "apps/**/*.test.js" lint_islands.test.js` | **1,057 pass, 0 fail** (7.7 s) |
| the pins | `node --test apps/chunk/comps/field_editor.test.js apps/chunk/bindings.test.js` | **2 fail, 1 pass** — the empty chunk, and the binding that binds nothing |
| the compiler | `compile(…, {generate:"dom"｜"ssr"})` on `FieldEditor.svelte` / `Edit.svelte` | `bind:fields` → `binding_callbacks.push(() => bind(fieldeditor,'fields',…))`; `fieldeditor_props.fields = fields`; the child's props map is `{ id: 13, seed: 14, flush: 15 }` |
| the caret probe | `web/e2e/pixels/cdp.mjs` (chromium 152, headless, scratch profile) on a scratch page in `/tmp` reproducing the compiled write | one-way `value=` + a state write per keystroke: `{"value":"abXcdef","caret":3}` — **no jump**, identical to `bind:value` |

A fresh worktree has none of `web/node_modules`, `web/tests/fixtures` or
`web/common/optics/gen`; I **symlinked** them from the main checkout (all
three are gitignored, nothing was committed).

**2.4 The hypothesis I disproved, and how.** My first scan flagged
`Edit.svelte:948`'s `bind:trigger_new_items` (the media picker's "load more")
as a second dead binding, because `AllSelectable.svelte:62` exports it as a
`function`, not a `let`. The runtime says otherwise: the compiler's props map
for that component is `{ selected: 0, trigger_new_items: 6 }`, so `bind()`
finds it and the picker's trigger is real. The scan's rule is now
"declared with `export`" (`let` *or* `function`) and it names exactly one
defect. The same check is why the scan does not cry wolf on
`bind:selected` (×4) or `bind:this`.

**2.5 What I could not do.** I did **not** drive the owner's running stack.
No session cookie is reachable without the owner's credentials or the box
key, and the pixels lane is explicitly built to *raise its own stack*
(ports, and the main checkout's `.tmp/pixels`) — both refused by this
audit's own rules. The reproduction is therefore the SSR render (§7) plus
the compiler's own output, not a live screen: the same class of evidence the
2026-09-21 audit of this island had to settle for, and one step further
along, because a component can now be rendered headlessly.

## 3. The owner's words, symptom by symptom

| id | the owner | mechanism (file:line) | introduced by | fixed means | smallest version | size |
|---|---|---|---|---|---|---|
| **CH-1** | "clicking on … shows what seems to be a **completely empty chunk that doesn't have ANY of the content I put in the raw**" — the left pane, title `New Chunk`, body placeholder showing | `FieldEditor.svelte:55,63,71-85`: `fields = seed ?? {title:"",…}` and `typed = !!seed`; the view arriving with the real words takes `else if (!base && hash)` (`:80`) and never assigns `fields_of(view)` (`:77`). The seed is the create's (`store.js:312,314`) and is **never cleared** (`draft$`, `store.js:418`). Server side: the Edit view *does* carry the words (`slepau/chunk/src/db/view.rs`, `ViewType::Edit`) | mechanism `4e9e6387` (2026-09-16); made live by the draft-first create, `b063aed2` (2026-09-21) | a seeded editor takes the box's fields the moment the box answers, and the writer's own words (when there are any) win | one comparison: the seed is not "typed" — clear `typed` when the fields still equal the seed, or key the guard on "the writer changed something" | one-liner |
| **CH-2** | "**editing the name shows nothing on the right side**" · "again the **right side never moves**" | `Edit.svelte:706` `bind:fields` → `bind()` no-ops (`Component.js:23-29`; `FieldEditor`'s props are `{id, seed, flush}`); `Edit.svelte:69` `let fields = undefined`; the preview reads `fields?.title ?? seed?.title` / `fields?.body ?? seed?.body ?? ""` (`:170-171`) | `4e9e6387` (2026-09-16) — before it the preview read `value` (`4e9e6387^:Edit.svelte:138-149`) | the pane follows the fields being typed, per keystroke | `export let fields` on `FieldEditor` (assigned, not mutated) so the binding is real, or hoist the preview into the child | one-liner + the bind's shape |
| **CH-3** | "**the id is showing** — `id: riguh_habuf` sits at the bottom of the editor pane" | the value's own block: the raw textarea holds the whole note, `Edit.svelte:683-703` ("block and all"); `bodyTransform` strips nothing (`formatting.js:32-41`), so the raw preview renders it too (`Edit.svelte:163-170`), and History's step panel does by design (`History.svelte:211`). **No component anywhere renders an `id:`** — a repo-wide grep for `{id}` / `id: {…}` / `id: ${…}` in `web/**/*.{svelte,js,ts,html}` finds none | the v2 format (`docs/notes.md`, "id: is the note's own id — every stored note names itself") + the raw door in the island (`4e9e6387`) | the writing surface does not show a machine header the writer cannot edit | the raw door is the mount's editor: either the island stops offering it, or the trailing block is folded behind one quiet line | owner's call (§9) |
| **CH-4** | "**writing things down in the 'write it down…' feels weird — typing things moves the cursor**" | `FieldEditor.svelte:336-344`: `value={fields.body}` (one-way) + `on:input` reassigning `fields`; compiled update `:458-459` writes `textarea.value` per keystroke with **no** `node.value !==` guard (the sibling `<input>` at `:437-438` has one). Plus: no `autocapitalize`/`autocorrect` off on those two controls (`Edit.svelte:686-687` sets both on the raw one) | `4e9e6387` (2026-09-16) | the caret belongs to the browser while the writer types | `bind:value` on the title and the body + the two attributes | one-liner ×2 |
| **CH-5** | (the amplifier, not a separate sighting) the same note still opens empty minutes after the box answered | `draft$` is set by `actions.chunks.new` (`store.js:314`) and cleared **nowhere** (`store.js:418`) — module scope, so it outlives the island swap and the note for the page's life | `b063aed2` (deliberate: "the words stay" on a rejected create) | a draft that has been answered for stops being a draft | clear `draft$` when the view it names is adopted — and keep `store.test.js:272,307` (the refusal still holds the words) green | one-liner, one test to keep |
| **CH-6** | (the phone, and why "it feels unusable") | two icon-only toggles decide the whole editor: `Edit.svelte:729` (`<>`, tooltip "The field editor" / "Raw text — the whole note, block and all") and `:864` (the eye); on a phone neither shows a word, and the field editor — the one `docs/notes.md` promises the phone — is the *poorer* one (no emoji/media/table, all `{#if raw}`) | `4e9e6387` | the editor says which editor you are in, in words | a visible label on the two toggles (or one first-run line) | one-liner |

Severity order: **CH-1** (the words are not shown — and one keystroke away
from being *replaced*, §4.1) > **CH-2** (the pane the editor exists for never
moves) > **CH-5** (why CH-1 is not a one-off) > **CH-3** (an honest design
decision the owner is overruling) > **CH-4/CH-6** (the feel).

## 4. The drill-down — the two that make it unusable

### 4.1 CH-1 — the seeded editor, and the wipe one keystroke away

**The path.** The owner tapped `+` in the well: `actions.chunks.new()`
(`store.js:312-340`) mints the id, sets `draft$ = {id, fields:{title:"New
Chunk", body:"", parents:[]}}`, sets `editing_id$`, and only then sends the
create. `Edit.svelte` mounts the field editor on that draft: `$: seed =
seed_of($draft$, _id)` (`:66`) → `<FieldEditor {seed} …>` (`:706`) →
`let fields = seed ?? …` (`FieldEditor.svelte:55`) and, crucially,
`let typed = !!seed` (`:63`).

The box answers within a second or two — the note's view, carrying
`props.title` and the body. `FieldEditor` subscribes to it itself
(`:41-46`, `db.subscribeTo(CHUNK.note(id))` + `maybe_request_update`), and
`$: if (view)` (`:71`) runs — with `typed` true, it takes the *second*
branch:

```js
} else if (!base && hash) {
    // A create the box has just answered for: the writer's words stay
    // and the version is the base their next save needed.
    opened = hash;
    base = hash;
}
```

The comment is the intent, and for its case it is right: a writer who typed a
sentence while the box was silent must not have it eaten. But `typed` was
never "the writer typed" — it is "a seed exists", and the seed is *empty*.
The box's words are dropped, `fields` stays the create's, and the editor
paints an empty body forever. The owner then switched to the raw editor
(`<>`), pasted his words (the raw path reads `value`, which is why *that*
path works), switched back — and got the same empty chunk, because `seed` is
still there and `draft$` is never cleared (CH-5).

**Pinned, red.** `web/apps/chunk/comps/field_editor.test.js` compiles the
real component for SSR and renders it with a fake `db`; test 2 hands it the
create's seed and the note's view and asserts the body is the view's words.
It fails with `actual: ''` — the empty chunk, reproduced without a browser.
Test 1 (no seed) passes, which is the proof the harness is telling the truth:
the view path works, and *only* the seed path is frozen.

**The part that is worse than empty.** The editor saves what it holds:
`save()` → `const sent = fields; patch_of(sent, base)` (`:181-182`), and
`patch_of` names **all three fields, always** (`fields.js:48-56`, and why:
a queued run of saves coalesces on the resource alone). So one keystroke in
that stale editor — a title, a chip — writes `{title:"New Chunk",
body:"", parents:[]}` with the base the view just handed over, and the
server splices it: **the note's real body is replaced by an empty one**.
Inferred, not reproduced (no lane drives an input into a real component), but
every link of the chain is verified: the fields it holds are what the render
shows (the pin), the base is set by `:80-84`, and the patch names all three
fields (`fields.test.js` pins `patch_of`). It is one history step to undo —
and it is silent.

**Edge cases a fix must not break.** (a) `store.test.js:272,307` assert the
draft survives a *refused* create (so the words stay); clearing the seed must
not break those. (b) `store.test.js:225-231` pin `seed_of(draft, id)`'s guard
— the crash d4788ddc fixed. (c) A writer who *has* typed while offline must
keep their words when the view arrives: `typed` still has a job, it just
cannot be `!!seed`. (d) The `else if (!base && hash)` branch is what gives a
fresh editor its base — the fix must keep setting `base` even when it adopts
the view (otherwise a save from the create races its own birth).

### 4.2 CH-2 — the binding that binds nothing

`Edit.svelte:69` declares `let fields = undefined;` with the comment "the
fields the field editor holds (bound back for the preview)", and `:706` binds
it. `FieldEditor` never declares `fields` as a prop — its own copy is a plain
`let` (`:55`), and its props map is `{ id, seed, flush }`. Svelte's `bind()`
is:

```js
export function bind(component, name, callback) {
    const index = component.$$.props[name];
    if (index !== undefined) { … }
}
```

so nothing happens: no compile warning, no runtime error, the parent's
variable simply stays `undefined` for the life of the component. The preview
then reads `fields?.title ?? seed?.title` (`:170`) and
`bodyToHtml(fields?.body ?? seed?.body ?? "")` (`:171`) — which is:

- **on a create** (a seed exists): the rendered `<h1>` is the seed's title
  ("New Chunk") and the body is empty, frozen for as long as the editor is
  open. Exactly "a completely empty chunk … that whole side of the editor
  renders empty";
- **on any other note** (no seed): no title at all, and `bodyToHtml("")` —
  the pane is blank even though the editor beside it is full of words.

This is a regression with a clean before/after: `4e9e6387^:Edit.svelte`
computed the preview from `valueTransform(preview_value)` where
`preview_value = value` — the text the textarea held — so the pane followed
the editor. On 2026-09-16 the field editor arrived and the preview was
re-pointed at a variable nobody ever writes.

**Pinned, red.** `web/apps/chunk/bindings.test.js` parses every `.svelte` in
chunk's tree, resolves each component's imports, and asserts every `bind:`
(other than `bind:this`) names something the child exports. It names one
defect and nothing else.

**What a fix must decide.** The preview needs the fields *as they are being
typed*; the field editor owns them. Three honest shapes, smallest first:
(1) `export let fields` in `FieldEditor` and have it **assign** the prop
(`fields = {...fields, body: v}`), which is what a `bind:` needs — a
mutation would move the object without telling the parent; (2) the child
calls a callback prop on every field change; (3) the preview moves inside
`FieldEditor` (biggest, and it would leave `Edit.svelte`'s raw preview
alone). Either way the scan test keeps the binding honest, and the field
editor's own tests keep the seed rule.

## 5. Adjacent, and still owed (not re-found here)

- **`audit_apps.md` C2 is still open, and its right half is a strange
  place.** `Well.svelte:111-122` still splits a card into two invisible
  halves (`Well.module.scss` unchanged since 2023): the left sets
  `$editing_id$` (the editor), the right calls `navigate(chunk.id)`. That
  path is **relative**, so from `/app/chunk/well/` it resolves to
  `/app/chunk/well/<id>` (`common/routing/history.js` → `history.pushState`)
  — the sub-well *rooted at* the note, i.e. its children and a breadcrumb,
  not the note. And a bare `/app/chunk/<id>` (no `well/`) matches nothing:
  `Views.svelte:45-67` has no `:id` route and its nested `Router` has no
  default `Route`, so `pick($routes, pathname)` (`Router.svelte:86`) selects
  nothing and the island renders an empty page. One visible pencil (the
  audit's own fix) and one route decision.
- **`audit_apps.md` C6 is still open**: `Notes.svelte` is imported
  (`Views.svelte:4`) and the drawer's Notes button is commented out
  (`Drawer.svelte:28-41`), so the notes list `docs/offline.md` promises is
  still unrouted.
- **The create's own line is worth a look while the seed is being fixed**:
  `actions.chunks.new` is the only writer of `draft$` and the only place a
  note is born from the web, and its retry lives entirely in the field
  editor's save (`FieldEditor.svelte`'s "a patch with no base is a birth").
  CH-1/CH-5 do not change that contract; they change which fields the editor
  is holding when it uses it.

## 6. The shared code chunk just gained — `media.ts` → `Upload.svelte`

*(the newest change to chunk's world: `beba0b6d` (2026-09-22, "the upload
card") made a **shared store import a Svelte component at module scope**, and
added a `.svelte` loader stub to `web/apps/chunk/store.test.js`)*

**The change.** `web/common/stores/media.ts:5` is now
`import Upload from "../comps/Upload.svelte"` (the upload card handed to
`notifications.add({card: …})`); `Upload.svelte` pulls `Lanes.svelte`,
`@utils/uploads` and the notification store. Chunk imports that store at
`web/apps/chunk/store.js:13` (`import media from "@stores/media"`) and
re-exports its actions.

**Cycle and init order: none — the hypothesis is disproved.** A walk of the
real graph (Parcel's alias table + extension inference, 254 modules from
`media.ts` and from every chunk entry, the cycle detector validated against a
synthetic pair) finds no cycle, and no module-scope behaviour that could
throw: the only module-scope *calls* in that closure are pre-existing
(`stores/bridge.ts`'s Tauri sniffing), and Svelte's compiled output — checked
here — is imports and declarations only. The notification subscription is
inside the instance function, the CSS is injected at mount, and Parcel emits
it as its own asset (`parcel-transformer-svelte-v4/index.js:92`). No TDZ, no
init-order hazard, nothing to fix.

**What it costs.** Every importer of `@stores/media` now carries two
components: chunk's `island.js`, `home.js`, `preview.js`, `inline.js` and
`search.js` (through `InlineNote` → `store.js`), kurji's island, zarci and the
shell bundle; `page.js` does not (it is only `diagrams.js`). The repo's own
build (`node node_modules/.bin/parcel build --no-source-maps --no-cache`,
exit 0) names the assets: `Upload.svelte` 103 B CSS / 4.8 kB JS,
`Lanes.svelte` 881 B / 3.6 kB, and `.upload.svelte-…{width:20rem}` in five
stylesheets. That is a *little* fat, not a defect. **The layering inversion is
the real story** — a shared *store* naming a *view* — and nothing in the repo
polices it: `lint_islands.test.js`/`.js` check cross-island **link
spellings**, never imports or store layering.

**The real breakage: lane 2 cannot load chunk's store any more.** `test app`
runs its webview scenario as
`node --test --import ./web/e2e/aliases.mjs web/e2e/webview.test.js`
(`scripts/test.nu:250`, `docs/app_testing.md:113`), and
`web/e2e/webview.test.js:335` imports `../apps/chunk/store.js` — which now
reaches `Upload.svelte`. The lane's hook has the alias table and the extension
rule but no `.svelte` shim, so the import throws before a single assertion:

    TypeError [ERR_UNKNOWN_FILE_EXTENSION]: Unknown file extension ".svelte"
    for …/web/common/comps/Upload.svelte        (web/e2e/aliases.mjs:104)

Verified in this worktree, not taken on report:
`cd web && node --test --import ./e2e/aliases.mjs e2e/lane2_store_import.test.mjs`
→ **1 pass, 1 fail** (the pass is the control — `@stores/notifications`, which
has no `.svelte` edge, loads fine under the same hook; the fail is chunk's
store). The pin is
`web/e2e/lane2_store_import.test.mjs`, committed red with the others.

**Is the `store.test.js` edit test-only plumbing, or did it hide a breakage?
Both, and the honest answer is the second.** The six added lines

    if (spec.endsWith(".svelte"))
        return next("data:text/javascript,export default class {}", ctx)

are *correct* for that file — it never mounts a card — but the stub lives in
one test while the import lives in a shared store, so the unit suite stays
green (1,057 pass) while the lane-2 hook is broken. The fix is a decision:
(a) the same stub in `e2e/aliases.mjs` (a seam, not a lie — that lane never
mounts a card either), or (b) stop a shared store naming a view: have
`notifications.add` take a *name* the stack resolves, which
`common/comps/Notifications.svelte`'s `card` seam is already shaped for.

**The `card` seam itself: inert.** A Svelte class now rides a notification
object. Nothing serializes or clones notifications (greps for
`JSON.stringify`/`structuredClone`/`postMessage`/`localStorage` around them
find nothing; `app/src` and `client/src` never see them), and the object
already carries a `setTimeout` handle — so the class is dropped by a
`JSON.stringify` that never happens. Rule it out.

**What is not verified.** Chunk's island bundle identity in a bare
`parcel build apps/chunk/island.js` — that invocation is a silent no-op when
`package.json` has a `targets` field (it prints "Built in 249 ms" and writes
nothing), so the bundler's agreement comes from the repo's own build
(`scripts/build.nu`), not from a bespoke one. `test app` itself was not run
(it raises its own stack); the unit and lane-2 findings above are what it
would hit.

**Provenance, plainly.** The graph walk, its cycle detector and the build's
byte counts are a **scratch probe's** (not committed; run in this audit's own
fork, the detector validated against a synthetic cycle). The lane-2 failure,
the `store.test.js` masking and the `card`-seam greps were **re-run in this
worktree** by the audit, and the pin in §7.3 is the audit's own copy.

## 7. The pins

Three files, all committed red on purpose: the audit's strongest evidence,
and each one what the fix will need. **All three are green as of 2026-09-23**
(`mush/98`; the note above §1 says how each flipped).

1. **`web/apps/chunk/comps/field_editor.test.js`** — the mounted-component
   lane the 2026-09-21 audit said was missing ("a mounted-component lane is
   the honest pin — lane 3 (pixels) is still a plan and no jsdom exists in the
   tree"). It is not a browser: Svelte 4 compiles a component for **SSR**
   (`generate:"ssr"`), and an SSR component renders in plain node, running its
   `$:` statements once, in order — which is exactly the open path. It stubs
   `../store` (a `data:` module, no socket) and renders the real
   `FieldEditor.svelte`. Run:
   `node --test apps/chunk/comps/field_editor.test.js`. Test 1 (a note with
   no seed opens on the view) passes; **test 2 (a seeded editor takes the
   view's words) fails** — CH-1.
2. **`web/apps/chunk/bindings.test.js`** — the compiler lint that Svelte does
   not have: every `bind:` on a component names something the child exports.
   Run: `node --test apps/chunk/bindings.test.js`. It names
   `Edit.svelte:706` — CH-2 — and nothing else (the six other component
   bindings in the tree are real; §2.4).
3. **`web/e2e/lane2_store_import.test.mjs`** — the shared-store breakage of
   §6, in the lane that hits it: the chunk store's import throws under
   `web/e2e/aliases.mjs` (and its control — the notification store — does
   not). It is the pin `test app` would need, and the one a fix for §6 turns
   green. Run: `cd web && node --test --import ./e2e/aliases.mjs
   e2e/lane2_store_import.test.mjs`.

For CH-5 a fix will want one more assertion in `store.test.js`: a draft whose
note the box has answered for is no longer a draft (and the refusal case at
`:272,307` still holds its words). For CH-4 nothing in the tree can pin the
caret without a DOM lane; the honest pin is the *shape* (both controls
`bind:value`, and the two attributes) — which the fix's own review can see.

## 8. What this audit could not verify

- **The caret jump on the owner's device.** Chromium 152 assigns `.value`
  with the identical string and the caret stays (measured, §2.3). WebKit —
  iOS Safari, and the Tauri webview on Linux (`webkit2gtk`) and macOS
  (`WKWebView`) — is where that write reloads the edit state, and there is no
  WebKit on this machine to measure. So: the *write* is proven in the
  compiled output; the *symptom* is inferred from the engine the phone and
  the app use. If the owner's phone is Android/Chrome, this is not the cause
  and the alternative (the soft keyboard over a fixed 100%-tall pane with no
  `interactive-widget` in the shell's viewport, the body's
  `flex-grow:1;min-height:40vh`) is the one left — also unmeasured.
- **The wipe of §4.1** — the same mechanism as the pinned CH-1, with no lane
  that can type into a real component.
- **Which control "the id editor" is.** It is not a label in the code: the
  only names on that screen are tooltips (`Edit.svelte:729`, `:775`, `:800`,
  `:824`, `:838`), two of which are odd on a phone where nothing can hover.
  The reading this audit's evidence supports is the field-editor toggle
  ("The field editor") and the pane that renders empty; the alternative is
  the Copy Id button (`:800`), whose only feedback is a corner toast. If the
  owner meant something else, CH-1/CH-2 stand on their own.
- **Whether field mode ever showed the id line.** No field-mode surface
  renders an id (§3, CH-3), so the id must have been seen in the raw editor,
  its preview, or History. If it was seen *in field mode*, this audit has no
  mechanism for it and would want a second look.
- **The stack itself.** Not driven: no credentials, and the pixels lane
  raises its own stack and writes outside the worktree (both refused).

## 9. What the owner is being asked to rule on

1. **CH-1 + CH-5** — one wave or two? The fix is small (the seed is not
   "typed"; a draft retires when the box answers), but it touches the create
   contract `b063aed2` built, and `store.test.js` guards it.
2. **CH-2** — which shape: the binding made real (`export let fields`) or the
   preview moved into the field editor? The first is smaller and keeps the
   two-editor layout; the second removes a class of bug.
3. **CH-3** — the raw door in the web island: keep it and fold its block,
   or take `docs/notes.md` at its word ("the raw textarea stays for power
   users **on the mount**") and let the island offer only the field editor?
   This is the one item here that is a design decision, not a defect.
4. **CH-6** — the two toggles get words on a phone (and whether the field
   editor should get the emoji/media affordances the raw one has).
