# Luka -> nivid_barop

My cloud drive's rent went up again 😔. 20 years of photos live in it, and a folder literally named `SORT_ME_2019`.

One evening the cloud mails me: <u>storage almost full, upgrade now.</u>

No. I refuse to pay my datacenter overlords one more cent.

So I go looking for the thing I've half-believed should exist all along — **my things, everywhere, all at once**. A forum thread points at **talebox**: a single binary.

> The pitch that lands: not "sync", not "NAS". *A household for your things.*

## One binary

I download it and make it runnable:

```sh
curl -LO https://talebox.example/get/talebox
chmod +x talebox
```

## First boot

```sh
./talebox
```

```text
Welcome to Talebox!

Let's set up your tale :)

1) New
2) Join (with an invite)
3) Restore
What do we do?: 1

Who are you?
User: luka
Pass:

Recovery ceremony.
  o  o  o
 /|\/|\/|\
  \ 🔥 /
 o \ | / o


Write it on 2 papers... so... TWICE.
If a fire were to happen, these words resurrect us.

Passphrase:
  crayon mumble ostrich velvet napkin brook tundra eleven madly quartz

Type 'got it' to continue: got it

Recovery kit SEALED ◌──[✦]──◌

Go here: http://<this-box>:4000

We're live, have fun!
```

## A fixture

A box should outlive terminal windows — from now on it boots quietly, a fixture of the house:

```ini
# ~/.config/systemd/user/talebox.service
[Unit]
Description=talebox — the household's box

[Service]
ExecStart=%h/bin/talebox
# stable: the box updates itself. A new signed binary arrives, it restarts
# into it; if the new one crash-loops, it rolls back on its own. Nobody is
# woken up.
Environment=TALEBOX_UPDATE=stable

[Install]
WantedBy=default.target
```

```sh
systemctl --user enable --now talebox
```

## The browser

`http://localhost:4000` — one page, my things behind it:

- **Notes** — I start moving lists and drafts out of six scattered apps. Every note has an address; a note can embed a photo, another note, anything.
- **The library** — my photos and videos on one timeline, by the day they were taken. Albums on a shelf beside it — an album is a note, pictures and words together — and any picture shareable by link.
- **The log** — who did what, when, from which device. Quiet until it matters.

Nothing installs on my phone, and nothing needs to: the front door is a web page, and any screen in the house can see it.

## The filesystem door

The browser is a screen. I live in a terminal, so I take the other door — `dacru`, a mount, not a screen:

```sh
curl -LO https://talebox.example/get/dacru && chmod +x dacru

dacru login luka --node http://localhost:4000
dacru mount ~/tale
```

```text
Mounted at /home/luka/tale — Ctrl-C to unmount.
```

My notes are files now. `grep` works on them. `vim` works on them. I may never leave.

## The backup

The real reason I came. First, the plan:

```sh
dacru rehearse ~/Pictures
```

```text
1.2TB walked. Would upload 310GB — the rest is caches, builds,
and files already on your box. Nothing moved: this was a rehearsal.
```

It reads right, so:

```sh
dacru ingest ~/Pictures
dacru ingest ~/Documents
dacru ingest /run/media/luka/OLD_EXTERNAL   # the drive that barely spins
```

The walk is polite:

- what the box already holds uploads **nothing** — content is matched by its bytes, not its name;
- `node_modules`, caches, venvs are skipped, **each with a receipt line** — every byte I didn't carry, accounted for;
- a git clone isn't walked file by file — the whole repo goes over as one bundle, history and all; offline it's one receipt line, `remote + commit + dirty`, reproducible.

The first terabyte is an overnight job. I kill it once by closing the lid 🙈; running it again picks up where it left off. The second run, weeks later, takes minutes — almost everything already matches.

```text
1.2TB walked, 780GB skipped (receipt saved), 310GB uploaded, 96k matched.
```

> Nothing organized yet; already sleeping better.

## The attic

Where did it all go? **Not** dumped over my fifty good photos — ninety thousand screenshots must not bury them. It all landed in the **attic**, out of the way.

Two doors into it:

- in the mount: `~/tale/hosts/luka-laptop/…` — my machine's folders, read-only, exactly as they were. The dying drive too: `grep -r lease ~/tale/hosts/old-external/` finds a contract it can no longer serve itself.
- in the browser: the attic room — crumbs, folders, thumbnails on demand, tap for the original. Any screen in the house.

Out of the way isn't hidden, though. The beach in 2009 shows on the library's timeline under its day; the undated pile waits behind one count; the tax PDFs stay shelved. And the photos that deserve more? An album, a share — curation *is* the promote button. Zero bytes copied.

And beside the machine mirrors, `~/tale/tree/` — the one tree that's mine to shape. On a Sunday I drag a decade into place with a file manager. Renaming a 60k-file folder is instant: a folder is a name, not a million paths.

## The cutover

Months in, the trust question: why is `~/Pictures` still *also* on the laptop's small disk?

```sh
dacru adopt ~/Pictures
```

```text
Every byte of ~/Pictures verified on your box.
Swapped for a window into the mount — the originals wait in your trash.
```

```sh
dacru trash                     # what adopt set aside
dacru adopt ~/Pictures --undo   # cold feet? everything back
```

And for the folders that keep growing:

```sh
dacru watch ~/Pictures ~/Documents --every 60
```

New files flow to the box on a timer. Deletions never propagate — a mistake on the laptop stays a mistake on the laptop.

```sh
dacru status
```

```text
Signed in to http://localhost:4000. 214 notes cached at /home/luka/.local/share/dacru.
Watching 2 folders — last sync 40s ago, 12 files today.
```

## The exit that isn't a threat

Once a season, I check the door I hope never to use:

```sh
talebox export --out family.tale
```

```text
family.tale — everything, sealed.
```

Mine to copy to a disk in a drawer, to drill a restore against. A household you can leave whole is a household you can trust.

## Alone

That's my whole day now: notes in the mount, photos on the timeline, folders flowing to the box, receipts for everything else, a passphrase on paper in two rooms.

But look at the map: **one box**. My laptop — and a laptop travels 🚗.

> That's me. Cozy. One fire away from nothing.

The fix isn't a bigger disk. It's an **invite** 🎟 — the desktop in the study, the cousin's spare disk under a different roof. Which is the next tale: [the family](the_family.md).
