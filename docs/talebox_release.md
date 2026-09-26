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

The node signature is what makes a channel monotonic, what GC marks
from, and what an export packs — for free, because it is the same
machinery every dataset already uses. The root signature is what a node
checks before it writes a byte of a stranger's binary beside its own.

They are not interchangeable. The two signing payloads carry different
domain strings (`talebox-head-v1`, `talebox-release-v1`), so one key
wearing both hats still cannot swap its own signatures; and each
verifier compares against the key it already had a reason to believe.
`tests_release.rs` pins both directions.

**A family node holds only `release.pub`.** Everything except
`publish` and `rollback` works with nothing else — check, stage,
promote, crash-loop rollback, serving an APK to a phone. The secret
never has to be on the box that runs the software.

And nothing in a channel leans on the *publisher's* private keys
either. Release blobs are sealed under a public key derived from the
dataset name (`release_sealer` — releases have no confidentiality;
sealing keeps the store's "every blob is sealed, address =
blake3(ciphertext)" invariant and keeps addresses convergent on every
box), and release heads are **carrier-verified**: the node key merely
carries them, and `import` checks the root-signed document inside
against the box's own `release.pub`. So a kit lands on any box that
holds `release.pub`, publisher or not — which is the whole deploy
story.

## What is in a channel head

`stable` and `canary` are datasets: `release_<channel>`, one head per
publish, high-water and retention like everything else. The head's blob
is a `SignedRelease` — a JSON document, root-signed:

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
      "kind": "node",         // node | dacru | desktop | apk | arch — open, see below
      "target": "x86_64-unknown-linux-gnu",
      "name": "talebox",
      "address": "…",         // blake3 of the SEALED bytes — the pool address
      "bytes": 24117248,
      "digest": "…",          // blake3 of the plaintext — what b3sum prints
      "mode": 493             // 0o755
    }],
    "rollback": false,
    "gate": null,             // the readers-first wave, when the publisher sets one. null = ungated
    "notes": "…"
  },
  "root": "…", "sig": "…"
}
```

Artifacts are **whole sealed blobs**, not chunks of the document,
sealed under the channel's public dataset-derived key. That is
deliberate: the address is `blake3` of the ciphertext, so pulling one
self-verifies for free, with no key and before any signature is
consulted — and the same bytes get the same address on every box. `Pool::blobs_of` asks a release head for the artifacts it
names, which is what keeps GC from sweeping them and what puts them in
an export — the same trick escrow object #0 uses to hang off a head.

Two format numbers, two jobs:

- **`format`** is the document's own layout. `format > RELEASE_FORMAT`
  is refused with `PoolError::FromTheFuture` — clearly, and never as a
  panic. A node that bricks itself on an update it cannot read is worse
  than a node that stays on the version it has, so `check` reports this
  as `Verdict::Refused` and the supervisor simply carries on.
- **`pool_format`** is the head format the shipped build *writes*. It
  rides the head from the first release so a node can see, before it
  installs anything, whether rolling back off that build would leave
  snapshots the older binary refuses to load.

## Rollback is not a rewind

A rewind is somebody replaying an old head. The high-water refuses it,
the same way it refuses a stale snapshot: `StaleSeq`. Nothing about a
release changes that.

A rollback moves the channel **forward** — a new sequence, carrying an
*older version*, with `rollback: true`. *"Fleet-wide rollback = point
the head back"*, and this is what pointing back looks like when the
sequence is not allowed to move backwards:

```
seq 1  0.1.0
seq 2  0.2.0            ← the bad one
seq 3  0.1.0  rollback  ← `pool release rollback`
```

`rollback: true` is root-signed, so a node can tell a deliberate
downgrade from a mistake, and `check` says "roll back to 0.1.0" instead
of "update to 0.1.0". Publishing a lower version **without** the flag is
refused as the fat-fingered `--version` it usually is.

`pool release rollback` re-signs the newest earlier release whose
version differs from the current one, reusing its artifacts verbatim.
Doing it twice takes you back where you were — this is a `git revert`,
not a stack. If retention has already swept that build's artifacts the
command says so and refuses, rather than publishing a head that stages
into a `NotFound`.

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
looks complete enough to exec. Renaming over the running binary is fine
on unix: the running process keeps its inode. A promote or a rollback is
one journaled flip (`flip.json`: intent, keep, rename, confirm) with the
kept build *linked* beside the current one rather than renamed away, so
a crash or power cut at any step leaves a binary in front and a note that
the next start finishes from (`Updater::heal`, run by `mark_started`).

```rust
let updater = Updater::beside(&std::env::current_exe()?)?;
let channel = Channel::open(&pool, root_public(Path::new(K_RELEASE_PUB.as_str()))?, STABLE)?;

// at boot, the moment the process is alive
updater.mark_started(env!("CARGO_PKG_VERSION"))?;
if let Some(loop_) = updater.should_roll_back() {
  let record = updater.roll_back()?;      // → vreji record, then re-exec
}
// …and once it is actually serving
updater.mark_healthy(env!("CARGO_PKG_VERSION"))?;

// on a timer — a boot state that won't read is an error here too, and
// `stage` reads the state itself and refuses a poisoned one
let check = channel.check(env!("CARGO_PKG_VERSION"), Some(&updater.read_boots()?));
if check.actionable() {
  let staged = channel.stage(&updater, &Want::default())?;
  let promotion = updater.promote(&staged.version)?;
  // re-exec here. This is the one thing the library will not do for you.
}
```

Three failed starts inside ten minutes (`BOOT_TRIES`,
`BOOT_GRACE_SECS`) is a crash-loop. A `mark_healthy` clears the count;
so does promoting a different binary. A rollback poisons the version
that would not run, and a poisoned version is not staged again — which
is what keeps the same head from walking the node straight back into the
loop it just climbed out of. `--force` is there for the case where the
machine was broken and the build was not.

Two rules under all of that (2026-09-07, POOL-7). **Boot state nobody
can read is an error, and nothing resets it.** `talebox.boots.json` is
the file that remembers a build crash-looped here, so a torn one read
as fresh would let that build be staged again without `--force`.
`Updater::read_boots` refuses (fresh only when there is no file yet),
every decision in the module goes through it — `stage` included —
`should_roll_back` answers nothing rather than roll back on a guess, and
the bytes stay for a human to fix or delete once they know which build
is in front; there is no lenient view any more — the node's three readers
(the heal aftermath, the start mark, the release poll) each say so in one
error line and decide nothing. **The updater holds the binary's folder.** Every public entry —
`mark_started`, `mark_healthy`, `roll_back`, `promote`, `heal`, the
staged write — takes one `DirLock` on `<dir>` for its duration, so the
CLI beside a running node, or two supervisors' ticks, never both
"finish" one flip and both report success.

### When the binary never reaches `main`

Everything above is marked by the node itself, from inside its own
process — which can only cover a binary that *starts*. One that dies in
the dynamic linker (a symbol version this box's libc does not have, a bad
interpreter, a torn write that still looks enough like an ELF to exec)
marks nothing: systemd saw the start, we did not. The attempt list stays
empty, the crash-loop never trips, and the rollback built for exactly
this never fires. On 2026-09-07 a node self-updated into a build its libc
could not load and sat in `activating` until a human noticed;
`talebox.boots.json` read `"attempts": []` the whole time.

The supervisor's half closes it, and it is a drop-in rather than code —
`slepau/talebox/pkg/boot-contract.conf`, installed beside the unit:

```ini
ExecStopPost=-/bin/sh -c 'case "${EXIT_STATUS}" in 126|127|203) exec "${TALEBOX_HOME}/talebox.prev" release boot --into "${TALEBOX_HOME}" ;; esac'
```

The previous binary — by construction the last one that worked on this
box — records the attempt on the front binary's behalf. Three of them and
`release boot` moves `.prev` back into place and poisons the version, so
the node will not re-stage the build that just broke it. The same file
sets `StartLimitBurst`, because without one systemd restarts forever and
a dead node looks busy; the burst has to outlast the rollback, which
needs three strikes plus the start that runs the restored binary.

Two things make it safe to run a second `talebox` beside a dead one. The
`DirLock` above is already taken by every entry point, so the CLI and a
node can never both "finish" one flip. And the exit codes are gated to
the ones that mean *never reached `main`* — 127 the loader refused it,
126 not executable, 203 systemd could not exec it — because any other
code means the in-process mark already ran, and marking twice would count
one bad start as two.

`--version` is left out on purpose. The hook is running the *previous*
binary, so its own version is the wrong answer, and wrong quietly:
`mark_started` reads an unfamiliar version as a clean slate and relabels
the ledger, after which the count climbs happily under the wrong name.
The rollback still fires — it just blames, and poisons, the one build
known to run on this box, and never names the one that actually broke.
Omitted, `release boot` resolves it to whatever the ledger says is in
front, which is what the promote wrote there.

Every one of these returns plain data — `Rollback`, `Promotion`,
`Staged`, `Check` — because `pool` does not know vreji exists. The
caller writes the record; the doc requires one on rollback.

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

`publish` mints `keys/release.k` and `keys/release.pub` the first time
it runs, and says out loud that they belong in the escrow ceremony. See
[the recovery kit](talebox_recovery.md). `pool release gate --version
0.4.2` gives the same refusal `publish` would, before anything is built
— `release publish` in `scripts/release.nu` runs it first.

`release deploy <host>` sends a sealed archive of the channel and
imports it on the far end; the box verifies the head against its own
`keys/release.pub`, so the archive can come from any machine. A bare
host deploys as root; `release deploy user@host --into '~/tale'` works
on a non-root, user-service box. It ends with a SIGHUP to the node,
which cuts the poll loop's sleep short — the box takes the release now
instead of at its next tick, and a node that follows no channel just
ignores the signal.

## Android: the family's own APK, from the node

The APK is an artifact kind like any other. It is sealed into the pool,
named by the channel head, and served straight out of the store by
`Channel::artifact_bytes` — which checks the address and the plaintext
digest and consults no signature at all, because it does not need to.
There is no store in this path and no account.

What `pool` owns: the artifact, its custody, its address, its digest,
and getting it to the phone. What `pool` does not own, and what
`scripts/` must produce:

1. **`scripts/` builds and signs the APK** with
   `keys/apk-release.jks`, whose path is `K_APK_KEYSTORE`
   (default `keys/apk-release.jks`). Android will not install an update
   signed by a different key, so this keystore is generated **once**,
   never rotated casually, and escrowed the same day.
2. **The keystore password** is a secret like any other. Put it in
   `keys/`, name it in the escrow ceremony (`--secret`), and never in
   `config/`.
3. **`scripts/` calls `pool release publish`** with one
   `--artifact apk:android:<path>` alongside the node binaries, in the
   same publish, so one head describes one release.
4. **The node serves it** over HTTP from the channel head — a handler
   over `Channel::artifact_bytes`, in the `talebox` bin, not here.

All four exist now (`app keystore`, `release publish --apk`), and the
lane has been walked end to end for real: publish on one box,
`release deploy user@host`, a phone downloading `/release/apk` over TLS
from a node that holds nothing but `release.pub`. `tests_release.rs`
pins the cross-box import beside it.

## Desktop: one package per triple, from the same head

A desktop bundle is `kind: desktop`, `target: <the publisher's triple>`
— and that identity is the whole contract. One bundle per triple per
release, and on Linux the bundle **is a pacman package**:
`release publish --desktop` runs `app build` for the plain binary, wraps
it with `makepkg` over `app/pkg/PKGBUILD` (repackaging, not rebuilding —
the PKGBUILD installs the built binary, the desktop file and the icon),
and publishes the `.pkg.tar.zst` as the triple's bundle. The artifact's
`name` keeps the real filename so a download saves as what it is — and
so the repo below can serve it by the exact name pacman asks for.

AppImage and deb are dropped on purpose:
the package carries the GStreamer runtime as dependency metadata
(`webkit2gtk-4.1`, `gst-plugins-base/-good/-bad`, `gst-libav` —
WebKitGTK plays video through GStreamer, and without `appsink` the
pipeline can't even be constructed), and it plugs the app into the
system's own update flow. A bare binary or an unmanaged bundle loses
both.

Cross-building a desktop is not a thing this lane does: `--desktop`
bundles the machine you publish from, and a release for two desktops is
two publishes' worth of builds or a second machine — deliberately,
because `cargo tauri build` wants the target OS's webview stack under
it.

`run.html` (the node's download page) offers every kind the head
carries; the installed app reads the same `/release/latest` and shows a
quiet line on the home island when its own version is behind, linking
the APK on a phone and the exact-triple bundle on a desktop. Installing
what lands stays the member's step — nothing here self-installs except
the node, whose supervisor owns that contract above.

Every lane's nginx proxies `/release/` to the node's own door
(`[front].release` in `config/routes.toml`), the way it proxies the
wire and the blob plane — a download page that can't see its own
releases was the bug that taught us. Publishing *fewer* artifact kinds
than the head before is legal and said out loud: `publish` prints a
`⚠ carries no …` line per dropped `kind/target`, because it is usually
a forgotten `--apk`.

Publishing a *newer* kind is legal too, and this is the half that has to
be built rather than merely allowed. `kind` is an open set: a name this
build has no variant for parses to `Kind::Other` and is carried, shown
and skipped — never staged, and never given the executable bit, because
a build that cannot name a file cannot know it is safe to run. It keeps
its bytes verbatim, which is what lets the root signature still verify
over it: the preimage spells the kind out, so an unknown one has to
round-trip exactly or nothing after it verifies either.

Closed, it would not be a skipped artifact — it would be a refused
*document*. The node fails to parse the whole release and stops seeing
updates at all, over a file it was never going to install, and
`RELEASE_FORMAT` never fires because the layout did not change. Adding
`dacru` and `arch` on 2026-08-28 did exactly that to every node still on
0.7.8: `unknown variant 'dacru', expected one of 'node', 'desktop',
'apk'`, and the only way out was a hand-cut release carrying nothing but
the kinds those nodes already knew. The strictness that is right for a
maintainer typing `--artifact` is wrong for a document a stranger's
newer build signed, so `FromStr` stays strict and only the wire is
lenient.

## The household's pacman repo

The mirror is the home node. Beside the package, `--desktop` runs
`repo-add` and publishes the metadata it wrote as `kind: arch`
(`arch:x86_64:out/release/arch/talebox.db`, and `talebox.files` beside
it). The node serves the whole repo under `GET /release/arch/{file}`
(`slepau/talebox/src/release.rs`), matching the exact filenames the
head carries — the repo-add db by its `arch` artifacts, the package by
its `desktop` one. No listing, no filesystem: the same self-verifying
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
`pacman -Syu` — fetched from the same origin as everything else the
family does. **Keep the path `/release/arch` stable**: the app's
onboarding strip renders exactly this snippet with the node origin
substituted (`pacman_snippet`, `web/common/utils/updates.js`).

The package carries dacru too (`/usr/bin/dacru`, with `fuse3` as an
optdepend — only `dacru mount` needs it), so on Arch the filesystem
door updates on the same `pacman -Syu` as the app. The standalone
`dacru` artifact on the download page stays for everyone else.

**Why `SigLevel = Never`:** pacman verifies detached PGP signatures and
nothing else, and the release root is an ed25519 key — the two can't
meet without a second key ceremony. So this repo carries no signatures,
and leans on what is already true: the transport is the box's own TLS,
the head naming every file is root-signed, and every blob is
address-checked before a byte leaves the node. A PGP key (`.sig` files
beside the artifacts, `SigLevel = Required`) can be added later without
moving the repo path.

**The `SigLevel` line is the load-bearing one, and leaving it out is a
broken box.** Arch's own `/etc/pacman.conf` sets
`SigLevel = Required DatabaseOptional` in `[options]`, and a repo stanza
with no level of its own inherits it — so pacman demands a per-package
signature, asks the node for
`talebox-app-<version>-1-x86_64.pkg.tar.zst.sig`, and the household repo
has never had one:

```
error: failed retrieving file 'talebox-app-0.7.12-1-x86_64.pkg.tar.zst.sig' from home.talebox.dev : The requested URL returned error: 404
error: failed to commit transaction (unexpected error)
```

Every `pacman -Syu` on that box, until the line is there. `Never` is the
one level that never asks: `Optional TrustAll` tolerates the missing
signature but still probes for it, so the 404 stays in the transcript and
the whole thing rests on how forgiving this pacman feels about an
optional payload it couldn't fetch. We shipped the snippet without the
line once (0.7.12 and earlier) — that is the bug this paragraph exists
for, and the fix on a member's box is to add it by hand.

One wrinkle, named rather than papered over: a rollback head carries an
*older* version, and pacman won't downgrade on a plain `-Syu`. `pacman
-Syuu` takes it — and installing what lands stays the member's step,
here as everywhere.

## The readers-first wave

`gate` was reserved in chapter 2 — always `null`, refused if not — so
that turning the wave on would be a value in a field that already
exists. Chapter 3 spent the reserve. The publisher may set a `Gate`
(`pool/src/release.rs`): "install me only once `readers` of my holders
have beaconed `beacon` healthy". It rides the root signature, so a node
cannot rewrite its own release order — and the ungated payload is
byte-identical to chapter 2's, so every earlier signature still
verifies. The wire counts beacons, `pool` decides: `Gate::satisfied` is
a pure function over counts, and the node hangs it on the updater's one
seam (`slepau/talebox/src/fed/gate.rs` over `update::spawn_gated`) —
the new build is staged eagerly, and only the promote waits its turn.
Readers (nodes that own nothing) go on sight of the head; the owner
goes last; `grace_secs` (default six hours) lets a fleet with a corpse
in it converge anyway, and `0` — no grace, ever — must be typed out. A
release with no gate is not gated, and a rollback head carries none, so
getting off a bad build never waits for a wave. Pinned by
`tests_release.rs` and `fed/tests.rs`
(`the_wave_orders_reader_before_owner`).

What is still deliberately not built: setting the gate from the CLI.
`pool release publish` always publishes ungated; a gated publish is
`PublishOptions.gate`, library-only, until a publisher actually asks
for the wave.

## The seed — a node carries its release

A node binary downloaded from a Run page runs on a computer with no
pool, no channel and no key, so its own Run page had nothing to offer
(`'stable' has never been published to`). The fix is a **seed**: a
portable, root-signed bundle of the release's artifacts, appended to the
node binary at build time and served from the running file itself when
the box has no channel of its own. The seed is the family's release,
in the binary's pocket.

**Wiring status (swept 2026-09-26 at c79826f0): the container is in the
tree, the rest of this section is the design of record and is owed.**
`pool::release::seed` builds, parses and finds the container (`build`,
`parse`, `from_tail`, `append_to`, pinned by `pool/src/tests_release.rs`),
and `pool release seed` writes one. Not built: `build node` takes no
`--seed` (`scripts/build.nu`), `release publish` assembles no seed
(`scripts/release.nu`), and `slepau/talebox/src/release.rs` answers
`/release/latest`, `/release/apk`, `/release/artifact/{kind}/{target}` and
`/release/arch/{file}` off the pool channel with no seed path and no
`/release/self`. A node binary does not yet carry its release.

**The container** (`pool::release::seed`, little-endian throughout):

```text
[seed]
  magic   "TBS1"
  pub     [32]     the release root's public half
  sig     [64]     over `payload` (the release document *and* the table)
  len     u64      payload length
  payload bytes    JSON: {"release": <SignedRelease>, "files": [
                     {"kind", "target", "name", "offset", "len"} ]}
  files   bytes    concatenated, offsets relative to the container's
                   first byte (the magic), so `parse` slices directly
[trailer]          u64 seed_len, then magic "TBS1SEED" — the last 16 bytes
```

**No node artifacts.** A node binary cannot contain its own final digest,
and the build that is running answers for itself. The carried document is
the release with its `node` rows removed — the same version, notes and
non-node artifacts, root-signed. The trailer makes the seed findable in
any executable that has one; a bare binary simply has no trailer.

**Building it.** `pool release seed --channel … --version … --artifact
kind:target:path … --out <file>` seals the given files into the real pool
exactly as `publish` would — pool sealing is deterministic, so the later
publish dedups against them and the document's addresses are the real
ones — then signs the node-less release at the channel's next sequence.
`build node --seed <file>` appends `[seed][trailer]` after the linker's
output; `--seed ''` is the bare build. `release publish` now builds the
non-node artifacts first, assembles the seed, builds every node with it,
and publishes the lot, so the head names seeded nodes.

**Serving it.** `slepau/talebox/src/release.rs` serves the pool channel
when there is one; with no head — or no pool or key at all — it parses
the seed out of `std::env::current_exe`, checks the root signature and
each artifact's `blake3` before a byte leaves, and answers `/release/latest`,
`/release/apk`, `/release/artifact/{kind}/{target}` and `/release/arch/{file}`
from the carried bytes. Nothing is imported and nothing is written: the
carried path is a read of the binary itself, and a box that later takes a
real channel prefers the pool with no state to migrate.

**The self row.** The carried document has no `node` row, so the Run page
adds one of its own: `GET /release/self` streams the running executable
(seed and all), and `Run.svelte` shows it as *this box's build* whenever
the document carries no node artifacts. That is what makes the seed
recursive — a node downloaded from a carried page carries the same seed
and answers the same page — and it is why the row is host-target only and
not root-signed: it is the file the answer is coming from, digest and all,
not a published one.

The seed's size is the release's size minus its nodes: `dacru`, the APK
and the desktop bundle when the publish built them, nothing when it
built none. A publish that carries no seed (`--no-seed`) produces exactly
the artifact this document described before this section existed.
