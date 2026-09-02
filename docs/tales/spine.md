# One photo, three hands

## One photo, one record

A photo's bytes land **once**. Their blake3 hash is their address, and the
blob store files them under it — same bytes from two machines, two names,
two decades apart: one record 🤝.

Everything else in this tale is about who *holds* that record.

## Three hands

Three kinds of hands can hold a photo, and they are not the same:

| hand | who | what it grants |
|---|---|---|
| **owner** | a person | the Library's timeline, the quota, the right to let go |
| **claim** | a service | keeps it alive, and answers "who points here?" |
| **name** | a tree | a place — `hosts/…` as it was, `tree/…` as you want it |

*One photo, three strings on it: a person's, a note's, a name in the attic.*

> A person never claims and a service never owns. The strings are typed on
> purpose — each one grants different powers.

## The rooms you saw

You've met all three hands already, wearing rooms:

- **Library** — everything *you own*, one timeline, by the day it was
  taken.
- **Albums** — an album is a **note** 📝. The note claims every picture it
  embeds; the shelf just renders those claims as a grid.
- **Attic** — names over the same bytes: your machines' folders exactly as
  they were, and the canonical tree you shape on Sundays.

Ingest quietly makes you an owner too: a photo in the attic is already
on your timeline, filed under the day it was taken. And there is no
promote button anywhere, on purpose: acts of curation — putting a
picture in an album, sharing it — warm it on their own, thumbnails and
all. Zero bytes copied.

## Who may claim

Claims come through one door, and only services hold its key 🔑. Chunk is
the one claimant today: whenever a note changes, it restates what its notes
embed — "this is everything I reference, drop what I no longer say" — and
media reconciles. A conversation service could claim the same way someday;
the door is per-service on purpose.

And sharing rides along: a note shared with grandma shares the pictures it
claims, so the note arrives **whole** — never a broken image.

## Letting go

Delete is *your hand* coming off — nothing more.

- Other hands still on it? The record stays. The album keeps its pictures;
  the dialog says so: *"It'll stay there — this only clears your library."*
- The attic won't even unlink content a note still claims — it answers
  with the claimant's name: *"…still points here — it stays."*
- Want it out of an album? Edit the album — it's a note. Chunk restates,
  the claim lifts, and a photo nobody holds anymore is swept: record,
  bytes, every thumbnail 🍂.

> The last hand off is the only real delete. Until then, "delete" means
> "let go of yours".

## The spine

So where does all this live? Every slepau remembers the same way now — on
its **spine** 🦴: one file, holding

- the **state tables** — that service's shape (media's records, owners,
  claims, tree; auth's people; chunk's notes),
- a **config** drawer,
- and the **op-log** — every change, replayable, in order.

Each mutation lands its rows *and* its op in one transaction: the state is
always current, and the log can retell it.

Durability runs at **two speeds**. Rare, precious writes — a delete, a
move in the tree — hit the disk immediately. A thousand-part ingest
rides one sync at the end of the request. Either way, nothing is
answered "done" before it's durable.

And boot is one question: is the spine initialized? Yes → it *is* the
truth. No → the old savefile is read one last time, imported whole,
verified, and set aside — never deleted.

> Media grew the spine first, at the scale that demanded it. Then the
> container moved into `common`, and auth and chunk grew their own — same
> bones, each service its own tables, its own ops, its own file.

The pool reads it too: a sealed head is a checkpoint plus the ops since —
the same log, at wire length.

## The whole tale

One record per photo, found by its bytes. Three typed hands: owners in
the Library, claims from notes and albums, names in the attic. Delete is
letting go; the last hand off sweeps. And underneath every slepau, one
spine: tables for today, an op-log for how it got here. Have fun :)
