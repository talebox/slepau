# The release lane

How the family ships itself a new binary, how a node installs one, and
how a bad one gets off the box without anybody being woken up. This is
the release half of the federation plan written down
([the plan](talebox_plan.md), §Releases).

The library is `pool/src/release.rs`. The CLI is a thin shim over it in
`pool/src/cli.rs`, exactly as the exit hatch is — so `pool release …`
and `talebox release …` are the same code, not two copies of it. The
process supervisor and the `exec` live in the `talebox` binary; every
*decision* they make is a call listed under
[the supervisor's contract](#the-supervisors-contract) below.

**The one binary is the release artifact and its own front door.**
`slepau/talebox/src/web.rs` routes the same `config/routes.toml` the
nginx flavors are rendered from (the build-time table is `routing.rs`),
so a family node needs nothing installed in front of it; nginx remains
the door for TLS, subdomain and server deployments, proxying to
`TALEBOX_WEB_SOCKET`.

## Two keys, two sentences

A release is a head like any other, with one difference that is the
whole point: **the root key signs the document, not the node key.**

| Key | Says | Held by |
|---|---|---|
| `node.k` | "this document is in my pool at this sequence" | every node |
| `release.k` | "this is a release" | the publisher, and nobody else |
| `release.pub` | (verifies the above) | every node |

The node signature carries the head — GC marks from it and an export
packs it, for free, because it is the same machinery every dataset
already uses. **The root signature is the ordering**: it signs the
document's `seq`, and *that* is what cannot go backwards — a channel
keeps no high-water, so the head's own sequence is only the seat its
carrier took. The root signature is also what a node
checks before it writes a byte of a stranger's binary beside its own.
They are not interchangeable: the two signing payloads carry different
domain strings (`talebox-head-v1`, `talebox-release-v1`), so one key
wearing both hats still cannot swap its own signatures, and each
verifier compares against the key it already had a reason to believe.
`tests_release.rs` pins both directions.

**A family node holds only `release.pub`.** Everything except `publish`
and `rollback` works with nothing else — check, stage, promote,
crash-loop rollback, serving an APK to a phone. And nothing in a channel
leans on the *publisher's* private keys either: release blobs are sealed
under a public key derived from the dataset name (`release_sealer`;
releases have no confidentiality, sealing keeps the store's "every blob
is sealed, address = blake3(ciphertext)" invariant), and release heads
are **carrier-verified** — the node key merely carries them, and
`import` checks the root-signed document inside against the box's own
`release.pub`. A kit lands on any box that holds `release.pub`.

## What is in a channel head

`stable` and `canary` are datasets: `release_<channel>`, one head per
publish, retention like every dataset — **but no high-water**. Anyone can
carrier-sign a channel head, so a monotonic mark would let a stranger
wedge the channel for the real publisher: `accept` is first-writer-wins
at a sequence (an identical replay is a no-op), and **the ordering
authority is the root-signed document inside** — its `seq` must be the
sequence the head sits at, and a document that is here and wrong is junk
that must not land. `Channel::latest` walks the heads newest-first and
serves the newest believable document; a `high.json` an older build may
have left in a `release_*` folder is not the channel's sequence — read
the document, never that file (`pool/src/release.rs`,
`pool/src/tests.rs`: a stranger's head at `u64::MAX` wedges nothing).
`Heads::high_water` reads no file for a channel either: with no floor to
report it answers the channel's **position** — the newest believable head
on disk — so a beacon or a status row that asks it gets a true number
instead of a stale one.
The head's blob is a `SignedRelease` — a JSON document, root-signed:

```jsonc
{
  "release": {
    "format": 1,              // the document layout; from the future ⇒ refused
    "channel": "stable",
    "seq": 7,                 // monotonic. THIS is what cannot go backwards
    "version": "0.4.2",
    "pool_format": 1,         // the head format the shipped build *writes*
    "built_secs": 1767556923,
    "artifacts": [{
      "kind": "node",         // node | dacru | desktop | apk | arch — an open set
      "target": "x86_64-unknown-linux-gnu",
      "name": "talebox",
      "address": "…",         // blake3 of the SEALED bytes — the pool address
      "bytes": 24117248,
      "digest": "…",          // blake3 of the plaintext — what b3sum prints
      "mode": 493             // 0o755
    }],
    "rollback": false,
    "gate": null,             // the readers-first wave; null = ungated
    "notes": "…"
  },
  "root": "…", "sig": "…"
}
```

Artifacts are **whole sealed blobs**, not chunks of the document, sealed
under the channel's public dataset-derived key: the address is `blake3`
of the ciphertext, so pulling one self-verifies for free, with no key and
before any signature is consulted, and the same bytes get the same
address on every box. `Pool::blobs_of` asks a release head for the
artifacts it names, which is what keeps GC from sweeping them and what
puts them in an export — the same trick escrow object #0 uses.

Two format numbers, two jobs: **`format`** is the document's own layout —
`format > RELEASE_FORMAT` is refused with `PoolError::FromTheFuture`,
clearly and never as a panic, because a node that bricks itself on an
update it cannot read is worse than one that stays on the version it has;
**`pool_format`** is the head format the shipped build *writes*, so a
node can see, before installing anything, whether rolling back off that
build would leave snapshots the older binary refuses to load.

## Rollback is not a rewind

A rewind is somebody replaying an old head. A channel has no high-water
to refuse it, and does not need one: the root-signed document's `seq` is
the ordering, so `Channel::read` refuses a document riding at a sequence
its publisher never signed for, and a *different* head where one already
sits is `StaleSeq` (first-writer-wins; the same head again is a no-op).
A rollback moves the channel **forward** — a new sequence,
carrying an *older version*, with `rollback: true`:

```
seq 1  0.1.0
seq 2  0.2.0            ← the bad one
seq 3  0.1.0  rollback  ← `pool release rollback`
```

`rollback: true` is root-signed, so a node can tell a deliberate
downgrade from a mistake, and `check` says "roll back to 0.1.0" instead
of "update to 0.1.0". Publishing a lower version **without** the flag is
refused as the fat-fingered `--version` it usually is.

`pool release rollback` re-signs the newest earlier release whose version
differs from the current one, reusing its artifacts verbatim. Doing it
twice takes you back where you were — a `git revert`, not a stack. If
retention has already swept that build's artifacts the command says so
and refuses, rather than publishing a head that stages into a
`NotFound`.

## The supervisor's contract

The on-disk layout, beside the running binary and nowhere else:

```text
<dir>/talebox               the binary the supervisor execs
<dir>/talebox.next          staged, verified, executable
<dir>/talebox.next.json     what stage verified: version, digest, length
<dir>/talebox.prev          the rollback target, kept
<dir>/talebox.boots.json    boot attempts, healthy mark, poisoned versions
<dir>/talebox.flip.json     a promote or rollback in progress, until confirmed
```

`.part`-then-rename throughout, so a crash never leaves anything that
looks complete enough to exec; renaming over the running binary is fine
on unix, since the running process keeps its inode. A promote or a
rollback is one journaled flip (`flip.json`: intent, keep, rename,
confirm) with the kept build *linked* beside the current one rather than
renamed away, so a crash or power cut at any step leaves a binary in
front and a note that the next start finishes from (`Updater::heal`, run
by `mark_started`).

The supervisor's own sequence: at boot `mark_started` writes the
attempt and `should_roll_back` answers whether to `roll_back` (a re-exec
is the caller's); once serving, `mark_healthy` clears the count; on a
timer, `check` against `read_boots` decides whether to `stage` and
`promote` — and `stage` itself refuses a poisoned state. Three failed
starts inside ten minutes (`BOOT_TRIES`, `BOOT_GRACE_SECS`) is a
crash-loop; a rollback poisons the version that would not run, and a
poisoned version is not staged again — which is what keeps the same head
from walking the node back into the loop it just climbed out of.
`--force` is for the case where the machine was broken and the build was
not.

**A promote is a statement of intent, and the boot reconciles it.** The
`release_update` record is written where the flip is
(`slepau/talebox/src/update.rs::poll_channel`), before the re-exec,
because that write is the process's only chance — so it names the build
that was moved *into place*, not the build that ran. The boot that
actually ran reconciles the two (`slepau/talebox/src/update.rs::reconcile`,
before `mark_started` relabels anything): the newest
`release_update`/`release_rollback` must name the build that is running,
and a boot state naming another build is the same disagreement. Either
one is a `release_mismatch` node record and a loud line. The road not
taken is writing the row from the boot instead: a promote whose build
dies before `main` (the section above) would then leave no record at all,
and that promote is exactly the news the log has to carry.

Two rules under all of that. **Boot state nobody can read is an error,
and nothing resets it.** `talebox.boots.json` remembers a build that
crash-looped here, so a torn one read as fresh would let that build be
staged again without `--force`: `Updater::read_boots` refuses (fresh only
when there is no file yet), every decision goes through it — `stage`
included — and `should_roll_back` answers nothing rather than roll back
on a guess, leaving the bytes for a human. **The updater holds the
binary's folder.** Every public entry takes one `DirLock` on `<dir>` for
its duration, so the CLI beside a running node, or two supervisors'
ticks, never both "finish" one flip and both report success.

Everything returns plain data — `Rollback`, `Promotion`, `Staged`,
`Check` — because `pool` does not know vreji exists; the caller writes
the record, and the doc requires one on rollback.

### When the binary never reaches `main`

Everything above is marked by the node itself, from inside its own
process — which only covers a binary that *starts*. One that dies in the
dynamic linker (a symbol version this box's libc does not have, a bad
interpreter, a torn write that still looks enough like an ELF to exec)
marks nothing: systemd saw the start, we did not, the attempt list stays
empty and the rollback built for exactly this never fires.

The supervisor's half closes it, and it is a drop-in rather than code —
`slepau/talebox/pkg/boot-contract.conf`, installed beside the unit. Its
`ExecStopPost` hook runs the **previous** binary, on exit codes 126|127|203
only, to record the attempt on the front binary's behalf; three of them
and `release boot` moves `.prev` back into place and poisons the version,
so the node will not re-stage the build that just broke it. The same file
sets `StartLimitBurst`, so systemd does not restart forever while a dead
node looks busy — the burst has to outlast the rollback, which needs
three strikes plus the start that runs the restored binary.

Two things make it safe to run a second `talebox` beside a dead one: the
`DirLock` above, and the exit codes, gated to the ones that mean *never
reached `main`* — any other code means the in-process mark already ran,
and marking twice would count one bad start as two. `--version` is left
out on purpose: the hook runs the *previous* binary, so its own version
is the wrong answer, and wrong quietly — `mark_started` would read an
unfamiliar version as a clean slate, relabel the ledger, and the rollback
would blame and poison the one build known to run on this box instead of
naming the one that broke. Omitted, `release boot` resolves it to
whatever the ledger says is in front.

## The commands

```sh
pool release publish --channel stable --version 0.4.2 \
  --artifact node:x86_64-unknown-linux-gnu:target/release/talebox \
  --artifact node:aarch64-unknown-linux-gnu:target/aarch64/release/talebox \
  --artifact apk:android:app/build/talebox.apk \
  --notes "invites, safety screen"
pool release show     --channel stable
pool release check    --channel stable --into /opt/talebox
pool release stage    --channel stable --into /opt/talebox
pool release promote  --into /opt/talebox --version 0.4.2
pool release rollback --channel stable
```

`publish` mints `keys/release.k` and `keys/release.pub` the first time it
runs, and says out loud that they belong in the escrow ceremony — see
[the recovery kit](talebox_recovery.md). `pool release gate --version
0.4.2` gives the same refusal `publish` would, before anything is built;
`scripts/release.nu` runs it first.

**A cross row carries no `web-search`.**
`scripts/release.nu::node_features` gives the host triple the full
`NODE_FEATURES` and every other triple `lanli,progra`, and the publish
prints both the feature set and the opt-out in so many words. The reason
is a linker one: `web-search` enables tavla's 50-engine metasearch
(`searxng-rs`), which brings a second HTTP/TLS stack whose `openssl-sys`
wants an aarch64 OpenSSL to link against, and Arch's `aarch64-linux-gnu-*`
family ships binutils, gcc, gdb, glibc and the kernel headers and no
openssl among them. Building OpenSSL from source for the triple, and
setting `OPENSSL_DIR` for that row, is the road when a cross row must
carry the metasearch too.

`release deploy <host>` sends a sealed archive of the channel and imports
it on the far end; the box verifies the head against its own
`keys/release.pub`, so the archive can come from any machine. A bare host
deploys as root; `release deploy user@host --into '~/tale'` works on a
non-root, user-service box. **`--into` is the folder the far end's binary is
in**, not a folder the archive is unpacked into: `./talebox` is run there,
its home is the `node/` beside it, and it reads `keys/release.pub` from
there because that folder is its working directory (`K_RELEASE_PUB`'s
default is the relative `keys/release.pub`). `/srv/talebox` is a system
install ([`boot-contract.conf`](../slepau/talebox/pkg/boot-contract.conf));
`~/tale` is a user-service one.

It asks before it sends. One `ssh` round trip finds out whether `./talebox`
and `keys/release.pub` are there and which channel `updates.channel` has that
box following, and a missing either-or is a refusal naming the fix — not the
`Done.` that used to sit over an import that exited 0 having *refused* the
head (it does that whenever the box cannot verify the signature). It reads
the import's own counts back, so "accepted" or "already held" is what the
last line rests on, and it ends with a SIGHUP to the node, which cuts the
poll loop's sleep short so the box takes the release now instead of at its
next tick. A node that follows no channel — the default,
`updates.channel = off` — or a different one, is named in the report: the
head is in its pool and nothing there acts on it until somebody turns the
setting on.

### A release, end to end

The four verbs the publisher types, in order — and one `ssh` to ask the box
itself. Every one of them is `scripts/release.nu`, run from the repo root
with nushell:

```sh
# 1. The version. One number, two homes: `[workspace.package] version` in
#    Cargo.toml — the channel head, the node binary, the web bundle and the
#    pacman package — and in app/Cargo.toml — the shell's own version (what
#    the app reports and `check_update` compares against the head) and the
#    APK's `versionCode`/`versionName` (`scripts/app.nu` derives them from it).
#    Bump both to the same number; `agent guards` refuses a tree where they
#    differ.

# 2. What would go out. Builds nothing, and prints the `--artifact` rows the
#    publish below would sign, the features per triple, and where the seed
#    lands (`out/bin_node[_<triple>]/talebox.seeded`). It resolves the box
#    first and refuses one that isn't there: a publish lands a channel *in* a
#    box, it never founds one.
nu -c 'source scripts/source.nu; release publish --dry-run'

# 3. Publish. Builds the web dist, the node binaries, dacru, the signed APK
#    and the pacman package; seals the non-node artifacts into each node
#    binary's seed *copy*; signs the channel head into this box's pool (in a
#    checkout that is `.tmp/dev`, from config/dev.toml; `--home <dir>` names
#    another box, which must already exist).
nu -c 'source scripts/source.nu; release publish --channel stable --notes "what changed"'

# 4. What the head says now — version, sequence, every artifact.
nu -c 'source scripts/source.nu; release show --channel stable'

# 5. Send it to the family's own server. `--into` is the folder that box's
#    binary is in; the deploy says what the far end has before it sends.
nu -c 'source scripts/source.nu; release deploy rubend@rubendpc --into "~/tale"'

# 6. Did that box take it? (Its own binary has the same verbs.)
ssh rubend@rubendpc 'cd ~/tale && ./talebox release check --channel stable'
```

The three things the far end needs, all of them checked by step 5 before it
sends anything:

- **`~/tale/talebox`** — the node binary, in the folder `--into` names.
  Deploying to a folder with no `talebox` in it is a refusal, not a `cd`
  that failed quietly.
- **`~/tale/keys/release.pub`** — the family's public half, under the
  folder the node runs from (its working directory is what decides;
  `K_RELEASE_PUB` is relative). `release deploy` sends the publisher's own
  when it has one.
- **`updates.channel = stable`** — the setting that makes a box act on what
  lands. It is a knob and it defaults to `off`, so a head can be sitting in
  a box's pool with nothing there ever looking at it; turn it on with
  `./talebox settings updates.channel stable` on that box (or
  `TALEBOX_UPDATE=stable` in its unit) and restart it.

`release publish` refuses a version that is not newer than the head, and the
version already at the head is not a rollback whatever the flag says: bump the
version in Cargo.toml *and* app/Cargo.toml. Shipping an *older* version on
purpose is `release publish
--rollback --version <older>`, or `release rollback` to point the head at the
build before the one it names now — which prints the version and sequence it
landed on.

## Android: the family's own APK, from the node

The APK is an artifact kind like any other: sealed into the pool, named
by the channel head, and served straight out of the store by
`Channel::artifact_bytes`, which checks the address and the plaintext
digest and consults no signature at all, because it does not need to.
There is no store in this path and no account.

What `pool` owns: the artifact, its custody, its address, its digest,
and getting it to the phone. What `scripts/` must produce: it **builds
and signs the APK** with `keys/apk-release.jks` (`K_APK_KEYSTORE`),
generated once and escrowed the same day, because Android will not
install an update signed by a different key; the **password** goes in
`keys/`, named in the escrow ceremony, never in `config/`; it **calls
`pool release publish`** with one `--artifact apk:android:<path>`
alongside the node binaries, so one head describes one release; and the
**node serves it** over HTTP from the channel head. All four exist
(`app keystore`, `release publish`), and the lane has been walked
end to end for real — a phone downloading `/release/apk` over TLS from a
node that holds nothing but `release.pub`; `tests_release.rs` pins the
cross-box import.

## Desktop: one package per triple, from the same head

A desktop bundle is `kind: desktop`, `target: <the publisher's triple>`
— and that identity is the whole contract. One bundle per triple per
release, and on Linux the bundle **is a pacman package**: `release
publish` runs `app build` for the plain binary, wraps it with
`makepkg` over `app/pkg/PKGBUILD` (repackaging, not rebuilding), and
publishes the `.pkg.tar.zst` as the triple's bundle, its `name` keeping
the real filename so a download saves as what it is and the repo below
can serve it by the exact name pacman asks for. AppImage and deb are
dropped on purpose: the package carries the GStreamer runtime as
dependency metadata (`webkit2gtk-4.1`,
`gst-plugins-base/-good/-bad`, `gst-libav`) and plugs the app into the
system's own update flow. Cross-building a desktop is not a thing this
lane does: the desktop bundle is the machine you publish from,
deliberately, because `cargo tauri build` wants the target OS's webview
stack under it.

`run.html` (the node's download page) offers every kind the head
carries; the installed app reads the same `/release/latest` and shows a
quiet line when its own version is behind, linking the exact-triple
bundle on a desktop and, on a phone, the node's own `run.html` in the
system browser — a deliberate road (`web/common/utils/update_offer.js`),
not a limit: a node-path download is exactly what the app's own save sheet
and the Android WebView's download listener (`Downloads.kt`) are for.
Installing what lands stays
the member's step — nothing self-installs except the node, whose
supervisor owns that contract above. Every lane's nginx proxies
`/release/` to the node's own door (`[front].release` in
`config/routes.toml`), the way it proxies the wire and the blob plane.

Publishing *fewer* artifact kinds than the head before is legal and said
out loud: `publish` prints a `⚠ carries no …` line per dropped
`kind/target`, because it is usually a forgotten `--no-apk`. Publishing a
*newer* kind is legal too, and is the half that has to be built rather
than merely allowed: `kind` is an open set — a name this build has no
variant for parses to `Kind::Other` and is carried, shown and skipped,
never staged, and never given the executable bit, because a build that
cannot name a file cannot know it is safe to run. It keeps its bytes
verbatim, which is what lets the root signature still verify over it: the
preimage spells the kind out, so an unknown one has to round-trip exactly
or nothing after it verifies either. Closed, it would not be a skipped
artifact but a refused *document*: the node fails to parse the whole
release and stops seeing updates at all, over a file it was never going
to install. Adding `dacru` and `arch` did exactly that to every node
still on the older build, and the only way out was a hand-cut release
carrying nothing but the kinds those nodes already knew. So the
maintainer-facing parse stays strict and only the wire is lenient.

## The household's pacman repo

The mirror is the home node. Beside the package, `release publish` runs
`repo-add` and publishes the metadata it wrote as `kind: arch`
(`arch:x86_64:out/release/arch/talebox.db`, and `talebox.files` beside
it). The node serves the whole repo under `GET /release/arch/{file}`
(`slepau/talebox/src/release.rs`), matching the exact filenames the head
carries — the repo-add db by its `arch` artifacts, the package by its
`desktop` one. No listing, no filesystem: the same self-verifying
`Channel::artifact_bytes` path every other artifact takes, so the repo
rides `release deploy` and GC marking for free.

What a member's Arch box adds to `/etc/pacman.conf`, with the
household's door for `<home>`:

```ini
[talebox]
SigLevel = Never
Server = https://<home>/release/arch
```

Then `sudo pacman -Sy talebox-app` installs the app with its GStreamer
runtime as real dependencies, and from then on it updates on a normal
`pacman -Syu`. **Keep the path `/release/arch` stable**: the app's
onboarding strip renders exactly this snippet with the node origin
substituted (`pacman_snippet`, `web/common/utils/updates.js`). The
package carries dacru too (`/usr/bin/dacru`, `fuse3` as an optdepend),
so on Arch the filesystem door updates on the same `pacman -Syu`; the
standalone `dacru` artifact on the download page stays for everyone else.

**Why `SigLevel = Never`:** pacman verifies detached PGP signatures and
nothing else, and the release root is an ed25519 key — the two cannot
meet without a second key ceremony. So this repo carries no signatures
and leans on what is already true: the transport is the box's own TLS,
the head naming every file is root-signed, and every blob is
address-checked before a byte leaves the node. A PGP key can be added
later without moving the repo path. **The `SigLevel` line is the
load-bearing one, and leaving it out is a broken box:** Arch's own
`/etc/pacman.conf` sets `SigLevel = Required DatabaseOptional`, a repo
stanza with no level of its own inherits it, and pacman then demands a
per-package `.sig` the household repo has never had — every `pacman
-Syu` fails with a 404 until the line is there. `Never` is the one level
that never asks; `Optional TrustAll` tolerates the missing signature but
still probes for it. The snippet shipped without the line once, and the
fix on a member's box is to add it by hand. One wrinkle, named rather
than papered over: a rollback head carries an *older* version, and pacman
won't downgrade on a plain `-Syu` — `pacman -Syuu` takes it, and
installing what lands stays the member's step.

## The readers-first wave

`gate` was reserved so that turning the wave on would be a value in a
field that already exists. The publisher may set a `Gate`
(`pool/src/release.rs`): "install me only once `readers` of my holders
have beaconed `beacon` healthy". It rides the root signature, so a node
cannot rewrite its own release order, and the ungated payload is
byte-identical to the earlier layout, so every earlier signature still
verifies. The wire counts beacons, `pool` decides: `Gate::satisfied` is
a pure function over counts, and the node hangs it on the updater's one
seam (`slepau/talebox/src/fed/gate.rs` over `update::spawn_gated`) — the
new build is staged eagerly, and only the promote waits its turn.
Readers (nodes that own nothing) go on sight of the head; the owner goes
last; `grace_secs` (default six hours) lets a fleet with a corpse in it
converge anyway, and `0` — no grace, ever — must be typed out. A release
with no gate is not gated, and a rollback head carries none, so getting
off a bad build never waits for a wave. Pinned by `tests_release.rs` and
`fed/tests.rs` (`the_wave_orders_reader_before_owner`). Setting the gate
from the CLI is still deliberately not built: `pool release publish`
always publishes ungated; a gated publish is `PublishOptions.gate`,
library-only, until a publisher asks for the wave.

## The seed — a node carries its release

A node binary downloaded from a Run page runs on a computer with no
pool, no channel and no key, so its own Run page had nothing to offer.
The fix is a **seed**: a portable, root-signed bundle of the release's
artifacts, appended to the node binary at build time and served from the
running file itself when the box has no channel of its own.

**Wiring status (2026-10-05): built, and it lands on a sibling.**
`pool::release::seed` builds, parses and finds the container (`build`,
`parse`, `from_tail`, `append_to`, pinned by `pool/src/tests_release.rs`);
`pool release seed --append-to <file>` writes one onto the file it names, and
**the two lanes that use it write a copy, never the build**: `build node
--seed [<specs>]` (`scripts/build.nu`) and `release publish` (on by default —
`--no-seed` produces the bare binary) copy the bare binary to
`<binary>.seeded` and append *there*. So `out/bin_node[_<triple>]/talebox` is
an **input**: byte-identical from one publish to the next, and the head's
`node:` row names the copy — a publish is idempotent, the same bare bytes
giving the same seeded bytes, and a `.seeded` left over from an earlier
publish is overwritten from this build's bare file before anything is sealed,
so a stale one cannot be published silently. And
`slepau/talebox/src/release.rs` serves the release lane from a published head
when there is one and from the carried seed when there is not.

The container (`pool::release::seed`, little-endian): magic `TBS1`; the
release root's public half; a signature over the payload; a `u64`
payload length; the payload JSON — `{"release": <SignedRelease>,
"files": [{kind, target, name, offset, len}]}`; the files concatenated,
with offsets relative to the container's first byte (the magic); and a
trailer (`u64 seed_len`, then magic `TBS1SEED`) that makes the seed
findable in any executable that has one.

**A seed is not a channel head, and says so.** Its document carries
`provenance: "seed"` in the root-signed payload (`Provenance`,
`pool/src/release.rs`), and `SignedRelease::check` refuses a seed
document as a head. The reason is not pedantry: the seed's bytes ride in
every distributed binary, so its genuine root-signed document is public,
and without the label anyone could lift it out and carrier-sign a head
at the very sequence the next publish means to take — first-writer-wins
would wedge the channel with a node-less release. A published release
carries `provenance: "published"` (the default, whose signing payload is
byte-for-byte the one every release already in the world was signed
over, so no old signature moves). `/release/latest` serves the label, so
a client always knows which of the two it holds: a phone may insist on
`"published"` for the family's own word; a box that has only ever run
the build it was founded from shows `"seed"`.

**A seed carries no `node` rows** — a node binary cannot contain its own
final digest — and none are invented: `/release/latest` from a seed is
exactly the carried document, so a seeded box's Run page draws the bands
the seed actually carries (phone, computer, the filesystem door). The
running build answers for itself where a row would have pointed:
`/release/self`, and `/release/artifact/node/<this machine's triple>`
when the release carries no such row, stream the running executable as
*this box's build*, with its real size and `blake3` (the ETag a client
checks). That is what makes the seed
recursive: a seeded box hands out a node binary for the next box without
ever having published one. A row is **not** synthesized into
`/release/latest` because the only honest `address` for one is the
address of the *sealed* binary, and sealing a 150 MB file on the first
page request costs seconds; `node` rows appear once a real head is
published.

Serving a seed reads `std::env::current_exe`, checks the root signature
at `parse` and every carried artifact's `blake3` at `verify_files`
before a byte leaves, and answers `/release/latest`, `/release/apk`,
`/release/artifact/{kind}/{target}` and `/release/arch/{file}` from the
carried bytes.

**A published head always wins.** The routes read the channel first and
fall back to the seed only when the channel has no believable head, so a
real publish takes over with no restart and no state. And the seed never
reaches the self-update loop — `update.rs` reads `Channel::check`, which
never sees one — so a seed can never look *newer* than a published
release, and a rollback head naming the version this box already runs
still reads `UpToDate` rather than offering the family a reinstall of
the build in front of them.

A box with neither a head nor a seed answers the release routes with a
404 that says so **and points at the Run page**
(`/web/talebox/run.html`), instead of the bare `'stable' has never been
published to` prose that used to leave a phone with nothing to act on.

A publish that carries no seed (`--no-seed`) produces exactly the
artifact this document described before this section existed.
