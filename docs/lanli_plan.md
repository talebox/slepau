# lanli, as a library — the state moves to kurji

> **Status: stage 1 landed 2026-10-10 — `f7a1d7cc` (this plan), `d52ea765`
> (the store becomes a door), `4cfa885f` (kurji holds it), `da860d95` (the
> witness, and the two wires it found dead), `b8f360bb` + `f4b28e53` (the
> version keys and a door found after a late boot). **Stage 2 landed
> 2026-10-10.** **Stage 3 landed** (the loop becomes a kurji task, the
> listener goes, the contracts stay the library). Stage 4 unbuilt. Swept at
> `8900810f`.**
>
> What stage 1 moved: kurji owns a fresh `<home>/library.spine.redb` and
> serves the derived columns and the register (`GET /about`, the four
> librarian-gated `/librarian/*` doors lanli writes through); lanli's
> process loads its state from kurji at boot and commits every durable row
> back through it. **Every derived key names the capability**
> (`smuni::judgment::key_for` over `models.{quick,hear,judge}`), never the
> bound row's name — which is a mutable binding and no identity — and a
> cached row whose `model` is not the one now in force for that capability is
> **not an answer**: the read is a miss and the question is asked again
> (`smuni::judgment::in_force`, `DB::answer`). The vector sidecar keeps the
> opposite rule on purpose (§3): it is keyed by the embedded model's own
> identity. What did *not* move is everything below stage 1: the read path,
> the loop and the listener are still lanli's, and the hop is still there.
>
> **What stage 2 moved** (§5.2): the read path is kurji's, and the hop it
> cost is gone. kurji's views answer the meaning filters and the order
> in-process, out of the store it already held (`db::views::lanli_resolve`,
> `lanli_closest`, `lanli_say` and `lanli_unsay` are calls into
> `lanli::db::DB`, and the `reqwest` client, `lanli_url` and the
> `POST /resolve` fallback went with them); kurji serves the read doors the
> shipped callers use (`read.rs`: search, told, members, resolve, guesses,
> vocabulary, devices, marks, colours, anchors) at the paths lanli serves
> them under today, and the two facet-view socket resources as well.
> The callers moved with the doors: tavla's tools dial `ctx.kurji_url` (its
> `lanli_url` knob is gone), `client::facets::STREAM` is `/kurji/stream`, and
> the kurji island's reads are `/kurji/*`. lanli's crate, its routes, its
> loop and the listener are untouched — that is stage 3. *Witness:*
> `slepau/talebox/tests/it/lanli.rs::the_read_half_answers_with_lanli_gone`
> — a real box, one picture through the real pipeline, then the librarian
> **killed**: a meaning filter, search, a `near` clause and `/about` all
> answer out of kurji's own rows.
>
> **What stage 3 moved** (§5.3): the loop is kurji's own task
> (`kurji::derive` — one round per wake, debounced, retried, cancellable at
> shutdown, weighed against conversions through `DB::derive_in_flight`, and
> `202`-shaped at `POST /kurji/derive`); there is no lanli process, no
> `/lanli/*` route, no `[slepau.lanli]` row and no `lanli:read` grant. The
> sweep reads the store it lives in (`DB::facts_page`, `Tree::readdir`)
> instead of kurji's doors, and the pass reads the bytes it needs in process
> (`derive::bytes::Store` — a blob, a rendered thumb, an excerpt) and hands
> them to `lanli`'s contracts as bytes. §5.3's own as-built list, including
> where this plan's draft was wrong about the code, is there. *Witness:*
> `slepau/talebox/tests/it/lanli.rs::the_loop_derives_with_lanli_gone` — the
> it-suite walking ingest → derivation → view with `lanli` absent from
> `config/routes.toml`.
>
> This file owns the change. `docs/lanli.md` is the record of what the
> librarian is *today*; it is rewritten (or folded into `docs/kurji.md`) in the
> commit that lands stage 4, and this file is deleted in that same commit. Where
> this plan and the records disagree, this one is newer and says so here.

The owner's ask (2026-10-10): *"move all state/derived data to kurji and leave
lanli as a thing to ask for if we need something derived that depends on a
model … lanli is the messy thing that deals with how do I turn X into Y."*

**The shape, one sentence.** *kurji owns what is known and what is asked; lanli
is the library that knows how to turn X into Y.* Every read is kurji's, and the
mind holds no state, no clock and no door.

## 0. Why a library and not a service

A `node = true` slepau is not a process. `slepau/talebox` carries every node
service in one binary, and `config/routes.toml` gives kurji 4003 and lanli 4009
— two routers in one pid on the household box. So the boundary between them
today is a localhost HTTP call a process makes to itself, and what stands
behind it is a governor, a second spine, a second fold, a second dataset and
the degradation paths every caller keeps for a service that might not be there.

It buys none of what a process boundary buys: not a failure domain, not a
restart unit, not a resource boundary — the GPU and the disk are shared either
way. It costs a hop on the read path and two copies of every fact about a
record.

A boundary that does earn its place survives here: the code keeps one — the
mind becomes a crate — and build-time removability keeps one, because
`optional` is a cargo feature.

## 1. What lanli owns today, and where each half goes

| today | what it is | becomes |
|---|---|---|
| the **ask** | cap→row resolution (`models.*`), the look/hear/judge/embed prompt contracts, the reply parse, the refusal taxonomy, a deadline per call | the `lanli` **library** |
| the **loop** | the sweep, the pass, the per-sweep budgets, "what still needs deriving" | kurji's **task queue** — weighed, cancellable, `202`-shaped |
| the **read half** | `resolve`, `near`, `search`, `about`, `grouping`, `when`, `render` | kurji's **views**: queries over rows kurji already owns |
| the **store** | facts, judgments, vectors and their offsets, `told`, profiles, the arrival and rhythm groupings | kurji's **spine** and **cache** |
| the **math** | the floor rules, the near-dup ladder, the f16 sidecar format, the embedded model | `smuni` — already a library, unchanged |
| the **shell** | `serve`, `ends`, `socket`, `relay`, the governor, the `/lanli/*` routes | **deleted** |

The split is not "meaning versus bytes" — that line stays exactly where
`docs/lanli.md` draws it. It is **who remembers**: meaning is derived, and what
is derived is remembered with the bytes it came from.

## 2. The library's face

- **`lanli`, the crate**, beside `smuni`, `notci`, `pool` and `client`. The
  name survives the listener, so the record's own sentence stays literally true
  — *kurji links lanli to derive meaning from facts* — where today it needs the
  reader to know that "states" means "serves over HTTP".
- **It takes X and returns Y.** X is the thing itself: bytes, a slice, words.
  Never a `b3`, never a fetch. The mind does not know kurji's doors, holds no
  token, and scopes nothing by owner — which retires the librarian-only class
  of door (the thumb and the listen excerpt are gated that way *only* so the
  mind could fetch its own input), and leaves the visibility rule in one place,
  where the bytes are.
- **It holds nothing.** No spine, no cache of its own, no clock. A judgment it
  computed is a row kurji writes; the next ask finds it there or asks again.
  Losing the mind costs warmth, never knowledge.
- **`models.*` is the switch.** Unset already means *no mind for this
  capability*; after this it is the whole of the removability story.

## 3. What kurji takes on

- **A record's derived columns** — the head of what is known: caption, tags,
  the text seen in a picture, the head of what was heard, the people, the date
  guess, the kind of look. **The row carries the head; the artifact carries the
  body.**
- **The register** — `told` and profiles, the one thing in the librarian nobody
  can re-derive. Its scoping join ("whose content is this") already reads
  kurji's facts, which is why moving it shortens a seam instead of adding one.
- **The artifacts** — the f16 vector sidecar keyed by the embedded model's own
  identity, with the offsets in the row; a recording's transcript. Both are
  versions: counted, evicted, and **removed with the record**, which the cache
  dir's boot sweep and a record delete do not do for a loose file.
- **The scheduler** — the sweep as a task, its budgets as knobs.
- **The one visibility rule** — a derived artifact is as visible as the bytes it
  came from, under the asker's own token.

**A box rebuilds; it does not migrate** (owner, 2026-10-10). The store is a
fresh, kurji-owned `<home>/library.spine.redb`: nothing is carried over from
lanli's old `<home>/lanli.spine.redb` — no import, no backfill, no fallback
read — and an empty store refills itself, because every derived column is
re-derivable by the loop. What a box loses by rebuilding is the one thing
nobody but them can say again: what people said to the librarian (`told`,
profiles).

## 4. What this costs — the honest ledger

- **One failure domain.** A wedged model call must be a deadline in a task, not
  a stall in the media door.
- **Restart cadence.** kurji becomes the binary that changes fastest: a prompt
  or a budget change restarts the door that serves the family's photos.
- **A queue that must not starve.** Derivation is weighed against conversions
  and ingest, and kurji's queue is already the busiest thing on a box.
- **`optional` changes meaning.** From "this box carries no librarian" to "no
  mind is bound". The web's careful *silence versus refusal* distinction
  (`docs/ui/plan.md`) collapses into *off versus failed* — simpler, and it must
  be said there in the same commit.
- **Two docs change their stances**, not just their wording: `docs/smuni.md`
  ("the look, the listen and the judgment stay in lanli") and
  `docs/family_services.md`'s lanli section ("told is a register, meaning is a
  cache") — the register moves into kurji's facts, and the cache becomes
  columns.

## 5. Staging — the box is never half-moved

1. **State moves — landed 2026-10-10** (`d52ea765` + `4cfa885f` + `da860d95`;
   the version keys with it, `b8f360bb` + `f4b28e53`). kurji gains
   the derived columns and the register; the mind still runs its loop and
   writes through one narrow door. *Witness:* the facts answer from kurji's
   spine with the mind's URL pointed at nothing —
   `slepau/talebox/tests/it/lanli.rs::the_store_answers_with_the_mind_unreachable`,
   the real box (`Spawn`), one picture through the real dacru pipeline and
   the look canned: the librarian child is **killed** before the ask, its
   socket refuses a knock, and kurji answers `/about` out of its own store.
   The store is fresh (`<home>/library.spine.redb`) and kurji-owned: the box
   rebuilds rather than migrates, and a box that had a `told` register in
   lanli's old file loses it with the file.
2. **The read path moves — landed 2026-10-10.** kurji's views answer the
   meaning filters, search and the neighbours from its own rows, and the
   read doors the shipped callers use are kurji's. *This step alone retires
   the hop and the whole cost of the split* — including the walk that
   re-asks one record's words many times over (the room asks kurji now, a
   local query with no lanli governor behind it) and the single refusal that
   silences every item in it (the moved doors carry no per-IP bucket at all).
   *Witness:*
   `slepau/talebox/tests/it/lanli.rs::the_read_half_answers_with_lanli_gone`
   — a real box, one picture through the real dacru pipeline with the look
   canned, then **the librarian is killed** (its socket refuses a knock): a
   kurji view's meaning filter (`Filter::Label`) resolves to a count of 1,
   search answers in the model's words and the person's own, a `near` clause
   answers off the vector sidecar, and `/about` still carries the derived
   columns and the register. **It is unsatisfiable while the hop is on the
   read path**: with the librarian dead the old ask is honestly absent and
   the view's count comes back `null`. The callers moved with the doors:
   tavla's tools dial kurji (their `lanli_url` knob is gone),
   `client::facets::STREAM` is `/kurji/stream` (kurji's socket serves
   `facets`/`facets/<path>`), and the kurji island's reads are `/kurji/*`;
   `config/routes.toml`'s lanli row is kept for the model doors and the loop
   until stage 3.

   **As built, where this draft was wrong about the code** (the standard
   stage 1 set): the read doors do not physically move — the `impl DB`
   methods stay with the `lanli::db::DB` type the crate owns, and kurji
   *calls* them, which is what actually retires the hop; the `POST` read
   doors cannot sit under `fence_writes` (a POST reads as a write there), so
   they ride beside `/refs` in `serve::reads_as_posts`; `lanli`'s own
   `/correct`, `/when`, `/profile`, `/stats`, `/arrivals` and the
   `status`/`nudge` socket resources still need a model or the loop and stay
   lanli's; and the vector sidecar is still a file in `<home>/cache/lanli/`,
   so on a box whose two processes split their homes (every it-lane) the
   near witness links that one folder — a real box has one home and needs no
   such step. (True until stage 3: one process is left, so there is no split
   to heal and stage 2's symlink is gone.)
3. **The loop moves, the listener goes — landed.** The sweep is a kurji
   task, the contracts are the library, and the slepau's shell, routes,
   knobs row and it-lane went with it. *Witness:*
   `slepau/talebox/tests/it/lanli.rs::the_loop_derives_with_lanli_gone` —
   the it-suite walking ingest → derivation → view, with `lanli` absent from
   `config/routes.toml` (and no `/lanli/*` route, no `[slepau.lanli]` row,
   no lanli child to kill: there is no second process left to be gone).

   **As built, where this draft was wrong about the code:**

   - *The ask did not all become the library.* The `lanli` crate holds the
     prompt contracts, the reply parsers, the refusal *names*, the
     cap→row resolution (`common::models::ask`) and the judgment keys — and
     it takes X (bytes, a slice, words) and returns Y, never a `b3`, never a
     fetch, which is the half that matters. What stayed in kurji is the
     **wire**: `ChatErr`/`Stall`, the status→reason table and the per-call
     deadline (`derive::pass`), because a door's own failures are the door's
     business once the door is kurji's. Naming it here beats pretending the
     move was total.
   - *The promptness came back as a subscription, not a socket.* lanli's
     process used to hold a client socket on kurji's `/stream` and sweep on
     any ping; the loop now subscribes to the box's own resource fanout
     (`derive::service`), which is the same signal without the wire — and
     it is load-bearing: without it a person's drop waited out
     `kurji.derive_every` (five minutes by default) before anything looked
     at it.
   - *Cap→row resolution was never lanli's.* It is `common::models::ask` —
     shared with tavla — and this move left it exactly there.
   - *The door class retired whole, and two more doors with it:*
     `/facts` and `/librarian/blob` were the lease's and the feed's, gated on
     the same `lanli:read` the four state doors used, so they go where the
     rest go. `/about` stays — it was always a member's door. The `lanli:read`
     cap, `librarian::is_librarian` and the tree walk's librarian arm in
     `attic::reader`/`Asker` retire with it: the loop reads the tree in
     process now, so no account outside kurji reads it.
   - *The artifacts did not become versions.* The f16 sidecar and the
     transcript still live as loose files under `<home>/cache/lanli` — one
     process now, so "one home" is finally true and stage 2's symlink is
     gone, but they are not counted, not evicted and not removed with the
     record. That is the one piece of §3 still owed.
   - *The governor is deleted, not moved.* It existed to keep one lanli
     process from drowning kurji's doors; there is nothing to govern when
     the caller is the same task queue.
   - *`/correct`, `/when`, `/profile`, `/arrivals`, `/stats` and the socket's
     `status`/`nudge` resources are kurji's*, out of `library_ends` and
     `socket`: each needed the loop or the store, and both are here now.
   - *A wedged model is a deadline, not a stall.* The task's own request
     timeout (`pass::REQUEST_SECS`) bounds one call; the round sits inside
     the service's `select!` with shutdown, so a wedged round is dropped at
     its next await rather than holding the box down; and the bytes the
     model is shown are local reads, so the media door that used to stall
     under a slow model does not exist.
   - *The tree walk's bytes and the swap:* `talebox spine lanli` reads
     `<home>/library.spine.redb` now (kurji's), and `BLOB_MAX` is read as
     `KURJI_BLOB_MAX`/`BLOB_MAX` — the knob names moved with the service.
4. **The docs catch up**, in the commit that lands it: `docs/lanli.md`
   rewritten as the library's record or folded into `docs/kurji.md`,
   `docs/smuni.md` and `docs/family_services.md` moved with it, this file
   deleted.

## 6. The first payload: a transcript that lives with its source

What we do today, and it is narrower than the UI implies: an audio file or a
video's soundtrack is heard as its **first 60 seconds** (`HEAR_SECS` in kurji,
`EXCERPT_SECS` in the librarian), the words kept are **≤1500 characters**
(`TEXT_MAX`), one listen per record forever, cached by content hash — and a
video's *look* is a single frame, its poster. So a two-hour hearing is
described by its first minute, and its first minute's silence is a final
refusal about the whole file.

**The measurement that reframes it** (2026-10-10, the household box, whisper
large-v3-turbo on the 3080): **≈0.56 s of wall clock per minute of speech** —
an hour is about 34 seconds. The truncation was never a cost decision, and the
pipeline has never actually run on that box. So:

- **One model step, the fullest form; every other shape is a projection of
  it.** Never a second model call for a format.
- **The canonical artifact is WebVTT with cues** — the fullest shape that is
  also a serving format, so captions work the day it exists, and plain text,
  markdown and subtitle shapes are lossy projections of it. (Settled
  2026-10-10 on the household box: that server answers **both** — `vtt` with
  cue timings and `verbose_json` with per-word `words[]` — so nothing has to
  choose, and per-word timings are free on the same one call.)
- **A cue is the server's window, not a sentence.** The same probe, on a
  one-second silence, came back `00:00:00.000 --> 00:00:29.980` saying *"
  Thank you."* — whisper invents words on silence and its segment end is the
  30 s window. So an empty excerpt must be read as *no words*, never as a
  refusal about a file, and `around=<mm:ss>` must not trust a cue boundary.
- **A projection is a cheap version whose key *inherits* the base's
  capability constraint** — otherwise a later ask under a different capability
  is answered with the older one's words. A key is canonical; nothing is served
  under a key that lies about what it holds. The precedent for a build whose
  input is another artifact already exists (`Plan::ServeExisting`, executed as
  a hard link under the new key), and generating projections on the read path
  is refused: no immutable url, no range, and megabytes re-projected per read.
- **Once means once per (record, capability, box)** — a replica re-derives, as
  the vector sidecar does; naming the capability and never the vendor keeps a
  swapped model from being served the old words, and changing `models.hear`
  must invalidate rather than inherit.
- **The row carries the head, the artifact carries the words**, so search,
  near-dup and the group prompt keep reading a bounded head while `read`, the
  Inspector and the player reach the artifact. (Everything the librarian does
  with the words today wants a *head* — search's token match, the near-dup
  input, the group prompt's budget, the caption of a song.)
- **`read` grows a window, not just a slice**: `around=<mm:ss>` is what cue
  timings buy and a text blob cannot. And the tool description should say
  outright that the model **has no ears** — no chat row carries `audio>text`,
  so only words can be handed over.
- **The player's caption seam already exists** (`web/apps/kurji/Player.svelte`
  renders an empty `<track kind="captions">`); `web/apps/play` has none and is
  not this work.
- **The look of a video is the other half**: kurji can already build a
  storyboard sheet (`sprite`, a canonical artifact covering the whole media,
  one vision call) where today the librarian sees one poster. It is a worse
  look than a good poster for a short clip and a far better one for a long
  recording, which is the trade to take deliberately rather than by default.

## 7. Deliberately not in this plan

- `smuni`'s math and its embedded model (weights in the binary, no server) —
  untouched, and still the reason embeddings cost no call at all.
- **The model servers stay separate processes.** whisper.cpp and the llama rows
  are where the GPU lives; a library that talks HTTP to them is not where the
  crash risk is.
- The *semantics* of search, neighbours and clustering: this plan moves them,
  it does not redesign them.
- Cross-household, blind-tier and guest questions beyond the one rule above.
- The picture half of tavla's `read` (handing a picture back to the model) —
  its own change, with its own cost in the prompt.

## 8. Open, with the shape of the answer

- **`told`'s scoping join** — the one cross-table seam the move makes harder.
  The join lives where "whose content this is" lives, so it lands in kurji, and
  the test that pins it is the two-spine one already written.
- **The judgment cache's key** — *landed.* Stage 1 made the key name
  the **capability** over the contract version and the input
  (`key_for(capability, version, input)`, `b8f360bb` + `f4b28e53`), so a bumped
  prompt re-asks and a swapped model re-asks rather than inheriting
  (`in_force` reads `Judgment::model` against the model in force). Stage 2
  narrowed the mint to the loop; **stage 3 moved the hand with it**: the
  store's own task mints every key (`db::InForce`, laid down once per round
  by `derive::one_round`), and no process outside kurji writes a judgment —
  the read half mints nothing, and the pass lives in kurji's task. Nothing
  is left of this one.
- **The sidecar's offsets** — a row per (b3, model identity) in kurji's spine,
  the f16 file a cache artifact behind it. **Half landed**: the offsets are
  rows in kurji's spine (`VecIndex`), but the file is still a loose artifact
  under `<home>/cache/lanli` — not a version, so not counted, not evicted and
  not removed with the record (§5.3's as-built list).
- **What a box with no mind renders** — one sentence in `docs/ui/plan.md`,
  replacing silence-versus-refusal. **Answered in code, owed in the doc**
  (§5.3): `models.*` unset is `Asked::None`, the job idles, the free and
  deterministic rungs still run, and the cargo feature that used to gate the
  service out of the one binary is gone — `optional` means "no mind bound".
- **The scheduler's knobs** — *answered*: `kurji.looks_per_task`,
  `kurji.judgments_per_task`, `kurji.hearings_per_task` (the per-task
  budgets, `config/knobs.toml`'s "librarian" group) and `kurji.derive_every`
  (the cadence), with the env spellings `KURJI_*`. The weights are the
  derivation's one conversion slot (`DB::derive_in_flight`).
- ~~Whether the canonical needs per-word timings~~ — **answered 2026-10-10**:
  they are free (`verbose_json` carries `words[]` on the same call) and
  nothing consumes them, so they are not in the canonical VTT. Kept here as
  the road back if a player ever wants word-level captions.
