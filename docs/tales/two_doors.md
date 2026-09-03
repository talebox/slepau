# Two doors -> nivid_barop

`http://localhost:4000`. One page, and behind it three rooms:

- **Notes.** I started dragging lists and drafts out of six apps that same night. Every note has an address, and a note can have a photo in it, another note, anything.
- **The library.** Photos and videos on one timeline, by the day they were taken. Albums on a shelf beside it — an album is just a note with pictures in it — and any picture shareable by link.
- **The log.** Who did what, when, from which device. Quiet until it matters.

Nothing to install on the phone. The front door is a web page, and every screen in the flat can see it.

That's the door for people. I live in a terminal, so I took the other one — `dacru`, a mount, not a screen:

```sh
curl -LO https://talebox.example/get/dacru && chmod +x dacru

dacru login luka --node http://localhost:4000
dacru mount ~/tale
```

```text
Mounted at /home/luka/tale — Ctrl-C to unmount.
```

My notes were files now. `grep` worked on them. `vim` worked on them. I may never leave.

Which brought me to the actual reason I'd downloaded any of this: [the backup](chunk/safij_vukid).
