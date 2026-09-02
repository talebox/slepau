# Luka's box

## The itch

Luka has a laptop running Arch, a cloud drive whose rent went up again
📈, and twenty years of photos spread across it, two dead externals, and
a folder literally named `SORT_ME_2019`.

One evening the cloud mails him: *storage almost full, upgrade now.* He
doesn't upgrade. He goes looking for the thing he's half-believed should
exist all along — his things, on his hardware, organized once, leaving
him a way out at any moment. A forum thread points at **talebox**: one
binary, your own roof.

> The pitch that lands: not "sync", not "NAS". *A household for your
> things.*

## One binary

Talebox is one file. No database to stand up, no reverse proxy to
configure, no YAML. He downloads it and makes it runnable:

```sh
curl -LO https://talebox.example/get/talebox
chmod +x talebox
```

That binary carries the whole box: accounts, notes, photos, the
activity log — and it routes itself. The front door is the binary.

## First boot

He runs it in a terminal, because the first run is a **ceremony** and a
ceremony needs a human:

```sh
./talebox
```

```text
Welcome to Talebox!

Lets setup your tale :)

1) New household (mint fresh keys + a recovery kit)
2) Join an existing household (you have an invite link)
3) Restore from a recovery kit (the household was lost)
Type 1, 2, or 3: 1
```

He's first, so: `1`. Keys are minted, the household's document is
signed — epoch 1, one box, his. Then the box asks who holds it:

```text
Your account — the box's first admin.
Everyone else joins by invite link, later, from your desk.
Username: luka
Password:
```

And then the one question that must not be skimmed:

```text
Recovery ceremony — sealing your keys into a kit.
A passphrase will be generated and printed once.
It is the only way to recover your tale if the hardware is lost.

Write it on paper, TWICE.

Passphrase:
  crayon mumble ostrich velvet napkin brook tundra eleven madly quartz

Type 'yes' to continue: yes
Recovery kit: sealed.

Front door: http://<this-box>:4000
You're live, have fun!
```

Ten words, on paper, twice, in two rooms. The passphrase is generated,
never invented — nobody's dog's name is guarding twenty years of photos.

> If the laptop burns 🔥, the paper and a fresh binary bring the whole
> tale back.

## A fixture

A box should outlive terminal windows. The ceremony is done, so from now
on talebox boots quietly — he gives it a systemd unit and a channel to
follow:

```ini
# ~/.config/systemd/user/talebox.service
[Unit]
Description=talebox — the household's box

[Service]
ExecStart=%h/bin/talebox
Environment=TALEBOX_UPDATE=stable

[Install]
WantedBy=default.target
```

```sh
systemctl --user enable --now talebox
```

`TALEBOX_UPDATE=stable` means the box watches the release shelf, fetches
a new binary when one is signed, verifies it, and restarts itself into
it — and if a new build crash-loops, it rolls itself back and boots the
old one. Nobody is woken up.

## The browser

`http://localhost:4000` — one page, his things behind it:

- **Notes** — he starts moving lists and drafts out of six scattered
  apps. Every note has an address; a note can embed a photo, another
  note, anything.
- **The library** — his photos and videos on one timeline, by the day
  they were taken. Albums on a shelf beside it — an album is a note,
  pictures and words together — and any picture shareable by link.
- **The log** — who did what, when, from which device. Quiet until it
  matters.

Nothing installs on his phone yet, and doesn't need to: the front door
is a web page, and his LAN can see it.

## The filesystem door

The browser is a screen. Luka lives in a terminal, so he takes the other
door — `dacru`, a mount, not a screen:

```sh
sudo pacman -S fuse3
curl -LO https://talebox.example/get/dacru && chmod +x dacru

dacru login luka --node http://localhost:4000
dacru mount ~/tale
```

```text
Mounted at /home/luka/tale — Ctrl-C to unmount.
```

His notes are files now. `grep` works on them. `vim` works on them.

## The backup

The real reason he came. First the dry run — the same walk, nothing
uploaded, nothing written — because a plan you can read beats a promise:

```sh
dacru rehearse ~/Pictures
```

Then one command per messy folder:

```sh
dacru ingest ~/Pictures
dacru ingest ~/Documents
dacru ingest /run/media/luka/OLD_EXTERNAL
```

The walk is deterministic and polite:

- what the box already holds uploads **nothing** — content is matched by
  hash, not by name;
- `node_modules`, caches, venvs are skipped, **each with a receipt
  line** — every byte he didn't carry, accounted for;
- a git clone isn't walked file by file — signed in, the whole repo goes
  to the node's code shelf as one bundle, history and all, one receipt
  line; offline it's recorded as `remote + commit + dirty` instead —
  reproducible, and the receipt says so.

The first terabyte is an overnight job. He kills it once by closing the
lid; running it again picks up where it left off. The second run, weeks
later, takes minutes — almost everything already matches.

> "1.2TB walked, 780GB skipped (receipt saved), 310GB uploaded, 96k
> deduped." Nothing organized yet; already sleeping better.

## The attic

Where did it all go? **Not** dumped over his fifty good photos —
ninety thousand screenshots must not bury them. Ingested files land in
the **attic**: the archive wing, browsable, out of the way.

Two doors into it:

- in the mount: `~/tale/hosts/luka-laptop/…` — his machine's folders,
  read-only, exactly as they were. The dead external too. `grep -r
  lease ~/tale/hosts/old-external/` finds the contract the drive itself
  no longer can.
- in the browser: the attic room — crumbs, folder listings, thumbnails
  on demand, tap to download the original. Works from any device.

Out of the way isn't hidden, though. A dated memory shows on the
library's timeline under the day it was taken — the beach in 2009 right
where it belongs — while the undated pile waits behind one count and
the tax PDFs stay shelved. The photos that deserve more he puts in an
album or shares, and that act alone warms them — thumbnails ready, zero
bytes copied. There is no promote button; curation is the button.

And beside the machine mirrors, `~/tale/tree/` — the canonical tree,
writable. On a Sunday he drags a decade into shape with a file manager.
Renaming a 60k-file folder is instant, because a folder is a name, not a
million paths.

## The cutover

Months in, the trust question: why is `~/Pictures` still *also* on the
laptop's small disk?

```sh
dacru adopt ~/Pictures
```

The ceremony verifies every byte is on the box first, then swaps the
folder for a window into the mount. The originals go to dacru's trash,
not oblivion:

```sh
dacru trash                  # what adopt set aside
dacru adopt ~/Pictures --undo   # cold feet? everything back
```

And for the folders that keep growing:

```sh
dacru watch ~/Pictures ~/Documents --every 60
```

New files flow to the box on a timer. Deletions never propagate —
a mistake on the laptop stays a mistake on the laptop.

```sh
dacru status
```

```text
Signed in to http://localhost:4000. 214 notes cached at /home/luka/.local/share/dacru.
Watching 2 folders — last sync 40s ago, 12 files today.
```

## The exit that isn't a threat

Once a season, Luka checks the door he hopes never to use:

```sh
talebox export --out family.tale
```

One file, everything, sealed — his to copy to a disk in a drawer, to
verify, to drill a restore against. A household you can leave whole is
a household you can trust.

## Alone

That's Luka's whole day now: notes in the mount, photos on the
timeline, folders flowing to the box, receipts for everything else, a
passphrase on paper in two rooms.

But look at the map: **one box**. His laptop — and a laptop travels 🚗.
Every copy under one roof, and the roof has a rucksack.

> This is you. Cozy. One fire away from nothing.

The fix isn't a bigger disk. It's an **invite** 🎟 — the desktop in the
study, the cousin's spare disk under a different roof. Which is the next
tale: [how this family works](how.md).
