# OPEN — where the box has to catch up with the tale

The tales describe the finished box. Where the built box does something else, the box changes, not the tale. This is that list, from the mechanics review of 2026-09-02. Each item names the tale that promises it; the numbers are stable — the tales cite them.

## Behaviour to change

1. **The box and the mount install themselves.** `talebox` on first boot and `dacru mount` on first run each write their own systemd user unit, enable it, and from then on watch themselves as daemons — one-time managers, not foreground processes. No hand-written unit file, no "Ctrl-C to unmount". *Huh* prints only "Mounted at /home/luka/tale." (The line that used to say the box "made itself a fixture of the flat" was cut from *Its alive* in the 2026-09 passes, so the promise is this item's alone.)
   - Today: `first_boot.rs` defaults the data dir to a relative `node/`, refuses a non-interactive first boot, and nothing writes a unit. `dacru mount` stays in the foreground, and the line it prints (`dacru/src/main.rs`) is longer than the tale's.
2. **Export is one compressed file.** `talebox export --out family.tale` writes a single compressed archive, not a directory. *The exit*: "One file. Mine to copy to a disk in a drawer."
   - Today: the CLI writes "the archive directory"; `docs/talebox_recovery.md` tells you to `tar czf` it yourself.
3. **Updates are never automatic.** No timer, no fetching from the web. A person either downloads a release by hand, or presses an explicit "update" in the app that shows the release version and its notes first. Crash-loop rollback stays.
   - **Escape hatch:** someone who runs the box they downloaded and later builds from source must be able to upload their own release. They prove they physically own the box and the family — the recovery passphrase, or something with the same weight — and the family accepts the self-built release from then on. Not designed yet.
   - Today: `update.rs` polls the box's own pool on a channel; a head arrives by `talebox release deploy` or family spread; the tale no longer mentions any of it.
7. **The phone has no way in but an upload button.** *Lucy* ends on it: "You have to click on upload and select something so... what's the point?" Tale zero says "Bring all of it: the phone 📱". Today the front door on a phone offers a file picker, nothing keeps the camera roll flowing the way `dacru watch` keeps a folder flowing. The box needs the phone's equivalent of watch — the tale stays open until it has one.
8. **The invite page says one line more than the tale does.** `web/apps/login/Invite.svelte` greets a joiner with "Pick a password and you're in. That's the whole thing."; *Lucy* remembers it as "Pick a password and you're in." The tale is the source for user-facing strings, so either the page drops the tail or the tale keeps it.

## Caught up

4. **First boot asks who you are before it announces the front door.** Done 2026-09-07. `first_boot.rs` hands the address over after the ceremony, last, and the whole ceremony now prints *Its alive* line for line. A boot that refuses for want of a TTY prints no address at all — it never finished a ceremony, and nothing is listening on that port. The account's password echoes nothing and is asked for twice, so the tale grew an `Again:` line; the tale also names the question, which is `Who's the superuser?`.

## Waiting on a decision

5. **`dacru watch` after `dacru adopt`.** *The cutover* watches `~/Pictures ~/Documents` after adopting `~/Pictures`. Today `watch` drops a folder that is already a window into the mount, so only `~/Documents` is watched and status says one folder. Either the tale watches only `~/Documents`, or `watch` accepts a window and treats it as already done.

## Settled — the tale already tells the truth

6. **How far back the log keeps entries.** *The log gossips* no longer promises entry-level retention; what it says is "Every note keeps a month of its old selves", which is `WINDOW_SECS` (`slepau/chunk/src/db/history.rs`). The op-log's own trim rides behind the live floor (`common/src/spine/seal.rs`) and stays below the tale's waterline. No code change.
- The attic's tag doesn't keep a photo alive; only the owner and notes do. *Three hands*: "Only when you and every note let go do I bury it 🪦." No code change.
- Ingest files a drive under the machine it was plugged into — *The attic* keeps the rule ("The dying drive too, filed under the machine it was plugged into"), not the literal path.

## Not placed yet

9. **The librarian has no door.** `the_librarian.md` is written and unplaced: no row in the arc, no `🚪` line offering it, and till now no list of what it promises. It needs a road tale to hang off (the attic? one photo?), or it waits.

## Left out as overstated in the review

- A box on an old document is sent the new one and falls in line; only a box the new document leaves out is not let in. *The pen* keeps the refusal: "I turned it away. Politely at first, then firmly 🫸."
- A long ingest settles once per batch, not once at the end. *The spine* keeps "settles once".
- A blind box keeps everything only when it is alone in its house. *Tiers* keeps "keeps everything".
