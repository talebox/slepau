# The recovery kit and the escrow ceremony

What to do once, what to do yearly, and what to do on the worst day.
This is the custody half of the federation plan written down
([the plan](talebox_plan.md), §Custody): pool object #0, the two pieces
of paper, the drill, and an honest account of what is lost if both
pieces are lost.

The commands below are written `pool …`; the one `talebox` binary mounts
the same subcommands from `pool::cli` — `talebox export` and `pool export`
are the same code, not two copies of it — so on a node read `talebox`
wherever this says `pool`. The one exception is the drill's record:
`talebox drill` writes the `node_drill` row that clears the yearly
reminder, while `pool drill` — the same drill, the same report — says on
stderr that it left none. Use `talebox drill` for the yearly run.

## The shape of it

The recovery kit is **two things in two places**:

1. a **sealed export** — `family.tale`, a folder of encrypted blobs
   and signed heads that verifies itself with no keys at all;
2. the **recovery passphrase** — ten words on paper, which is the
   only thing in the world that opens the keys inside that export.

Either one alone is useless. The export without the passphrase is
ciphertext you can prove is intact and cannot read. The passphrase
without the export is ten words. That is the whole design: the thing
you copy freely and the thing you copy carefully are different
objects, and you can put them in different buildings.

Inside the export sits **pool object #0** — `escrow.json` — the
family's keyring encrypted under the passphrase with argon2id at
deliberately hostile settings (256 MiB of memory, eight passes: about
a second per guess on an ordinary machine, several on a Pi). Those
parameters are stored *inside* the object, so a future binary that
raises them can still open an old kit.

The passphrase is **generated, never invented**. Ten words from the
EFF long list is 129 bits, and there is no supply-your-own path in
the API at all. Human-invented passphrases are refused, this once.
The reason is narrow and worth saying plainly: this is the one secret
in the system with no rate limiter in front of it, no revocation, and
no expiry. Anything a person can remember unaided is inside a
dictionary somebody already owns.

## The keyring

Everything under `keys/`, and what each one is for. `keys/` is
gitignored and always has been; nothing here belongs in the repo.

| File | Env | What it is |
|---|---|---|
| `secret.k` | `K_SECRET` | The Ed25519 **signing** key for **service tokens** (`auth::service`). It no longer mints logins: sessions are signed by the box's own `node.k` under `talebox-session-v1`, `iss` = the box's name in the record. Losing it means service accounts can be issued nothing new. |
| `public.k` | `K_PUBLIC` | Its public half. Verifies service tokens. A box that only has this can check a service token and issue nothing. |
| `family.k` | `K_FAMILY` | The symmetric **sealing** key. Every blob in the pool is encrypted under it. Without it the pool is verifiable and unreadable — including, if you are not careful, the escrow object itself. See the next section. |
| `node.k` | `K_NODE` | The node's Ed25519 key. Signs the pool's heads, proves the box on the wire, and mints its sessions. A pool refuses heads signed by a key it does not hold, and a box's name in the record is derived from this key — a kit imported onto a box with a different `node.k` lands its blobs and refuses its heads. Restore this first. |
| `root.k` | `K_ROOT` | The family root's Ed25519 secret — signs the placement doc, epoch by epoch (chapter 3). Only the root-tier box holds it; it never travels over a link, which is why it is in the kit (`slepau/talebox/tests/it/doc.rs` pins that). |
| `root.pub` | `K_ROOT_PUB` | Its public half: every joining box pins it from the invite and refuses a doc it didn't sign. |

Four more belong to the release lane. They **exist now** — workstream
E built it — and the default ceremony picks them up without being
asked, because a kit that rebuilds the estate but not the ability to
ship the family a new binary is half a kit:

| File | Env | What it is |
|---|---|---|
| `release.k` | `K_RELEASE` | The release root's Ed25519 **secret**. Signs release channel heads, and signs nothing else ever. **Publisher only** — it does not belong on a family node. Without it the family can still *run* the node they have; they cannot ship themselves a new one. Minted on the first `pool release publish`. |
| `release.pub` | `K_RELEASE_PUB` | Its public half. This is what a node verifies a release with, and the only half that should be on one. Written beside the secret whenever the secret is loaded. |
| `apk-release.jks` | `K_APK_KEYSTORE` | The Android signing keystore. `pool` never reads it; it is escrowed because Android will not install an update signed by a different key, so losing this means every phone in the family uninstalls and reinstalls once. Generated once by `app keystore` (`scripts/app.nu`) and never rotated casually. |
| `apk-release.pass` | `K_APK_PASS` | The keystore's password, generated with it and stored beside it. One line. Escrowed in the same breath, because a keystore whose password is gone *is* a keystore that is gone. (`apk-release.alias` sits beside them, holds the key alias, and is not a secret — the default is `talebox`.) |

The escrow object is a named map, not a fixed pair, so nothing about
the ceremony changed to make room for them: `--secret` still takes any
file, and names are filenames, so `escrow open --out keys/`
reconstitutes the release lane along with everything else.

The release lane itself — channel heads, staging, rollback — is
documented in [the release lane](talebox_release.md).

### Why object #0 is not sealed like everything else

Everything else in the pool is encrypted with `family.k`. Object #0
cannot be, because `family.k` is one of the things inside it. A kit
you can only open if you still have the key it carries is not a kit.

So the envelope stands on its own — argon2id over the passphrase,
XChaCha20-Poly1305 over the secrets — and gets stored twice:

- as an ordinary pool snapshot in the `escrow` dataset, which hangs
  it from a head so GC never sweeps it, and which means it spreads
  with the pool automatically the day a second household joins;
- in the clear at the root of every sealed export, as `escrow.json`.

The second copy is the one a recovery actually opens. Publishing it
is the design, not a leak: it is armoured by a 129-bit passphrase and
a second of argon2id per guess, and an envelope nobody can reach on
the worst day protects nothing.

## The ceremony

Once, at a table, with a pen. Twenty minutes.

**1. Seal the keyring.** From the node, with the services stopped or
running — it does not matter, this only reads.

```sh
pool escrow seal \
  --secret keys/secret.k \
  --secret keys/public.k \
  --secret keys/family.k \
  --secret keys/node.k \
  --secret keys/release.k \
  --secret keys/release.pub \
  --secret keys/apk-release.jks \
  --secret keys/apk-release.pass
```

The last four are the release lane. On a box that is only a *node* —
which is most of them — `release.k` is not there and is skipped with a
warning; that is correct, and it is why the publisher runs the
ceremony too, on the machine that holds it. The keystore and its
password live wherever the APK gets built, which is the publisher's
machine as well; escrow them from there, in the same object as the
rest, so there is one card and not two.

With no `--secret` at all it takes the standard keyring above,
skipping with a warning anything that isn't there. Name them
explicitly the first time so you see the list.

It prints the envelope, stores it as pool object #0, and prints the
passphrase **once**. Nothing anywhere records it:

```
escrow object #0, format 1
  sealed  2026-01-04T19:02:11Z
  kdf     argon2id v0x13, m=262144 KiB, t=8, p=1
  holds   apk-release.jks, apk-release.pass, family.k, node.k, public.k, release.k, release.pub, secret.k
  head    escrow seq 1

Your recovery passphrase, printed once and stored nowhere:

    marital lyricist hazily unbolted scanning vagueness division retaliate kindling onscreen
```

**2. Write it down. Twice.** Block capitals, on card, by hand. Ten
lowercase words separated by single spaces. Retyping is forgiving of
stray spaces and capitals and of nothing else — there is no "did you
mean". Do not photograph it, do not put it in the password manager
whose master password lives on the machine you are trying to recover,
do not email it to yourself.

**3. Export.**

```sh
pool export --out /media/usb/family.tale
```

`family.tale` is a folder, not a file: an `index.json`, a
`blobs/<aa>/<bb>/<address>` tree, `heads/<dataset>/<seq>.json`, and
`escrow.json`. Boring on purpose — you can `ls` it, and re-exporting
into the same folder appends only the blobs it is missing, which is
what makes a weekly copy cost seconds. `tar czf family.tale.tgz
family.tale` if it has to travel as one file.

**4. Verify it, on a different machine.** This is the step people
skip and the step that matters.

```sh
pool verify /media/usb/family.tale
```

No keys. Not "the keys are optional" — `verify` takes a path and
nothing else, and works on a laptop that has never heard of your
family, off a disc mounted read-only.

```
  format 1, sealed, written 2026-01-04T19:04:02Z
  node   43e91b7bb2c1b42e7856df410fbe9d759ac4eb0cd236d95eb5858c9a4a796c5e
  blobs  4412 checked, 3.9 GiB, 0 corrupt, 0 missing
  heads  3
    chunk        seq 214  2026-01-04T18:00:11Z  signature ok
    escrow       seq 1    2026-01-04T19:02:11Z  signature ok
    media        seq 87   2026-01-04T18:00:14Z  signature ok
  escrow object #0, sealed 2026-01-04T19:02:11Z, argon2id v0x13, m=262144 KiB, t=8, p=1
         holds apk-release.jks, apk-release.pass, family.k, node.k,
               public.k, release.k, release.pub, secret.k

VERIFIED — no keys were needed to say so.
```

Be clear about what that proved: every blob re-hashes to its address,
the index matches what is on disk, and **one** key signed every head.
It did not prove that key is yours — the archive carries the public
key it was written with, which is exactly what makes a keyless check
possible, and a forger would carry their own. Write the `node` line
on the same card as the passphrase. Comparing them is the step that
turns "this archive is internally consistent" into "this archive is
mine".

**5. Put the two pieces in two places.** The disc goes somewhere
off-site: a relative's house, a safe deposit box, a drawer at work.
The card goes somewhere else. Not the same building, not the same
bag, not the same fire. A copy of the disc can live at home too — it
is the passphrase that must not be next to it.

**6. Write down where.** On the card, and in whatever the family
already treats as the place for that kind of note. A kit nobody can
find is a kit nobody has.

## The yearly drill

Put it in the calendar. Same week every year.

```sh
talebox drill /media/usb/family.tale
```

It verifies the kit, imports it into a throwaway pool, restores it
for real, materializes it into plain files, and prints what came
back:

```
drill of "/media/usb/family.tale"
  verify   ok — 4412 blob(s), 3.9 GiB, 3 head(s), node 43e91b7b…
  import   4412 blob(s) landed, 3 head(s) accepted
  restored into "/tmp/talebox_drill_3181_1767556923/files"

This is what you would get back:

  chunk        head 214, sealed 2026-01-04T18:00:11Z
               1 file(s), 2.1 MiB
                 chunk.json
  media        head 87, sealed 2026-01-04T18:00:14Z
               1204 file(s), 3.9 GiB
                 media/2019/summer/IMG_0041.jpg
                 media/2019/summer/IMG_0042.jpg
                 media/2021/birthday/cake.png
                 … and 1201 more

  total    1205 file(s), 3.9 GiB
```

**What a passing drill looks like:** that list looks like your life.
Not "the command exited zero" — open two or three of the files. If
you recognize the photos and the note text is your note text, the kit
works. If the list is short, or the dates stop a year ago, or the
names are strange, it does not, and today is a much better day to
find that out.

**What it proves**, precisely: that this archive plus these keys
reconstructs the estate, using the same code path a real recovery
would use. Not a checksum of the index — the actual restore.

**What it does not prove**: that the passphrase on the card is right,
because a drill run on the node uses the keys in `keys/`. Once every
few years, prove the other half too:

```sh
pool escrow open /media/usb/family.tale --out /tmp/recovered-keys
cmp /tmp/recovered-keys/family.k keys/family.k && echo "the card is good"
rm -rf /tmp/recovered-keys
```

Type the passphrase from the card, not from a file, and not from
memory. Typing it from memory tests your memory; the point is to test
the card.

The drill leaves its output behind on purpose so you can look at it.
Delete it when you are done — it is plaintext.

## The worst day: blank hardware

New box, nothing on it, the disc and the card in hand.

```sh
# 1. The keys come back first. Everything else depends on this.
pool escrow open /media/usb/family.tale --out keys/

# 2. The estate comes back second.
pool import /media/usb/family.tale

# 3. Look at it before you trust it.
pool export --decrypt --out /tmp/check
```

Step 1 must come first. A pool refuses heads signed by a node key it
does not hold — a fresh box mints its own, and the import would land
every blob and refuse every head, saying so:

```
  heads  0 accepted, 0 already held, 3 refused
    - chunk  seq 214  signed by node 43e91b7b…; this pool's node is 9c2f01a4….
             Restore the node key from the recovery kit first
```

That refusal is the high-water rule and the signature rule doing
their jobs, not a bug. Restore `keys/` and run it again.

Then start the services. Everything is where it was, with one
exception: see below.

## What dies if both are lost

Both. The disc and the card, or every copy of each.

**Nothing verifies less.** The pool that is still on the box is still
sealed, still content-addressed, still self-verifying, still
restorable. Scrub still catches a rotten byte. This is not the
scenario where the family loses its photos.

**Nothing new signs.** `K_SECRET` is gone, so no token can be minted;
`node.k` is gone, so no new head can be signed; `family.k` is gone,
so nothing sealed under it can be read again; `release.k` is gone, so
the channel can never move again — every node keeps running the build
it has, forever, and the Android keystore's loss means one
uninstall-and-reinstall on every phone.

So the answer is: **re-key, re-enroll, one family-wide re-login.**
Mint a new keyring, seal a fresh pool from the live data, run the
ceremony again with a new passphrase, and everybody signs in once.
Photos and notes survive — they are on the disk in the services' own
storage, which is where the pool reads them from. What is lost is the
old pool's *history*: the sealed snapshots under the old family key
become unreadable ciphertext, and the retention window starts over
from today.

Painful, survivable, documented. If both pieces are lost the honest
move is to say so out loud, do the re-key that week rather than
someday, and keep the old blobs until the new pool has a drill behind
it.

Losing only **one** of the two is not this scenario. Lost the card,
still have the box? Run the ceremony again today; it mints a new
passphrase and a new object #0, and old exports keep working under
the old card if it ever turns up. Lost the disc, still have the card?
Export again.

## What dies if only the release lane is lost

A separate, smaller disaster, worth its own paragraph because the
release keys can be lost on their own — they live on the publisher's
machine, which is usually not the node. **Nothing in the estate is
affected by any of this.** Notes, photos, heads and exports do not
care who signs releases.

**`release.pub`, secret kept.** Nothing. It is 32 public bytes and
`pool release publish` writes it beside the secret every time the
secret is loaded. Copy it to the node again.

**`release.k`.** The channel can never move again. Every node keeps
running the build it has, forever, and says so cheerfully — a node
with no new head is a node that is up to date. The remedy is a new
root key and a hands-on visit to each box to replace `release.pub`,
because there is no way to sign the replacement with the key that is
gone. That is the property the whole lane is built on, working
correctly, at the worst possible moment. It is exactly why the secret
is in object #0.

**`apk-release.jks`, or `apk-release.pass` without which it is
useless.** Say it plainly: **every phone in the family uninstalls and
reinstalls once.** Android refuses an update signed by a different
key, and there is no appeal, no override and no store account to fall
back on — that is the price of shipping the family its own APK from
its own node. What that costs is an evening of tapping: the app is a
shell that pins your node, so what is lost with it is the node URL,
the login, and whatever was still in the offline journal on that
phone. Everything the family owns is on the node. Mint a new keystore
with `app keystore`, publish the next release with it, escrow it
the same day, and tell everyone to reinstall once.

**The desktop bundles and the iOS build.** Neither is signed by
anything in `keys/`: the desktop artifacts are verified by their pool
address like every other blob, and iOS signing belongs to the Apple
account, whose recovery is Apple's problem and documented in
`scripts/app.nu`.

## Two honest caveats

**A cut across datasets is per-dataset consistent, never
transactional.** Each dataset in an export is one snapshot — not a
smear, not half of anything. But the snapshots were taken minutes
apart, so a note that points at a photo uploaded in that window can
point at nothing. One head cadence of dangle, on the boundary. Every
report the exit hatch prints says this, and it is stated here so
nobody has to discover it while reading a restored database at 3am.

**A pool of one buys verifiability, not fire safety.** Single-node,
the pool shares a disk with the data it protects. What the ceremony
above actually buys is an encrypted, verified copy *off the box*, by
hand, as often as you run it. Physical redundancy arrives with the
second household; until then the export on the disc in someone else's
house is the redundancy, and the yearly drill is how you know it is
real.

## Where the code is

| Thing | Where |
|---|---|
| Escrow object, argon2id, diceware | `pool/src/escrow.rs` |
| Export / import / verify / drill | `pool/src/exit.rs` |
| Channel heads, staging, rollback | `pool/src/release.rs` |
| The CLI these commands are | `pool/src/cli.rs` |
| The folder-dataset packing (`media/…` as photos in folders) | `pool/src/tree.rs` |
| Tests for all of it | `pool/src/tests_escrow.rs`, `pool/src/tests_exit.rs`, `pool/src/tests_release.rs` |
