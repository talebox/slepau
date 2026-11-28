# rilti — the listening

> **Status: slices 1–4 built, 2026-11-20** — the crate `slepau/rilti`, the
> shelf's door `POST /rilti/shelf` with the app's Artists tab (slice 1), the
> play log: a `rilti` spine with the fact, `POST /rilti/played`,
> `GET /rilti/history`, and the app reporting every track it starts (slice 2),
> what's next: `rank`, `POST /rilti/suggest`, and the Play screen's rail of
> reasons with one tap into the queue (slice 3), and the playlists:
> `POST /rilti/playlist`, `GET /rilti/playlists`, the LWW fold with no
> conflict copies, and the Playlists tab (slice 4); slices 5–6 are still
> planned. **2026-11-28:** the player got a pass (§5: the Play tab is a recommendation with a lead,
> and the bar opens into a panel built on the family player and its peaks seeker) and the ranker
> became a set (§3: recency decay, repetition suppression, the session's own run, the collection's
> own shape, and a rail that will not offer one artist twice running). **The same day's rulings:**
> a stop is not a like, only a positive score is a pick (and `Answer::quiet` says when nothing
> stands out), the clock is the member's (`Ask::tz_offset`), a skip is relative to the album's
> length, cold means thin rather than empty, and every reason that is about an artist names her.
> **2026-11-22:** the middle tab became the Artists drill — artists › albums › tracks,
> an album's ▶ that plays it and a row tap that starts it at that track (§5) — and a `Track`
> carries kurji's own duration. Every ruling here is the owner's (2026-11-16); every path and number
> was read in the tree that day, and §Unverified names the two that could not be. Parents: `docs/kurji.md`, `docs/family.md`,
> `docs/replication.md`, `docs/offline.md`, `docs/smuni.md` (v2, parked).

rilti (Lojban: *to listen*) is the listening half of a music library: a family-wide record
of what each member heard and how it ended, the playlists a hand ordered, a scoring function
that says what comes next, and the app that plays it nonstop and can keep an album on a
phone.

> **Kurji owns the library; rilti owns the listening — and the bytes the listening
> needs.** Rilti never re-scans a file, never parses a tag, never writes into the library.
> What it does own, it owns outright.

## The two halves, up front

| | kind | where it lives |
|---|---|---|
| a play, a skip and where in the track, a playlist and its order | **family fact** — replicated, every replica folds it, no home | a `rilti` dataset (§1) |
| "this album is on *this* phone", its bytes, its staleness | **device fact** — one device's, replicates to nobody | the device's own store, beside `blob_cache.rs`'s bytes (§4) |

Nothing crosses over: no box is told what a phone holds, nor one phone what another holds.

## What rilti is not

- **Not a second library, and not a catalogue of albums.** Browsing groups by what kurji
  already knows — an artist is the `artist` tag its albums agree on, an album is its `probe`
  tags, both derived on read (§2). The only list rilti keeps is a playlist.
- **Not a player element, and not the queue.** The element is the shell's
  (`web/common/stores/sound.js`: one detached `<video>`; the OS's card is
  `web/common/stores/card.js`'s fold — the bar while a screen stands, that element
  otherwise), and so is the queue
  (`web/common/stores/queue.js`, §1's "The queue is not a
  fact"): an island is destroyed on every crossing, and a queue that lived in one stopped at
  the end of the song that happened to be playing. Rilti owns the **shelf** and the
  **ranking** — the grouping, the playlist, and what is worth playing next (§2, §3) — and
  never which one is on: its screen hands the shell's queue its taps (`begin`/`begin_at`)
  and owns no element, no queue and no playback.
- **Not a recommender with a model.** v1 is arithmetic (§3); `smuni` is v2, parked.
- **Rilti does own bytes — just not the ones kurji already owns.** A copy rilti puts on a
  phone is rilti's: it decides when it is made, what it costs and when it goes, and it sits
  *beside* kurji's bytes rather than inside them (§4).

## 1. Where a member's listening lives — **family facts, ruled**

Play history and playlists are **family facts**: one `rilti` dataset, replicated and
folded by every member box, no home (`docs/family.md`, "The stance";
`docs/replication.md`, "The three layers"). Rejected, in one sentence: a node-local store would
keep the merge trivial and cost the thing worth having — the history would not follow the member
to a laptop, another phone or a new box, and a dead box would take the year of plays with it.

**The store, said plainly, is its own spine**: the `rilti` dataset's log on every member box, at
the path its `SERVICE` const derives (`slepau/talebox/src/spine.rs:111`), and nothing else — rows,
when the fold earns them, a `rilti` table there too.

**The dataset** (`docs/doc_format.toml:56`):

```toml
[datasets.rilti]
blobs   = 0          # a facts dataset: rilti asks the pool to place nothing
facts   = "everywhere"
write   = "member"
history = "90d,12m"  # the record's defaults, restated here as the whole story
```

`blobs = 0` is the line worth writing: a phone's copies are not pool placement — a `mobile` box
is never counted (`docs/family.md`) — so the family plane is asked for nothing.

**Whose history a fact is.** `write = "member"` says any member box may write; it does not say
whose play it is. That is the fact's own `author` (`common/src/spine/facts.rs:211`), and the
fold keys every read by it, scoped to the asker as kurji scopes to its corpus
(`slepau/kurji/src/read.rs:110`). A playlist's id carries its owner's name: the author *is* the
identity.

**Three shapes, and nothing else** — the resource grammar is the tree's
(`client/src/journal.rs:158`); the op id is the identity, so two identical plays still differ.

| resource | value | means |
|---|---|---|
| `rilti/played/<b3>` | `{at, heard_ms, ended}`, `ended` = `done`\|`skip`\|`stop` | one play. **A skip is not a second shape**: `ended: "skip"`, and `heard_ms` says where the hand landed on the bar |
| `rilti/playlist/<owner>/<slug>/value` | `{name, tracks: [b3…], rev}` | the playlist, entries in order; `base` is the value hash it was written against |
| `rilti/nothing/<…>/value` | `{deleted: true, at}` | the tombstone a deleted playlist leaves — a fact, never an absence |

**The play, as built** (`slepau/rilti/src/play.rs`): one op, `played {id, at, heard_ms,
ended}`, with `Stamped`'s `counter` beside it — the resource path's subject rides in the body
because a spine's fact is one JSON value. `id` is kurji's media id (the shelf's `Track::id`),
a bare string nothing here parses.

**Who writes a play — the element that performed it** (2026-11-29). A play is a fact
about what a device's element actually sang, so the report lives with the half that
owns the element: the **hand's queue** (`web/common/stores/queue.js`) for a record the
palm plays, and **the screen's device half** (`web/common/stores/screen.js`) for a list
*cast to a screen* — the bed's element is what plays it, so a television reports its own
listening. Before that, only the queue ever wrote a fact (`report.js` was constructed
beside the palm's element and called only from there), so a family that listened on the
television taught the ranker nothing at all — the owner's *"the TV feeds nothing"*.

Both halves write **the one shape** and keep **the one rule**: `web/apps/rilti/report.js`
owns `fact_of` (`{id, at, heard_ms, ended}`, `at` the second the listen *started*) and
`plays` (**one fact per track start, sent when the track is left**, because `ended` is the
thing only a departure knows). A re-render is not a second listen; a device that starts
the same record again is. A half claims only a listen **it** started on `@stores/sound`'s
one element, so a page that runs both halves (`hand.js` and `screen.js` are one document)
says one listen once. The word is the departure's: `done` when the element ran out
(`@stores/queue::finished`, never a clock), `skip` when the list walked on or a hand
stepped, `stop` when the room let go — a `clear`, a `release`, a `pin`, or the screen
half being torn down.

**Best effort by design** (`POST /rilti/played`, `ends.rs::played`): a refused or failed
post is swallowed and never stops the music, and each half chains its posts in the order
the plays were heard (the spine mints a fact's counter at *commit*, so two in flight can
fold either way). A page that is **killed** — a tab closed, a process ended, the network
gone at the wrong second — takes its last fact with it: the teardown posts with
`keepalive` and hopes, and nothing is invented at a door that is already shut.

**The playlist, as built** (`slepau/rilti/src/playlist.rs`, slice 4): one op per change,
`playlist {id, name, tracks, at, deleted?}`, with the same `counter` beside it and the same
flattened-body reason. `id` is the list's identity, `tracks` are kurji record ids in the order
a hand put them, `at` is when that hand wrote it, and a delete is `deleted: true` — one verb
shape for create, rename, reorder and delete, never a second resource. The fold answers
`{playlists: [{id, name, tracks, at, rev, author}]}`: `rev` is the winning change's counter
(§1's own word) and `author` is whose hand wrote it. The id is minted as
`<owner>/<slug>` by the app, and the fact's author is still the session's — the author is the
identity, and the fold keeps whichever hand's change won.

**How a concurrent reorder folds** — **built 2026-11-20**, witness
`two_concurrent_reorders_fold_to_one_winner_on_both_replicas`. Plays are append-only union by
construction, ordered by `(author, counter, op_id)`, never arrival (`docs/replication.md`). A
playlist is the interesting one — ordered shared mutable state in a universe of facts — and v1
folds it **last-writer-wins by `(counter, author, op_id)`**: exactly one reorder survives, whole,
never a blend of two hands, and the loser's list re-renders to the winner. No conflict copy:
a playlist is a preference, not a document. **Q1 is answered and taken** (below).

**The queue is not a fact.** One queue, per device, in the **shell's** store (`web/common/stores/queue.js` — beside the one `<video>`, because an island is destroyed on every crossing and a queue that lived in one stopped at the end of the song that happened to be playing) — the call `tavla` makes
for a running turn: two devices must not fight over what a third plays next. What follows the
member is the history.

**A spine and no rows — as built.** The log *is* the dataset: `RiltiSchema`
joins `slepau/talebox/src/spine.rs`'s service list (its spine at
`<home>/rilti.spine.redb`), a facts face joins the union verb on
`slepau/kurji/src/relay.rs`'s model (`slepau/rilti/src/relay.rs`), and the
build has **no savefile and no table** — `fold(facts) -> Log` is the pure
function `docs/replication.md` requires (`Log` holds both the plays, scoped to
the asker by the fact's author, and the playlists, folded LWW), run on every
read. ~22k play facts a member a year, asked once a track: a
range scan does it; the `(author, minute)` memo is slice 3's if a screen ever
shows the fold is felt — slice 3's rail asks once per album, and it has not
been felt. **No seal lane**, deliberately: a checkpoint's other
half is a state-table snapshot and this schema has none — the lane would
spool an empty world in front of every play the box still holds. The log's
durability is the family's own replication (`facts = "everywhere"`) and its
cut is the record's `history` word, which is why no job here trims it (Q2).

## 2. The boundary with kurji

**Kurji owns the library — the files, their tags, their bytes, the views and the
derivations. Rilti owns the listening — what was heard, how it ended, the playlists, the
queue, the copies it makes.** Rilti never opens, probes or rewrites a file in it.

**The one surface it reads: kurji's socket, resource `views/{id}/paged`** — "the **one** paged
listing door: there is no counter-only road beside it" (`slepau/kurji/src/socket.rs:853`) —
with a `CursorQuery` (`slepau/kurji/src/db/view.rs:189`) asking `kind: "audio"` and
`limit ≤ 100` (`slepau/kurji/src/socket.rs:32`) and answering `{query, data: [Media],
complete}`, each row's `meta.probe` carrying `title`/`artist`/`album`
(`slepau/kurji/src/db/probe.rs:139`) and `duration`/`has_cover` (`probe.rs:114`). Paginate by
cursor; `complete: false` is the honesty line, and rilti draws it.

Two narrower doors ride along: `GET /kurji/search?q=<album>` jumps to a name off the lanli facts
holding a file's `tagged` line (`slepau/kurji/src/read.rs:110`,
`slepau/kurji/src/derive/sweep.rs:236`); `GET /kurji/kurji/{id}?max=…` is an album's cover, its
first `has_cover` track, drawn by kurji.

**What kurji would have to grow, and only this.** `Probe` reads three tags and no more
(`slepau/kurji/src/db/probe.rs:695`): no `track`, `disc`, `album_artist` or `year` — so v1's album
order is the filename's order, said out loud on screen. Four additive fields and the one-visit
revisit flag on the `tags_read` pattern (`slepau/kurji/src/db/def.rs:421`) are the whole ask.

## 3. The recommender — one table of weights, and a set to play them in

| signal | where it comes from | cost |
|---|---|---|
| play, and *how far* it got | `heard_ms` on the play fact | free — in the log |
| skip, and where on the bar | `ended: "skip"` + `heard_ms`, against the album's summed length | free |
| time of day | `at` on the fact, against the ask's `now`, both bucketed in the member's own hour (`tz_offset`) | free |
| **recency** — every play above, aged | the same `at`s, folded | free |
| **repetition** — the album itself, lately | its own latest `at` | free |
| album/artist affinity | folded plays × the candidate's tags, handed in | free — no schema change |
| **the run** — the artist on the deck this session | the same `at`s, within ninety minutes | free |
| **the collection's shape** | the pool itself — how deep the library is on each artist | free |
| playlist membership | the `playlist` facts, folded | free once §1 lands — built |
| "it sounds like that" | an embedder over title/artist/album | **smuni**, v2 |

**One signature**, pure and explainable — every answer carries its arithmetic, so "what's next"
can say *why*:

```rust
pub fn rank(now: u64, tz_offset: i32, history: &History, pool: &[Candidate], seed: Seed, limit: usize) -> Vec<Ranked>
```

**Built 2026-11-20** (`slepau/rilti/src/rank.rs`). `Seed` is what is playing and what just ended;
`Candidate` is the few kurji fields the asker passes in (`id, title, artist, album, duration`), plus
its track ids — a play is keyed by the track, so an album candidate without them could not read its
own history — and, since slice 4, the names of the family lists its tracks are on. Its `duration` is
the sum of its tracks' lengths (`suggest::candidate`, from kurji's own probes), which the skip's
rungs divide by; 0 is an honest unknown. The clock is read in buckets (a day and an hour of day),
and **that clock is the person's, not UTC's**: the ask carries the device's offset in minutes
(`tz_offset`, `Date.getTimezoneOffset()`'s sign) and both ends of every comparison are shifted into
local time first. So the same history in the same hour folds to the same pick and a reload needs to
store nothing. `POST /rilti/suggest` is the door (`ends::suggest`, `suggest.rs`): the asker's shelf
in, the same albums out with `score` and `why`, the history folded from the fact's author and never
handed in.

**The pass of 2026-11-28 — four things a DJ knows and v1 did not.** v1 counted a play once and
forever: an album heard to its end three years ago outranked one heard to its end last night, the
pool's own size had nothing to say, and the rail was whatever the arithmetic's first three rows
were — which is the owner's *something about rilti still feels like an MVP*. The model is the same
arithmetic, with four rules added and one rule about how the answers are put in order:

- **Recency decay.** Every play's points fade by buckets of age — a day, a week, a month, and a
  floor of an eighth beyond — so what a person is *listening to now* is what the rail is about. The
  floor is deliberate: a member who has heard nothing for a season still gets a rail, and tonight's
  offer can still be something they finished last winter.
- **Repetition suppression.** The album itself, lately, is read as a brake rather than a boost: an
  album heard within six hours steps aside, one heard earlier today less than half as far. The
  two rungs say two different things (*you heard this last night* / *you've played it twice this
  morning*), because an hour ago and this morning are two different reasons to leave a record
  alone — and each sentence carries its play's *when* (below).
- **The run.** The session's own momentum: an artist on the deck in the last ninety minutes is a
  session in progress, so the honest next offer is *another* of their records — never the one
  already in the run, which the repetition brake is there to leave out. This is the one signal that
  makes a rail feel like a DJ following a room rather than a shuffle.
- **The collection's shape.** For a record nothing is known about, the only honest thing the
  ranker has is the library it was handed: the artist it keeps eight albums of is a better first
  guess than one it keeps a single record of. Two albums earn nothing — *two* is not a centre of
  gravity — and the term is the *fallback*, never a thumb on the scale: an album with a play of its
  own is ranked on that play, so the shelf's depth cannot outvote what a member already chose. With
  nothing played at all it is the whole cold start — and a record the shape says nothing about is
  not offered at all, rather than offered with *you haven't played it yet* as its reason
  (`a_rail_never_opens_on_a_brake`: a zero is not an offer).
- **…and the set's rule, which is not a term.** §3's arithmetic says what one album has earned; a
  rail is a *few* albums in an order, and a favourite record played four times running is the bug
  this refuses. `rank` now scores the whole pool and then walks it (`spread`), taking the best
  album left with `spread` points off for every pick already taken from the same artist. So a
  second album by an artist on the rail must beat the rest of the library by sixty points to be
  offered, and a third by a hundred and twenty. A pick's own `score` never carries that discount —
  the discount is the *order's*, and the arithmetic a person is shown stays true.

**One table, in points** (`Weights` in `rank.rs`; the numbers are the argument, not a fit):

| term | points | the sentence |
|---|---|---|
| a play that ran out | 40, aged | *you finished it last night* |
| a skip before the album's 1/20th / 1/4 (or 20 s / 2 min when the length is unknown) | −70 / −45 / −20, aged | *you skipped it after 12 s, last night* / *at 2:10, …* |
| a stop — *I chose it and left it* (the owner, 2026-11-28) | 0 | — |
| the history term's reach, up and down | cap 160 | — |
| the artist's plays across her albums | 6 each, capped 30 | *you've played Mira Vane once since March* / *12 times since March* |
| plays at the hour being asked about | 4 each, capped 12 | *you play it around this hour, tonight* |
| **the run** | +35 | *you were playing Mira Vane an hour ago* |
| nothing from the artist in a week | +20 | *nothing from Mira Vane in 3 weeks* |
| **the album itself, within six hours** | −45 | *you heard this last night* |
| …earlier today (the member's own day) | −20 | *you heard it this morning* / *twice this morning* |
| on one of the family's lists | +25 | *it's on your Sunday list* |
| **the collection's shape**, per album past the second | 6 each, capped 24 | *your library keeps 8 of Mira Vane's albums* |
| the track on the bar / the one that just left | −1000 / −300 | *it's on the bar* / *it just ended* |
| **the set's rule**, per pick already by the artist | −60 (order only) | — |

**The reason is the term that won.** `Ranked::why` is the largest term *of the score's own sign* —
an album offered above the rest says what earned it, and an album held down says what is holding
it — with the first-written term winning ties so the sentence is as deterministic as the number.
v1 took the largest by absolute value, which let a brake speak for a pick it had not decided. And
**every sentence that is about an artist names her** (the owner, 2026-11-28): the reason says *you
were playing Mira Vane a moment ago*, never *them* with no antecedent on the screen; the album's
own terms keep *this* / *it*.

**The reasons carry their when** (the designer, `docs/ui/rilti.md` §7 C8 and §10 Q3). `at` and
`now` were already in the arithmetic, so every sentence about a play spends them: *you finished it
last night*, *you skipped it after 12 s, last night*, *you've played Mira Vane 12 times since
March*, *you were playing Mira Vane an hour ago*, *nothing from Mira Vane in 3 weeks*, *you
heard this last night*, *you play it around this hour, tonight*. One function decides the words,
`when_of` in `rank.rs`, beside `day_of`/`hour_of`, and it reads the clock in the member's own day
and hour: today by its part (*last night* for the small hours, then *this morning*, *this
afternoon*, *tonight*), *yesterday* while the play is under two days back, whole days and weeks
after that, and the month's name beyond — with the year only when that month is not the ask's own
year (*in March*, *in March 2022*). Two of the designer's proposed words are deliberately not
taken: the affinity count is all-time and capped in points, so *this month* would be a claim the
arithmetic does not make (*since* is exactly true and checkable), and the habit term counts plays,
not days, so *most days* is not something it knows (the latest play in the window is). The
sentences about no play — the seed's *it's on the bar* / *it just ended*, the list's and the
shape's — stay as they were. `a_reason_carries_when` pins the buckets and the finished-play and
skip sentences.

**A stop counts for nothing** (the owner, 2026-11-28). `ended: "stop"` is *I chose it and left it*
— neither a like nor a skip, and only a skip carries where the hand left the bar, which is the
signal. The fact is still recorded and folded (`play.rs::Ended::Stop`); the ranking simply stopped
reading it as praise (the 8-a-stop term, capped 40, is gone — `a_stop_is_not_a_like`).

**A pick must have a positive score** (the owner, 2026-11-28). The rail used to take the best
*adjusted* score, so a pool the member had skipped from top to bottom opened with the least-hated
album and printed its brake as the reason (*you skipped it after 12 s, last night* as a
recommendation). `spread` now skips any candidate whose own score is zero or negative: the rail is
as long as the positive candidates — possibly shorter than `limit`, possibly empty — and a pick's
sentence is always a term that earned it. The brake sentences above are still the arithmetic's
words (and the skip's bar stays absolute), but a brake can no longer dress a pick.

**When the rail is empty, the door says so.** `suggest::Answer::quiet` is the additive wire word
(`true` when no candidate scored above zero), so the Play tab can say *nothing stands out right
now — no record has earned the next play* instead of drawing an empty list that reads as a bug.
Every reader that knew only `picks` is unchanged (`cold`'s own precedent).

**Cold means thin, not empty** (the owner, 2026-11-28). The door answers `suggest::Answer::cold`
while the member has **two plays or fewer** (`suggest::COLD_PLAYS`): two records cannot fill a rail
of five — and both may be the same one — so the shape of the library is still most of what the
offers are saying, and the third play is a history (`cold_is_thinness_not_emptiness`). The Play
tab's lede says so in one line (*hardly anything played yet — so these come from the shape of your
library*) instead of dressing a guess up as a memory. Additive on the wire, like `quiet`.

**Both honest gaps are closed.** Playlist membership became a term with slice 4 ("built
2026-11-20"): a [`Candidate`] carries the names of the family lists its tracks are on (folded from
the `playlist` facts by `suggest::candidate`), and the sentence is *it's on your Sunday list* — the
witness is `a_playlist_membership_is_a_reason`. And `Candidate.duration` is the sum of the album's
track lengths now (`suggest::candidate`, witness `a_candidates_length_is_the_sum_of_its_tracks`), so
a skip's rung reads *how far into the album* the hand got: 30 s of a single is a try, 30 s of a
double album is a hand that never settled
(`a_skip_is_relative_to_the_albums_length`). The bar's half of the sentence stays absolute —
*after 12 s*, *at 2:10* — because a person's bar is in seconds; the when follows it (*you skipped
it at 2:10, last night*).

**The tests that pin it**, one per rule (every cell that ranks a pool also checks that the pool's
arrival order is not an input — a fold that depends on it is the bug this design exists to refuse):

| rule | witness in `rank.rs` |
|---|---|
| the whole model | `a_skipped_album_falls_below_one_heard_whole_at_the_same_hour` |
| a skip carries its position | `a_skip_before_twenty_seconds_falls_below_a_play_heard_to_the_end` |
| a skip is relative to the album | `a_skip_is_relative_to_the_albums_length` |
| **recency decay** | `a_skip_last_night_outweighs_the_same_skip_a_month_old` |
| **repetition suppression** | `an_album_just_heard_steps_aside` (both rungs, in points) |
| **the run** | `a_session_in_progress_bends_what_comes_next` |
| **the set's rule** | `a_rail_never_offers_one_artist_twice_in_a_row` |
| **a pick is positive** | `a_rail_never_opens_on_a_brake` |
| **a stop is not a like** | `a_stop_is_not_a_like` |
| **the clock is the member's** | `the_hour_is_the_persons_hour` |
| **the reason says when** | `a_reason_carries_when` |
| **the reason names its subject** | `the_reason_names_the_artist` |
| **the collection's shape** | `a_cold_start_reads_the_shape_of_the_library`, `the_shelfs_shape_is_for_a_record_nothing_is_known_about` |
| the seed | `the_playing_album_is_not_the_pick` |
| a list is a reason | `a_playlist_membership_is_a_reason` |
| the index is the scan | `the_track_index_answers_exactly_what_the_scan_did` |
| determinism, membership, the door | `the_same_inputs_answer_the_same_pick`, `one_members_history_never_moves_anothers_pick`, `an_empty_history_offers_nothing_rather_than_a_zero`, `the_suggest_door_ranks_the_askers_own_listening` |
| cold is thin, and the empty rail's word | `cold_is_thinness_not_emptiness`, `the_answer_says_when_nothing_stood_out`, `a_candidates_length_is_the_sum_of_its_tracks` (`suggest.rs`), `the_suggest_door_ranks_the_askers_own_listening` |

**v2, three sentences.** `smuni`'s static embedder (`smuni/src/lib.rs:34`) adds the signal
arithmetic cannot fake — nearness between a track's words and what the member finishes — so
"more like this" and a *first* session on a silent log both have something to say. It costs a
vector sidecar per family sized by the library (`smuni`'s `vectors`) and a re-embed when tags
move. Its ladder is a ranking input, never a filter: `docs/smuni.md` refuses to be a model
server.

## 4. Download to the phone — a device fact, and its own bytes

**Whether something is downloaded is a device fact.** It replicates to nobody, no box-side state
exists for it, and nothing about a phone's storage enters §1's dataset: the box is asked for
bytes (`GET /kurji/blob/{hash}`) and answers, and a download is a loop of those.

**What `blob_cache.rs` already gives us:** a per-family directory
(`app/src-tauri/src/core/paths.rs:76`), content-addressed keys immutable under their URL and
deduped by blake3, `get`/`path` reads, and a loopback origin that cuts a `Range` out of what it
holds so a held track scrubs rather than merely plays (`app/src-tauri/src/media_origin.rs:23`,
whose `Tee` already keeps a whole streamed `200`). **What it does not:** a list of what to keep
(an LRU has no pin), an eviction rule that respects one, a byte budget, or a truth about what is
on the device. And its ceiling is wrong for music: 32 MiB an entry
(`app/src-tauri/src/blob_cache.rs:23`) is under one long FLAC and 256 MiB total
(`blob_cache.rs:20`) is under one album — ≈ 6 MB a minute (§Unverified) is ≈ 290 MB for twelve
tracks.

**So: a second store beside it**, `pins`, in the same per-family directory — the bytes by content
hash plus one index `{album → [b3…], bytes, at}`, the truth about what this device has. The origin
consults pins **before** the cache and answers ranges from them; a pin never ages and is never
evicted, and a download refuses an overrun rather than trimming somebody's album (Q3's budget).

**A stale copy plays, and says where it came from.** The address *is* the version, so there is no
newer byte to prefer: a record re-tagged in the library is the same song, and refusing to play
what a person kept because a name moved would punish them for a rename. What can go stale is the
*index*: the next online ask diffs it against the ids kurji still names, marks an orphan "no
longer in the library" and leaves it playable. A new family key is a new directory, and the old
copies become bytes to clear.

**When the box is dark,** the device's own record and its own bytes are the whole truth: the
pinned originals play with real lengths, the shelf is the last snapshot kurji's socket answered
(`docs/offline.md`, "Views"), the queue keeps going through the pins, and the recommender
re-ranks what is here. **Two phones are two independent answers, and that is correct** — one
phone's kept albums are not a fact about the other's storage.

## 5. The UI

Its own app, one directory under `web/apps` named rilti, registered as a shell island
(`web/common/stores/islands.js:81` is the pattern), bundled by the shell's own Parcel target
through that loader — an island-only app has no target of its own (vreji is the same), because
it has no standalone guest door —
routed by a `[slepau.rilti]` table in `config/routes.toml` with `node = true`, `app = true`,
`stream = true`, `kurji = true` and port 4011 — the first free one after progra's 4010. Slices
1–2 need none of the last three: the app reads kurji's own socket for the rows (a second
`/kurji/stream` client is the one socket the carried bridge would answer twice), so the row
ships with `node`/`app`, no `stream` and no `kurji` route, and the day a door here needs to
push, `stream = true` is one line.

**The first screen is Play, and it reads as a recommendation** (2026-11-28). One **lead** with
room for its reason — sleeve, album, artist, its two facts (records and running time), and the
sentence §3's arithmetic earned it in the reading size and the reading ink — then the few behind it
as rows of the same object at rail size. A rail of equal rows made every offer look equally
offered and set the one line this screen exists for in the smallest type on it: that was the
owner's *something about rilti still feels like an MVP*. One tap anywhere on the lead is the album
into the queue and playing, so the rail is not a menu — and the leads are a **set**: §3's `spread`
puts a stranger between two records by one artist rather than offering the shelf's first three.
With a thin history the lede says where the offers came from (*hardly anything played yet — so
these come from the shape of your library*, `suggest::COLD_PLAYS`) instead of pretending to
remember a member; with no box answer at all the tab says so and offers *Try again* rather than
drawing an empty rail that would read as "there is nothing to suggest". And **an empty rail is not
the same as no answer any more** (the owner, 2026-11-28): a pick must have a positive score, so the
tab says *nothing stands out right now — no record has earned the next play* in its own voice
(`suggest::Answer::quiet`) instead of drawing an empty list. Tap the lead and the album plays
through: the element is the
shell's and survives a route change, the queue advances wherever you are, and the phone's media
card says what is on. **It stops at the album's end, deliberately** — the lane's `through`
checkpoint pins that end as *the bar goes and the element pauses* — and what comes next is asked
again: a departure **and a queue starting** are the rail's cues (`@stores/queue::last$` and
`queue$.key`), so the album on the bar is out of the rail the moment it is on it, and the tab
behind the bar already holds the offer. An endless refill is a different decision (and a different
`through`), and it is the owner's to take.

**One surface, and the word for it is *the drill* (2026-11-22).** The middle tab is
**Artists**: the library by the `artist` tag, then one artist's albums, then one album's tracks —
a list of artists (a sleeve borrowed from one of their albums, the album count under it), a tap
for that artist's **albums** in album-title order, a tap on one for its **tracks**, numbered from
one in the shelf's filename order, each with the length kurji measured (`4:21`). The heading says
which of the three you are standing in and a back chip goes up one; `Unknown artist` is the blank
`artist` tag's own bucket, never a merge. **A tap in the drill never starts a sound by surprise**:
the ▶ on an album's sleeve puts that album in the queue *as the album* and starts it — the owner's
*"quickly put it AS the playlist and play it"* — and a tap on a track row starts that same album
*at that track*, so the bar says `3 of 9` and the rest of it follows. The fold is the app's
(`web/apps/rilti/browse.js`, unit-tested); where a person stands in the drill is the island's own
and replicates to nobody.

Tabs: **Play** (the first screen: the rail of reasons), **Artists** (the drill above), **Playlists**.

**The strip at the bottom plays more than the queue** (2026-11-25). The element is the
shell's, so a sound that never went through a queue is still there: a record opened in kurji, a
note's clip, anything streamed on its own. The strip draws *that record* while there is no queue
to draw — its own sleeve (the record at the gallery's poster rung: the file's picture, or the
waveform kurji drew for a sound with none), its own name (the caller's word, else `facts.name`,
because a caller's fallback is often the id and an id is not a name), its clock, and a ✕ that
stops it. The album's sleeve, its `2 of 9` and its ⏮/⏭ belong to a queue **that is playing**, so
they are drawn only while the element holds the queue's track: a bar never claims a place in an
album it is not on.

**The panel is the bar, expanded** (2026-11-28) — the owner's rule, taken after he saw the first
attempt at a sheet: *"that last design agent implemented this ugliness (shake my head)"*, with a
screenshot that had the record's name written three times, two transports, the clock and the place
drawn twice, a dead band between the transport and the list, and the corner's fixed door pill
floating over the album's last row. Collapsed, the strip is **one row**: the sleeve, the name over
one faint line, the clock and the place as one quiet column, the door to a screen, and the
transport — one glyph per act, and no control that cannot act (⏮ ▶ ⏭ ■ for this hand's queue;
⏮ ▶ ⏭ and the let-go for a screen, which keeps playing when the hand lets go, so its row grows no
dead stop and no ■). Opened, **that row is the panel's head**: the sleeve, the name, the column and
the transport are written once in the markup and are never drawn a second time, and the body hangs
under it — the sound's own face (`@comps/Waveform` at `strip` pose, the peaks seeker the rest of the
machine draws, with the clock at its two ends) and then the album's records: number, name, length,
the row that is on wearing the meter in the accent where its number was (`Tracks.svelte`'s mark,
because one page has one convention) with no hairlines fighting the panel's edges. **The column
trades its clock for the place while the panel is up**, so each of the two numbers is drawn exactly
once in either state. The corner door is **not** drawn while the panel is up (`Index.svelte` binds
`open`): a fixed pill over a list is a row nobody can press, and the sheet says the same press in
words at its foot (`▭ jokik_tajas`) instead. The panel grows out of the bar into the page's own flow
— the column above gives way, nothing floats over anything and there is no shade — and
<kbd>Escape</kbd>, or a press on the title area (the chevron turns over), closes it. The strip's top
hairline is also grabbable — it already *is* the track's position, so that is where the hand lands
(the family pill's own idea at the size a bar has room for), and only while the element is this
hand's: a screen's clock is the screen's to move (§7.2).

**One gate on the panel, and it is the trunk's rule read from here.** The panel above opens only
while the bar is this hand's own queue *and no screen owns it* (`own`): while a cast stands the
echo — even a blank one — is the bar's truth, so nothing of this hand's own queue is laid out under
an attached screen. That is `@stores/bar`'s `blank` rule (§7.2, the attached screen that names
nothing lends the bar nothing) said once more as a gate rather than restated: the bar's "what is on"
fold, its channels and its press words are `@stores/bar::bar$` and `cue.js::holds_of` /
`channel_of` / `press_of` / `rest_of`, and this screen folds them there — the local fold the merge
replaced is gone (`bar.test.js` holds that it stays gone), so the gate is one condition on one
reading.

**2026-12-03: the panel is gone** (`eee0b590`) — the owner retired the bar's expansion, so the
2026-11-28 status line above says what was built that day and not what ships: the component has no
`open` state, no second surface, and nothing to hide the page's corner door for
(`web/apps/rilti/Bar.svelte:7-13`; a press on the sleeve or the words opens the album's own page).
What the row draws is the door, prev, play/pause, next and the ✕ — and the ✕ is the presentation's
`dismiss`, drawn only where a screen has something up (`Bar.svelte:375-378`, `:620`,
`web/apps/talebox/ScreenRow.svelte:217-227`), so the `■` above and the "✕ that stops it" of the
2026-11-25 strip are presses no row has: a stop is the screens panel's
(`web/apps/talebox/ScreensPanel.svelte:603`). The band is a seek on either side —
`hand.js::bar_act` moves this hand's element detached and casts a `seek` at the screen attached
(`web/common/stores/hand.js:1232-1234`) — and what the screen owns is the sample it reports back
(§7.2), not the second a hand asks for.

**A cast record is the same bar, on the screen's side** (2026-11-27). The strip while a hand follows a
screen is the *screen's*: its clock, and — when the screen is on a single record, with no session to
name it by — **the record the screen's echo is holding**. The echo carries `record`/`kind` (the id is
the one fact a hand cannot reconstruct), so the strip wears that record's own sleeve at the gallery's
poster rung, asks `facts.name` for its name (never the record's id and never the screen's name: the
screen's name is *where* it plays, and that is the line under the title), and claims no place again —
the owner's report, *“Rilti's player still don't show cover for cast music.”*
**All music** — the tracks with no album tag, which the shelf leaves off — is still planned and
absent; *Artists* was planned as a tab of its own and is the Artists tab's first level now.

**What a collection says about itself** (2026-11-28): an album's card carries its own running time
beside its record count (`9 tracks · 34 min`, summed from the lengths kurji measured, and nothing
at all for an album nothing measured), the album's opened track list says it in its lede, and a
list's head wears the same ▶ an album's sleeve does — the three levels of the drill now read as
sizes of the same collection rather than as three different lists. The empty Playlists tab owes the
next step rather than a shrug: *a list is made from an album*, and the albums are one press away.

**Absent from slices 1–4, deliberately:** a history screen, download, search, tag
editing, a liked button, a second player, All music, and search or sort *inside* the drill. Slice 2
records what is played but draws none of it; the log is read by slice 3's ranker and slice 4's
playlist fold and, one day, a history screen.

## The slices

Each ships alone and has its proof; "plain work" means no decision is owed first.

1. **The shelf** — plain work, **built 2026-11-20** (`slepau/rilti`, witness
   `an_album_is_its_tags_and_its_order_is_the_filename`). The crate `slepau/rilti`
   with the album shelf as a pure function,
   one door `POST /rilti/shelf` (the audio rows the app read from kurji in,
   `[Album {key, artist, title, cover, tracks}]` out), and the rilti app's Artists tab with a queue
   that plays one album through — server-side, so no two clients can group differently. *Proof:*
   `an_album_is_its_tags_and_its_order_is_the_filename`, `agent test rilti`, a screen that plays
   an album to its end.
   **The drill and the lengths (2026-11-22).** The tab walks artists → albums → tracks
   (`web/apps/rilti/browse.js`, `browse.test.js`); an album's sleeve carries a ▶ that puts the
   album in the queue and plays it; a track row starts that album *at* that track
   (`@stores/queue`'s `begin_at`); and a `Track` carries the `duration` kurji's probe already had
   (`a_track_carries_the_length_kurji_measured`), so the list reads `4:21` where it used to read
   nothing.
2. **The playing is a fact** — plain work, **built 2026-11-20** (`slepau/rilti`:
   `play.rs`, `spine.rs`, `relay.rs`, `ends.rs`). The dataset line
   (`[datasets.rilti] blobs = 0`, `docs/doc_format.toml`), the spine schema
   with no state table, the facts face, and two doors: `POST /rilti/played`
   and `GET /rilti/history` (a fold on read). The app reports every track it
   plays — the hand's queue, and since 2026-11-29 the screen's device half too
   (§1) — in `web/apps/rilti/report.js`'s one shape; rilti's section is in
   `docs/family_services.md`. *Proof:*
   `two_spines_and_plays_in_both_orders_fold_to_one_history`,
   `a_play_made_on_one_box_is_visible_on_the_other`,
   `a_play_lands_and_the_history_folds_it_back`, and the app's
   `report.test.js`. A real two-box cell (`it`, over the join ceremony) is not
   built — the in-process carriage is the union verb's own three calls, which
   is what that cell would drive.
3. **What's next** — plain work, **built 2026-11-20** (`slepau/rilti`:
   `rank.rs`, `suggest.rs`, `ends::suggest`; `web/apps/rilti/suggest.js`). `rank` (§3) and
   `POST /rilti/suggest`: the shelf's albums ranked over the asker's own history, each with the
   sentence it was offered for; the Play screen's "What's next" rail with one tap into slice 1's
   queue. The first pick is not stored — the same history in the same hour folds to the same answer,
   which is what survives a reload. *Proof:*
   `a_skipped_album_falls_below_one_heard_whole_at_the_same_hour`,
   `the_suggest_door_ranks_the_askers_own_listening`, and the app's `suggest.test.js`.
   **The pass of 2026-11-28** (also §3, §5): recency decay, repetition suppression, the session's
   own run, the collection's shape for a cold start, the answer's `cold` flag and `quiet` flag, and
   `spread` — the set's rule — with a lead card on the Play tab instead of a rail of equal rows;
   plus the day's rulings: a stop counts for nothing, a pick must score above zero, the ask carries
   the device's `tz_offset`, a skip's rung is a fraction of the album, and a reason names its
   artist. *Proof:* the per-rule witnesses listed in §3, and `suggest.test.js`'s `cold`/`quiet`
   cells and its ask-shape cell (`tz_offset`).
4. **Playlists** — Q1's word, **built 2026-11-20** (`slepau/rilti/src/playlist.rs`,
   `ends::playlist`, `ends::playlists`; `web/apps/rilti/playlists.js`, the Playlists tab).
   The second shape — `playlist {id, name, tracks, at, deleted?}` — and its LWW fold by
   `(counter, author, op_id)`, no conflict copies; `POST /rilti/playlist` (create, rename,
   reorder, delete) and `GET /rilti/playlists`; the Playlists tab makes a list from an album,
   reorders with ↑↓, removes a track, deletes a list, and plays one through slice 1's queue
   with its ids resolved against the rows kurji still lists. The fold also feeds `rank`'s
   playlist-membership term (`a_playlist_membership_is_a_reason`). *Proof:*
   `two_concurrent_reorders_fold_to_one_winner_on_both_replicas`,
   `two_spines_and_two_reorders_fold_to_one_playlist`,
   `a_playlist_lands_and_the_playlists_door_folds_it_back`, and the app's
   `playlists.test.js` — the loser's tab draws the winner, not a stale order.
5. **Download** — Q3's word (bytes on a phone are this plan's one near-irreversible cost).
   `pins` beside the cache, a command walking an album's `b3`s over `GET /kurji/blob/{hash}`,
   the origin consulting pins first, the offline shelf. *Proof:* a unit test that a pinned
   album is not evicted by a full LRU, `test app`, and an album that plays unplugged.
6. **Not a slice: `smuni` in the ranker.** Parked (§3) until slices 1–4 have real plays.

## Open questions for the owner — the answer I take if he says nothing

**Q1 placed a playlist's concurrent reorder, and is answered and built (slice 4):** LWW by
`(counter, author, op_id)`, no conflict copies. It is no longer open; the rest keep their
numbers.

2. **May the play log be trimmed behind the seal at 12 months?** `history` is about seals, not
   facts, so the log grows forever by default (~7 MB a member a year); trimming wants an
   affinity row to survive the cut. *Silence:* do not trim.
3. **The phone's download budget in bytes.** *Silence:* 4 GiB (~14 albums), shown before a
   download starts and never exceeded silently.
4. **Does the queue follow the member between devices, or is it the device's?** *Silence:* the
   device's (§1); a device that opens mid-family starts afresh.

## Unverified

- **The 6 MB-a-minute FLAC figure** is arithmetic on 16-bit/44.1 kHz stereo, not a measurement of
  this library. What would settle it: kurji's own probe rows — `probe.b_a` × `probe.duration`,
  already on every audio record — so slice 5's screen shows the real one.
- **The 7 MB a member a year** assumes ~300 B a fact, which I did not measure; the first month of
  slice 2's log answers it.

## What "done" means for the owner's own library (2026-11-16)

The first end-to-end pass is judged on one real import: the Lady Gaga
Hi-Res Masters folder (46 FLACs, two albums, names in `01. …` order) uploaded
into the dev lane. It is done when, on that library and on the pixel lane:

- the albums are the tags' own — right titles, right artists, right covers, and
  **one album per album**, not one per folder and not one per track;
- a track's order is the filename's, and the album plays through in that order;
- playing, skipping forward/back and the play/pause state are all visible on the
  screen and survive a reload of the app;
- every play and skip lands as a `rilti` fact (`GET /rilti/history` shows them,
  in order, with the position they were left at);
- `POST /rilti/suggest` answers something defensible from that usage.

**The first real pass (2026-11-20).** `--flow rilti-library` in the pixels lane, driven over a
throwaway copy of the dev lane's data (the owner's own `.tmp/dev`, never written to): the box's
rows are **53 audio records, 44 of them tagged with an album and 9 untagged** (test files, probe
fixtures) which the shelf correctly leaves off. Those 44 are **ten albums, not two** — eight Lady
Gaga (*A Star Is Born Soundtrack* 5, *ARTPOP* 5, *Born This Way* 6, *Chromatica* 6, *Dawn Of
Chromatica* 1, *Joanne* 6, *The Fame* 6, *The Fame Monster* 4) and two with Tony Bennett (*Cheek To
Cheek* 3, *Love For Sale* 2) — because the folder's tags say so, and rilti groups by the tags, not
by the folder. Every tagged row lands on exactly one album, in filename order, each album's cover
is its first file by name that has a picture, and all ten covers answer `200 image/webp` at 500².
On screen: ten sleeves painted at both sizes, no overflow, headings clear of the shell's gear; a
tap plays through, `⏭` lands the next track, `GET /rilti/history` folds one fact per track heard
(`skip`, `skip`, `skip`, `stop`). **Not proved on it:** `ended: "done"` (the shortest file is 124 s
and nothing sleeps for minutes — the seeded lane proves `done` on two-second tones), playlists and
`suggest` over the real corpus, and any real device. Two things the pass noticed about the data,
not the code: several **title tags disagree with their filenames** (the screen names the tag, the
order follows the name), and one file arrived as `flac_1_42._Always_Remember_Us_This_Way.flac`.
