# The voice audit — 2026-09-12

`docs/timeline.md` G8 ("the voice audit done") and `docs/family_client.md:525`
("the voice audit in F7") name this; this is it. The rule set is `AGENTS.md`
§ **User-facing strings**, and where a tale covers a line the tale wins — those
lines are listed at the end and were not touched.

**Ed. note, 2026-09-16:** `docs/tales/luka.md`, `the_family.md` and
`remembering.md` have since been retired — their tales replaced them, as
`docs/tales/README.md` said they would — so the citations to them below are
historical. The findings themselves still stand; only the pointers moved.

**Walked:** `first_boot.rs` (gate + recovery + join), `pool/src/cli.rs`,
`talebox/src/main.rs` (`--help`, banner, exit hatch), `dacru/src/main.rs` and
its subcommands, `scripts/*.nu`, auth / chunk / kurji / lanli / tavla / vreji
sentences, `web/apps/**` copy, `web/common/**` copy, the app's shell copy.

**Counts.** 22 violations (15 fixed in the bounded slice below, 7 named and
left), 21 judgment calls (fine but could be warmer), 1 tale-conformance gap
noted for a later pass.

## Fixed in this slice — 15

The slice was `first_boot.rs`, `pool/src/cli.rs`, `talebox/src/main.rs`; every
fix is a clear rule breach, nothing else was swept.

`slepau/talebox/src/main.rs`

- **:29** — domain terms. `The Talebox node — every slepau in one process` →
  `The Talebox node — every service in one process`.
- **:32** — "exit hatch" is named as *not* user vocabulary. `The subcommands
  are the exit hatch (see talebox export --help)` → `The subcommands get your
  data out (see talebox export --help)`.
- **:44–45** — no jargon verbs. `The record — show it, sign the next one, push
  it to the peers. Federation's control surface, and the only thing that mints
  an epoch.` → `The record — show it, sign the next one, hand it to the other
  boxes. The household's story, and the only thing that makes a new epoch.`
- **:64–65** — a Rust module path in `--help`. `export / verify / import /
  drill / seal / escrow — pool::cli, mounted, so there is one implementation
  and one wording.` → `… — the same commands the pool binary runs, so there is
  one implementation and one wording.`
- **:203–207** — the boot banner: "slepau", "this node", "exit hatch". `I'm
  every slepau this node runs, in one process — and the front door too.` →
  `I'm every service in one process — and the front door too.`; `` `talebox
  --help` for the exit hatch. `` → `` `talebox --help` to get your data out. ``
  (`Hi, I'm Talebox 📦 {VERSION}!` is asserted by
  `slepau/talebox/tests/it/first_boot.rs:198` and is unchanged.)

`slepau/talebox/src/first_boot.rs`

- **:367** — crypto/HTTP jargon. `Family key: arrives over the wire, sealed to
  this box.` → `Family key: it arrives on its own, just for this box.`

`pool/src/cli.rs`

- **:103** — "heads" are not user vocabulary. `Where blobs and heads live` →
  `Where the box's storage lives`.
- **:125** — same. `Pack heads and blobs into a sealed archive` → `Pack your
  things into a sealed archive`.
- **:130** — same. `land an archive's blobs and heads here` → `land an
  archive's things here`.
- **:134** — an internal object id in help. `Escrow object #0 — the family's
  keys under a generated passphrase.` → `The recovery kit — the family's keys
  under a generated passphrase.`
- **:213–214** — same. `Seal the keyring under a freshly generated passphrase,
  store it as pool object #0, and print the passphrase once. Write it down.` →
  `Seal your keys under a freshly generated passphrase and print it once.
  Write it down.`
- **:216** — same. `Open an escrow object and write the keys back into a
  folder.` → `Open a recovery kit and write the keys back into a folder.`
- **:218** — same. `Say what an escrow object holds and what it will cost to
  open.` → `Say what a recovery kit holds and what it will cost to open.`
- **:591** — a crypto verb. `Deriving the key. This is meant to take about a
  second.` → `Opening the kit. This is meant to take about a second.`
- **:601–606** — "this node", "heads", file-mode jargon. `{} secret(s) back in
  {:?}, owner-readable only. The node can boot on these; import will now
  accept the kit's heads.` → `{} secret(s) back in {:?} — only you can read
  them. Your box can boot on them; import will bring the kit's data back.`

No test assertion pinned a changed sentence, so no assertion moved. The four
gates (fmt, check, `talebox first_boot::`, `pool`) plus the whole `talebox`
package are green.

## Violations left named — 7

Each needs a file outside the slice; none was swept.

- **`slepau/auth/src/session.rs:235`** — crypto jargon reaches a person.
  `Your login carries a claim this box can't read: {why} An admin needs to fix
  it.` → `Something in your login didn't come through: {why} An admin needs to
  fix it.`
- **`slepau/auth/src/fed.rs:267`** — internal detail. `This box has no pool
  open, so there's nowhere for a family to live yet.` → `This box isn't
  holding a family's storage yet, so there's nowhere for one to live.`
- **`slepau/kurji/src/ends.rs:647`** — an error as a question, no voice.
  `Error reading file?` → `Couldn't read that file.`
- **`slepau/kurji/src/ends.rs:477`** — a bare 404 body. `File not found: {err}`
  → `That file isn't here: {err}`
- **`slepau/chunk/src/ends.rs:156`** — a bare 404 body. `Not found` →
  `Nothing here.` (Renaming the wire word is a protocol change; this body is
  not the protocol word.)
- **`slepau/talebox/src/status.rs:44–49`** — a paragraph where one line belongs,
  with `fed/*` and a `{:?}` path. `No activity log at {:?} yet, so there is
  nothing to merge.\n…` → `No activity log yet, so there's nothing to merge. A
  box that hasn't served yet has none — that's not a fault.`
- **`pool/src/main.rs:15`** — the pool binary's own about line. `Talebox pool —
  the exit hatch and escrow object #0` → `Talebox pool — copy your data out,
  and the family's recovery kit.`

## Judgment calls — 21

Fine as they stand; tagged with the rule they brush against, so a later sweep
can decide.

- `first_boot.rs:246` — *[internal detail]* `Root key saved: {8 hex}` has no
  action attached. Warmer: `Root key saved: {} — compare it with the one on
  the invite.`
- `first_boot.rs:358–367` — *[one line]* the joiner's three-line status. Tier
  and household earn their place; it could be two lines.
- `first_boot.rs:658` — *[you/your]* `Where does this box live?` uses "this
  box" as the subject (the box lives, the person answers). Fine; `Where's
  home?` is warmer.
- `first_boot.rs:723` — *[warmth]* `No key files to escrow — first-boot ran
  before the keys were written? This should not happen.` A developer sentence;
  only fires when the box is already broken.
- `pool/src/cli.rs:482–491` — *[internal detail]* the seal report is two lines
  of `seq`, chunks and bytes.
- `pool/src/cli.rs:507–511` — *[warmth]* `{:?} did not verify. Do not trust it;
  take another copy.` The sentence is right; the Debug path is not.
- `pool/src/cli.rs:571–582` — *[internal detail]* the passphrase block's `{bits}
  bits`. The one internal detail worth keeping: strength is the ceremony's
  point (see below).
- `pool/src/cli.rs:636–641` — *[jargon]* `Escrow {:?} if you haven't — …` uses
  "escrow" as a verb and a Debug path; maintainer surface.
- `pool/src/cli.rs:799–800` — *[internal detail]* `start(s) on record inside
  the window`; supervisor surface, terse by trade.
- `pool/src/cli.rs:129` — *[jargon]* `Seal a file or a folder into the pool as
  one snapshot. The manual trigger; the node's backup service is the automatic
  one.` Operator help; "pool"/"snapshot" are the operator's words.
- `talebox/src/main.rs:48–49` — *[internal detail]* status help: `replica`,
  `fed/*`, `datasets`.
- `talebox/src/main.rs:51–52` — *[internal detail]* spine help: `the
  inspection door db.json used to be`.
- `talebox/src/main.rs:57–62` — *[internal detail]* checkout help: `the
  spelling the plan uses`.
- `slepau/lanli/src/ends.rs:118` — *[warmth]* `No model here to read it — a
  year will do.` Deliberate librarian voice, opaque on first read.
- `slepau/tavla/src/proxy.rs:837,1108` — *[warmth]* `Try again?` question-tag
  errors; the rest of tavla's refusals are in voice.
- `slepau/auth/src/user/src.rs:52` — *[jargon]* `Username blacklisted... :|`
  is the whole sentence a person gets.
- `slepau/chunk/src/db/conflict.rs:47–69` — *[jargon]* the conflict copy's own
  title (`# Notes (op)`; the parent edge rides a `parents:` block line now,
  `docs/notes.md`). Documented convention, but it is the first thing a
  person reads in the inbox.
- `dacru/src/main.rs:557–560` — *[one line / tale]* `Mounted at {} — .by-id/,
  hosts/, chunks/, kurji/ inside, plus your own folders. Ctrl-C to unmount.`
  One runtime line, but a superset of the tale's `Mounted at /home/luka/tale —
  Ctrl-C to unmount.` (`docs/tales/luka.md:110`).
- `web/common/stores/media.ts:34` — *[warmth]* `Upload success!` → `Uploaded.`
- `web/apps/chunk/store.js:210` — *[warmth]* `Couldn't save the new note` (no
  full stop).
- `web/apps/auth/Federation.svelte:179` — *[jargon]* `No wire.` on the admin
  page; "wire" is that page's own word, but How.svelte teaches boxes and
  households.

## Ceremony strings that must not be touched

`docs/tales/its_alive.md` (duplicated at `luka.md:28–62`) is the gate read
aloud, line for line; `AGENTS.md` says where a tale covers a string, the tale
wins. In `first_boot.rs` these are untouchable: `Welcome to Talebox!`,
`Let's set up your tale :)`, `1) New` / `2) Join (with an invite)` /
`3) Restore`, `What do we do?: `, `Who's the superuser?`, `User: `, `Pass: `,
`Again: `, `Recovery ceremony.` and the fire art, `Write it on 2 papers...
so... TWICE.`, `If a fire were to happen, these words resurrect us.`,
`Passphrase:`, `Type 'got it' to continue: `, `Recovery kit SEALED
◌──[✦]──◌`, the `Go here: …` shape, and `We're live, have fun!`.

Also protected (not tale-dictated, but the "must not be skimmed" rule):

- `pool/src/cli.rs:571–582` — the escrow-seal passphrase block (`Your recovery
  passphrase, printed once and stored nowhere` … `Write it on paper, twice`).
  Cut noise around it, never the ceremony.
- `pool/src/cli.rs:904` — `Recovery passphrase: `, the hidden-input prompt.
- `first_boot.rs:323` — `Booked. An admin needs to approve you.` is
  `AGENTS.md`'s own example sentence.

## Not user-facing

- **`scripts/*.nu`** — developer/lane tooling (the person is the developer,
  not the product's user). The `agent *` verdicts (`check OK`, `test OK`) are
  machine-terse on purpose. Two of them do address a person in the house voice
  (`dev.nu:301` `'($user)' won't do — ($rules.USERNAME_HUMAN)`, `dev.nu:307`
  `Those don't match, nothing was sent.`); no action under this rule set.
- Module docs, `log` lines (`warn!`/`info!`), and test assertion messages are
  internal, not copy.
- Wire words a client matches on (`NotFound`, `AuthError` in
  `common/src/utils.rs:415–426`) are protocol, not wording; renaming one is a
  protocol change.
- `web/common/stores/resources/*.ts` is generated from the resource tables.

## Already in voice (sampled)

`common/src/utils.rs:418` `That name is taken.`; `auth/db/invite.rs:538,544`
`That invite already named '{user}'. Ask the admin for a fresh link.`;
`auth/ends/mod.rs:384` `You're in — this box is yours.`; `kurji/serve.rs:757`
`Your record won't read.`; `kurji/db/tree.rs:375` `That folder isn't in the
tree anymore.`; `kurji/db/views.rs:2018` `The view moved while we were asking —
try again.`; `chunk` conflicts page `Nothing to resolve 🎉` and history
`Restored — that's the note now.`; `lanli/ends.rs:169` `Say something first.`;
`lanli/ends.rs:419` `Nothing there.`; `tavla/proxy.rs:711` `Couldn't reach the
model.`; `vreji/safety.rs:571` `Your family's data is safe.`;
`dacru/src/main.rs:260` `Not signed in — dacru login <user> first. Mounting
the cache anyway.`; `web/common/stores/stranded.js:25–26` `New version —
reload to continue.` / `You're offline — reload when you're back.`;
`web/common/utils/verdict.js:34–35` `Can't tell whether your data is safe.` /
`The log isn't answering.`; `app/src/shell.js:82` `The key or invite an admin
sent you — never an address. You only type this once.`

## Tale conformance, not voice — 1

`docs/tales/the_exit.md:12` and `luka.md:207` dictate the export's one line:
`family.tale — everything, sealed.` The export report today
(`pool/src/exit.rs`, `ExportReport`'s `Display`) prints `… export → "…"` plus
head/format lines instead. That is a tale-vs-code gap, not a voice finding;
it needs `pool/src/exit.rs` and a decision, so it was left named. (`dacru
status`'s block does match `luka.md:194–196` today.)
