# OPEN — where the box has to catch up with the tale

The tales describe the finished box. Where the built box does something else, the box changes, not the tale. This is that list, from the mechanics review of 2026-09-02. Each item names the tale that promises it.

## Behaviour to change

1. **The box and the mount install themselves.** `talebox` on first boot and `dacru mount` on first run each write their own systemd user unit, enable it, and from then on watch themselves as daemons — one-time managers, not foreground processes. No hand-written unit file, no "Ctrl-C to unmount". *Its alive* says the box "made itself a fixture of the flat"; *Huh* prints only "Mounted at /home/luka/tale."
   - Today: `first_boot.rs` defaults the data dir to a relative `node/`, refuses a non-interactive first boot, and nothing writes a unit. `dacru mount` stays in the foreground.
2. **Export is one compressed file.** `talebox export --out family.tale` writes a single compressed archive, not a directory. *The exit*: "One file. Mine to copy to a disk in a drawer."
   - Today: the CLI writes "the archive directory"; `docs/talebox_recovery.md` tells you to `tar czf` it yourself.
3. **Updates are never automatic.** No timer, no fetching from the web. A person either downloads a release by hand, or presses an explicit "update" in the app that shows the release version and its notes first. Crash-loop rollback stays.
   - **Escape hatch:** someone who runs the box they downloaded and later builds from source must be able to upload their own release. They prove they physically own the box and the family — the recovery passphrase, or something with the same weight — and the family accepts the self-built release from then on. Not designed yet.
   - Today: `update.rs` polls the box's own pool on a channel; a head arrives by `talebox release deploy` or family spread; the tale no longer mentions any of it.

## Caught up

4. **First boot asks who you are before it announces the front door.** Done 2026-09-07. `first_boot.rs` hands the address over after the ceremony, last, and the whole ceremony now prints *Its alive* line for line. A boot that refuses for want of a TTY prints no address at all — it never finished a ceremony, and nothing is listening on that port. The account's password echoes nothing and is asked for twice, so the tale grew an `Again:` line; the tale also names the question, which is `Who's the superuser?`.

## Waiting on a decision

5. **`dacru watch` after `dacru adopt`.** *The cutover* watches `~/Pictures ~/Documents` after adopting `~/Pictures`. Today `watch` drops a folder that is already a window into the mount, so only `~/Documents` is watched and status says one folder. Either the tale watches only `~/Documents`, or `watch` accepts a window and treats it as already done.
6. **How far back the log keeps entries.** *The log gossips* says an entry retires once a bookmark covers it. Today it retires once the *second-newest* bookmark covers it (`common/src/spine/seal.rs`). Either the tale says "two bookmarks", or the trim moves to the newest and a copy on the older bookmark takes a full checkpoint instead of ops.

## Settled — the tale already tells the truth

- The attic's tag doesn't keep a photo alive; only the owner and notes do. *Three hands*: "Only when you and every note let go do I bury it 🪦." No code change.
- Ingest files a drive under the machine it was plugged into: `hosts/luka-laptop/run/media/luka/OLD_EXTERNAL/`. *The attic* shows that path.

7. **The phone has no way in but an upload button.** *Lucy* ends on it: "You have to click on upload and select something so... what's the point?" Tale zero says "Bring all of it: the phone 📱". Today the front door on a phone offers a file picker, nothing keeps the camera roll flowing the way `dacru watch` keeps a folder flowing. The box needs the phone's equivalent of watch — the tale stays open until it has one.

## Left out as overstated in the review

- A box on an old document is sent the new one and falls in line; only a box the new document leaves out is closed. *The pen* keeps "cast out 🫸".
- A long ingest settles once per batch, not once at the end. *The spine* keeps "settles once, at the end".
- A blind box keeps everything only when it is alone in its house. *Tiers* keeps "keeps everything".
