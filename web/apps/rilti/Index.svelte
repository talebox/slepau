<script>
	/**
	 * **Rilti's root — the page, and only the page**: the heading, the three
	 * tabs, the shelf they draw, the corner door and the bar (`docs/rilti.md`,
	 * slices 1–4). Every piece it used to carry is its own file now:
	 *
	 * - `shelf.js` — the shelf read and asked (`POST /rilti/shelf`);
	 * - `browse.js` — the artists/albums/tracks fold, pure;
	 * - `drill.js` — where the drill is standing and the words it says;
	 * - `playlists.js` / `lists.js` — the family's lists: the pure rules, and
	 *   the store and door that write them;
	 * - `menu.js` / `Menu.svelte` / `Picker.svelte` — a row's `⋯`: one surface,
	 *   two poses (a menu at a desk, a sheet on a hand) and two steps (the
	 *   verbs, then *which list?* — `docs/ui/rilti.md` §3.7–§3.8);
	 * - `Play.svelte`, `Drill.svelte` / `Tracks.svelte`, `Lists.svelte` — the
	 *   three tabs' shapes (the album's own page is `Tracks.svelte`'s, §3.4);
	 * - `Bar.svelte` — the room's one player strip, its facts and its transport;
	 * - `@comps/ScreenDoor.svelte` + `@stores/screen_door` — the screens a hand
	 *   could attach to, and the one owner of attach/detach and its claim.
	 *
	 * What is left here is the page's own: what the tabs are called, where the
	 * drill is standing (three words, from `drill.js`'s transitions), the shelf's
	 * load, and the ranker's ask.
	 *
	 * **Tabs: Play, Artists, Playlists.** The Play screen is the box's
	 * arithmetic over the member's own history (`POST /rilti/suggest`,
	 * `rank.rs`): the top few albums with the one line each was offered for,
	 * one tap to play one through the queue. The first pick is not stored —
	 * the same history in the same hour folds to the same pick, which is why
	 * a reload shows it again.
	 *
	 * **The Artists tab is a drill, not a shelf** (the owner, 2026-11-22):
	 *
	 *     Artists ›  one artist's albums  ›  one album's tracks
	 *
	 * and **an album plays from its tile; a track plays from its row** — the
	 * card's ▶ loads the album into the queue as the album and starts it (the
	 * owner's *"quickly put it AS the playlist and play it"*), while the sleeve
	 * opens the track list and a tap on track *n* opens the same album at *n*
	 * (`@stores/queue`'s `begin_at`), so the bar says `3 of 9`.
	 *
	 * **The shelf is grouped by the box** (`POST /rilti/shelf`), so this draws
	 * what it is handed — two phones cannot group the library differently. The
	 * queue is this device's (`@stores/queue`, the shell's store, so it outlives
	 * the island) and the element is the shell's (`@stores/sound`), so the sound
	 * survives a route change. Every track start is reported to the box as one
	 * fact (`report.js`, `POST /rilti/played`), posted from the queue's own
	 * store — a track heard out in chunk is recorded exactly like one heard here.
	 *
	 * **A playlist is a fact** (slice 4, `POST /rilti/playlist`): one shape for
	 * create, rename, reorder and delete, folded by the box LWW by
	 * `(counter, author, op_id)` — exactly one reorder survives, no conflict
	 * copies.
	 *
	 * **Three tabs, three shapes** — the house's own grammar, read off
	 * `apps/kurji` and `apps/chunk`: the Play tab is a *rail* (one row per
	 * offer, its sleeve, its identity line and the ranker's sentence under it —
	 * and at a desk a second column beside it, *Lately* and *Your lists*, §3.1's
	 * C10), the Artists tab is a *drill* (sleeves down to an album's own page —
	 * its face, its two verbs, then a numbered track list), and the Playlists tab
	 * is a *list of rows* (a list's sleeve, its name and ▶, its facts and its
	 * `⋯` — its records live on the page the sleeve opens, §3.6's C11). Above
	 * them is the **places row** (§3.0): the three rooms with their marks and
	 * counts, a plate on the one you are in. One strip at the bottom is the
	 * room's only player, at both sizes.
	 *
	 * Deliberately absent (`docs/rilti.md` §"The slices"): a history screen,
	 * download, tag editing, a liked button, a second player, music with no album
	 * tag, and playlists on more than one screen.
	 */
	import { onDestroy, tick } from "svelte";
	import Gate from "@comps/Gate.svelte";
	import Modal from "@comps/Modal.svelte";
	import Notifications from "@comps/Notifications.svelte";
	import ScreenDoor from "@comps/ScreenDoor.svelte";
	import { CHEVRON, CROSS, DISC_HOLE, DISC_OUT, LIST, PLAY, PLUS, SEARCH } from "@comps/marks.js";
	import { user_assert_logged_in } from "@stores/user";
	import { screen_door } from "@stores/screen_door";
	import { app_href } from "@stores/registry";
	import { last$, queue$ } from "@stores/queue";
	import { bar$ as bar, artist_lit, lit_key_of } from "@stores/bar";
	import { sound } from "@stores/sound";
	import { fetchJson } from "@utils/network";
	import { load_shelf } from "./shelf.js";
	import { ask_of, cold_of, now_s, picks_of, quiet_of, tz_offset_of } from "./suggest.js";
	import { lately_of } from "./lately.js";
	import { album_of as shelf_album_of, artist_of, artists_of, artists_said } from "./browse.js";
	import { cover_of, facts_of, change_of, family_said } from "./playlists.js";
	import {
		at_rest,
		blurb_of,
		can_go_up,
		into_artist,
		into_kind,
		KINDS,
		kind_of,
		level_of,
		lists_said,
		mine_of,
		move_of,
		offset_of,
		open_album,
		screen_level,
		snapshot_of,
		standing_of,
		stamp_of,
		title_of,
		to_tab,
		up_standing,
		up_word_of,
	} from "./drill.js";
	import { make_lists } from "./lists.js";
	import { is_query } from "./search.js";
	import Bar from "./Bar.svelte";
	import Cover from "./Cover.svelte";
	import Drill from "./Drill.svelte";
	import ListPage from "./ListPage.svelte";
	import Lists from "./Lists.svelte";
	import Menu from "./Menu.svelte";
	import Play from "./Play.svelte";

	/** **Where the drill is standing** (`drill.js`): the tab, the artist tag
	 *  tapped (`""` is the blank bucket, `null` the root), the album key
	 *  opened below it, and — at the artists' root — which of the library's
	 *  three kinds it is showing (`artists` / `albums` / `tracks`, §3.2). Four
	 *  words of the island's own — none of this is a fact, and no box is told
	 *  where anybody is looking. */
	let place = at_rest();
	/** **The artists' root's search** (`docs/ui/rilti.md` §3.2b, §7 C13): the
	 *  words in the field. Matched in place (`search.js` — no submit, no ask),
	 *  and cleared when the press goes anywhere else: a place is not a query. */
	let query = "";
	/** **The record a search result opened its album on** (§3.2b): the page's
	 *  row wears the mark and is scrolled into view. An inert reveal — nothing
	 *  plays — and it is not part of the drill's own place. */
	let reveal = null;
	let albums = [];
	let picks = [];
	/** **Has this member played enough to be a history?** The box's own word with
	 *  the picks (`suggest.js::cold_of` — thinness, not emptiness), worn by the
	 *  Play tab's lede — a rail over a thin log is the one place the screen must
	 *  not sound like a memory. */
	let cold = false;
	/** …and the ranker's own refusal of a rail: every candidate was a brake or a
	 *  shrug, so the tab says *nothing stands out* instead of drawing an empty
	 *  list (`suggest.js::quiet_of`). */
	let quiet = false;
	/** …and the box's refusal, said in the tab instead of an empty rail that
	 *  would read as "nothing to suggest". */
	let ask_said = "";
	let rows = [];
	let loading = true;
	let complete = true;
	let said = "";
	let refused = "";
	/** The departure the rail was last asked about, and the queue's own key —
	 *  the store's `last$` object so the same stop never asks twice, and the
	 *  album on the bar so a press of play asks at once (the seed's `playing`
	 *  is what keeps it off the rail, and a stale answer never shows it). */
	let ranked = { last: $last$, key: $queue$?.key };
	/** The bar's own height, in px — measured by the bar, worn by the corner
	 *  door above it (`ScreenDoor`). */
	let bar_h = 0;
	/** **The player's panel is up** — bound from the bar (`Bar.svelte`), and the
	 *  reason the corner door goes away: the pill is fixed, and a fixed pill over
	 *  the album's list is a row nobody can press. The sheet carries the same
	 *  press, named, at its foot instead (the owner, 2026-11-28). */
	let player_open = false;
	/** **The bar is on screen** — bound from the bar (`Bar.svelte`), the room's
	 *  own `on_bar`. The corner's pills are drawn only while it is not
	 *  (`docs/ui/rilti.md` §7 C6): the owner asked for them *"when rilti doesn't
	 *  have its player out"*, and while the bar is up it already carries the
	 *  same door (`Bar.svelte`'s `.attach`) — one press, one home. */
	let on_air = false;
	/** **The bar's door row, bound up from `Bar.svelte`** (audit row 3): the page
	 *  draws the corner's pill while this is `null` or a card's question, because
	 *  the bar's one-line `.attach` only exists for exactly one active screen. */
	let door = null;
	/** **The family's lists** (`lists.js`): the fold, and the acts that change it. */
	const lists = make_lists({ refresh: () => refresh() });
	/** …and the refusals' own presses, bound where they are drawn so a keyboard
	 *  never lands on `<body>` after the surface that was holding it goes (audit
	 *  row 14). */
	let lists_try = null;
	let undo_button = null;
	/** **The list page's own name press** — the h1, editable in place (§3.6) and
	 *  the place the focus goes back to after a rename or a create. */
	let name_press = null;
	/**
	 * **The row's `⋯`, and the surface it opens** (`Menu.svelte`, `docs/ui/
	 * rilti.md` §3.7–§3.8): what the press is about, the `⋯` that was pressed
	 * (the desk's pose is anchored at it) and which step the surface starts on —
	 * a row opens the menu, an album's `＋ Add to a list` opens the picker
	 * directly. The page owns it because two surfaces open the same one (the
	 * rail and an album's list), and one surface is the ladder's rule.
	 */
	let menu = null;
	/** The Playlists tab's own `＋ New list` (`docs/ui/rilti.md` §7 C4): the
	 *  field grows in the header, Enter makes the list, Escape closes it. */
	let naming = false;
	let list_name = "";
	let list_field = null;
	/** **A list's own page** (`docs/ui/rilti.md` §3.6, §7 C11): the list whose
	 *  page is open, by id — `null` on the tab. The list itself is the fold's, so
	 *  a rename or a reorder redraws the same page from the answer, never from a
	 *  copy this page kept. */
	let list_open = null;
	/** …and its name, editable in place in the header (§3.6: *the page never
	 *  shows the new name as saved before the box's fold answers*, `lists.js`). */
	let list_renaming = false;
	let list_edit = "";
	/** **The confirm** (`§5.1`): a family list's delete is one question with the
	 *  two words that mean it, never a thumb-width ✕ beside a play press. */
	let list_confirm = null;
	/** **The undo line** (`§5.1`): `Deleted “Night Ferry”. Undo` for eight
	 *  seconds, and the undo is a create at the same id with a newer `at` — a
	 *  change, exactly like every other list fact. */
	let list_undo = null;
	let undo_timer = null;
	/** **The family's last albums played** — `GET /rilti/history`'s answer
	 *  (`lately.js`): Play's *Lately* strip and nothing else. A torn or refused
	 *  read is no rows: a fact about an afternoon is not worth a second refusal
	 *  line on a tab whose rail already answers or refuses. */
	let plays = [];
	/** **The one hold on a screen** (`@stores/screen_door`): the corner's mark and
	 *  the bar's own screen button share it, so a press never leaves a second
	 *  claim behind. */
	const hold = screen_door();
	/** **The corner's mark** (`@comps/ScreenDoor`), bound for one reason: the bar
	 *  has room for one glyph, so a press there with more than one screen asks
	 *  the list that stands here (`ScreenDoor`'s `ask`) — one question, one list,
	 *  whichever door a hand reached for. */
	let corner = null;
	const ask_screen = () => corner?.ask();
	// crossing away is not a detach: the attachment is the session's (§7.2), and
	// only the claim this page took is this page's to give back
	onDestroy(hold.let_go);
	onDestroy(() => clearTimeout(undo_timer));

	/** The shelf by artist, folded here (`browse.js`): the box said what an
	 *  album is; these say how a person walks it — the artists in tag order, the
	 *  one that is open, and the album below it. A tag or a key the reloaded
	 *  shelf no longer names falls back a level rather than drawing a stale
	 *  row. */
	$: artists = artists_of(albums);
	$: band = artist_of(albums, place.artist);
	$: opened = shelf_album_of(albums, place.album_key);
	$: level = level_of(opened, band);
	/** **The artists' root's kind** (§3.2, §7 C13) — read off the place, so a
	 *  tab press and a reload both land on the artists ('artists all the way
	 *  down' is a root's own word, never a mode the page remembers). */
	$: kind = kind_of(place);
	$: searching = is_query(query);
	/** …and the switch's own counts: the artists and albums the shelf holds and
	 *  the records in them — the facts §3.2's `Artists 2 · Albums 10 · Tracks
	 *  44` says, never a badge. */
	$: counts = {
		artists: artists.length,
		albums: albums.length,
		tracks: albums.reduce((n, album) => n + (album?.tracks?.length ?? 0), 0),
	};
	$: kinds = KINDS.map((one) => ({ ...one, count: counts[one.kind] }));
	/** …and the words the page says about it: the heading, the line under it,
	 *  and the name the back chip wears (the level it goes back to). */
	$: up_word = up_word_of(level, band, opened, !!open_list);
	/** **The list whose page is open** — the fold's own object, `null` on the tab
	 *  and on any other tab; a list the fold no longer names (deleted elsewhere,
	 *  or by this hand) falls back to the tab rather than drawing a stale page. */
	$: open_list = place.tab === "playlists" && list_open
		? ($lists.lists.find((list) => list.id === list_open) ?? null)
		: null;
	$: title = open_list ? open_list.name : title_of(place.tab, level, opened, band, kind);
	$: blurb = open_list
		? facts_of(open_list, rows)
		: blurb_of(place.tab, level, opened, band, cold, {
			artists,
			albums,
			/* **the Playlists tab's lede is the family's own fact** (§3.5): three
			   counts and a length, from the fold this page already holds — never a
			   sorting rule (`playlists.js::family_said`, the same `run_of` the
			   rows say) */
			family: family_said($lists.lists, rows),
		});
	/** **Lately** (`docs/ui/rilti.md` §3.1, §7 C9): the last albums played,
	 *  resolved against the shelf this page already holds and said in the
	 *  ranker's own whens (`lately.js`) — no new door, no stored view. */
	$: lately = lately_of(plays, albums, rows, now_s(), tz_offset_of());

	/** **The ring is the bar's container, never this hand's queue** (`@stores/bar::
	 *  lit_key_of`): the list or album the *screen* is on while a cast stands, this
	 *  hand's own otherwise — a cast never writes `$queue$`. An artist's face has no
	 *  key in the echo, so it asks `artist_lit` (the lit album's own tag, off this
	 *  page's shelf). */
	$: on_key = lit_key_of($bar, $queue$);

	/** **The header's face** (`docs/ui/rilti.md` §3.3, §3.4): an artist and an
	 *  album are the two pages that open with a sleeve and their facts — the
	 *  artist's at 7.5em beside the name at both sizes, the album's at 9.5em
	 *  under the facts on a hand and beside them at the desk. The sleeve is the
	 *  page's (`Cover.svelte`), lit while the bar is on it, so the `li.on` ring
	 *  and the HEARD mark are the ones every other sleeve wears. `null` on the
	 *  other levels, which keep the plain heading. */
	$: face = open_list
		? {
				artist: false,
				list: true,
				cover: cover_of(open_list, albums, rows),
				lit: on_key === `playlist:${open_list.id}`,
			}
		: place.tab === "artists" && level === "albums" && band
			? { artist: true, cover: band.cover, lit: artist_lit($bar, $queue$, albums, band.artist) }
			: place.tab === "artists" && level === "tracks" && opened
				? { artist: false, cover: opened.cover, lit: on_key === opened.key }
				: null;

	/**
	 * **The page's own history** (the owner, 2026-12-03: *Browser Back doesn't go
	 * up a level at all*; 2026-12-05: *make that back button go up a level, so
	 * that things like changes in the top level aren't tracked*). A press is
	 * classified once (`drill.js::move_of`): a **drill** — an artist in, an album
	 * in, a list's page — pushes one entry carrying the place in `history.state`
	 * (`snapshot_of`); a **top-level change** — a tab press, a kind switch — and
	 * every other jump *replaces* this entry in place; a **pop** — the chip with
	 * an entry behind it — asks the browser to go back, and `on_pop` adopts the
	 * entry it lands on. Back and Forward adopt an entry without pushing again,
	 * and an entry that wears no key of this page's is not ours — the shell's
	 * launcher keeps its own `overlay` flag in the same state object
	 * (`apps/talebox/Shell.svelte`), so its pops must not move us and ours must
	 * not close it.
	 *
	 * The entry also remembers where the hand was in it (`at`), written on a
	 * breath after a scroll, so a pop lands back at the height it left. None of
	 * this is a URL: a level is an entry, and a reload is the address it always
	 * was.
	 */

	/** The island's own scroller (`.scroll`, below) — the thing that actually
	 *  scrolls: `#island` clips and does not scroll (`apps/talebox/shell.scss`),
	 *  so the window's `scrollY` is always 0 here. */
	let scroller = null;
	/** The offset a pop landed with, until the level has the rows to hold it
	 *  (`null` when nothing is waiting). */
	let want_scroll = null;
	/** The debounce that keeps the entry in step with the hand (`save_entry`). */
	let save_timer = null;
	/** **How many entries of this page's stand behind the one it is on** — the
	 *  page's own memory, never the entry's (`drill.js::move_of`): `+1` on a
	 *  push, `−1` on a pop it adopts, `0` on mount, untouched by a replace and
	 *  by a foreign pop. A reload cannot know the count (`history.state` carries
	 *  places), so an island mounted deep starts at `0` and its chip replaces
	 *  instead of popping. */
	let pushes = 0;
	/** Long enough that a scroll is one write and a typed word is one, short
	 *  enough that the entry a press leaves is always current. */
	const SAVE_MS = 180;

	/** The browser's own history, when there is one: every helper below is a
	 *  no-op without it, so a page driven with no DOM never throws. */
	const has_history = () => typeof history !== "undefined" && typeof location !== "undefined";
	const state_now = () => (typeof history === "undefined" ? null : history.state);

	/** **The place the hand is on, as the page keeps it** — the drill's words and
	 *  the two beside it (the open list, the search), normalised by
	 *  `drill.js::snapshot_of`. */
	const here = () => snapshot_of(place, list_open, query);

	/** **One entry's state** — the shell's own flags kept, our place and offset
	 *  under our key (`drill.js::stamp_of`). */
	const state_for = (to, at) => stamp_of(state_now(), to, at);

	function write(to, at) {
		if (!has_history()) return;
		try {
			history.replaceState(state_for(to, at), "", location.href);
		} catch {
			// a refused write is a lost offset, never a broken press
		}
	}

	/** **The entry the hand is leaving, written where it stands** — a press can
	 *  arrive before the debounce has saved the last scroll, and the entry a Back
	 *  lands on must say the words the hand left (a typed search included), not
	 *  the ones a keystroke ago. */
	function save_now() {
		if (want_scroll != null || !scroller) return;
		write(here(), Math.max(0, scroller.scrollTop));
	}

	/** **The entry is kept in step with the hand** — its place (the typed words
	 *  are part of where you are, §3.2b) and the offset in it. Debounced and a
	 *  `replaceState`: a scroll is a thousand events and a typed word is one, and
	 *  neither is a press — nothing is stacked. */
	function save_entry(next_place, next_list, next_query) {
		clearTimeout(save_timer);
		save_timer = setTimeout(() => {
			if (want_scroll != null || !scroller) return;
			const at = Math.max(0, scroller.scrollTop);
			const to = snapshot_of(next_place, next_list, next_query);
			const entry = mine_of(state_now());
			if (move_of(entry ?? to, to, { pushes }) === "none" && offset_of(entry) === at) return;
			write(to, at);
		}, SAVE_MS);
	}

	/** **One entry stacked for a drill** — and `true` only when the browser took
	 *  it: iOS Safari's thousands-and-first `pushState` is refused, and a count
	 *  that believed a refused push would offer a chip press with no entry behind
	 *  and leave the island instead of going up. */
	function push(to) {
		if (!has_history()) return false;
		try {
			// **the offset rides with the entry**: a press can leave the level drawn
			// at the scroll the last one had (the browser keeps it), and the debounce
			// corrects this to the real height once the level has drawn
			history.pushState(state_for(to, Math.max(0, scroller?.scrollTop ?? 0)), "", location.href);
			return true;
		} catch {
			// iOS Safari's pushState cap: the place still moves, Back just won't
			return false;
		}
	}

	/** **The place is set, the entry is not** — the page's three words and the
	 *  surfaces a closed list leaves behind. Shared by every word but `pop`,
	 *  whose entry `on_pop` adopts. */
	function stand(to) {
		const standing = standing_of(to);
		place = standing.place;
		list_open = standing.list;
		query = standing.query;
		if (!standing.list) {
			list_renaming = false;
			list_edit = "";
		}
	}

	/** **The chip's pop** — one level up with an entry of ours behind it
	 *  (`drill.js::move_of`): the browser walks the stack (`history.back()`) and
	 *  `on_pop` adopts the entry it lands on. The level being left keeps the
	 *  offset it had; nothing is stacked and this entry is not rewritten. */
	function pop() {
		save_now();
		want_scroll = null;
		if (!has_history()) return;
		try {
			history.back();
		} catch {
			// no history to walk: the place stays where it is
		}
	}

	/** **A press that sets the place** — the page's one road into history: the
	 *  new place, the open list and the search move together, and
	 *  `drill.js::move_of` says which of its four words the press is. A `push`
	 *  stacks one entry (a drill, so Back can walk out of it); a `replace` takes
	 *  this entry's place (a tab press, the kind switch, a cross-branch jump);
	 *  `none` sets nothing. **A pop is the chip's alone** (`up`): a press that
	 *  lands on the level above by another road — the Playlists tab while a
	 *  list's page is open — is still a top-level change, so it replaces this
	 *  entry rather than walking the browser's history. */
	const go = (next_place, next_list = null, next_query = "") => {
		const to = snapshot_of(next_place, next_list, next_query);
		const word = move_of(here(), to, { pushes });
		if (word === "push") {
			save_now();
			want_scroll = null;
			stand(to);
			if (push(to)) pushes += 1;
			return;
		}
		want_scroll = null;
		stand(to);
		// `none` has nothing to write; everything else (`replace`, and a `pop`
		// reached by any road but the chip) takes this entry's place in place.
		if (word !== "none") write(to, Math.max(0, scroller?.scrollTop ?? 0));
	};

	/** **A pop lands on a place; it is adopted where it stands** — never pushed
	 *  again, or Back would never finish moving. Its offset comes back when the
	 *  level has the rows to hold it (`put_back`), and the surfaces about the old
	 *  place go with it. */
	function adopt(snapshot) {
		const standing = standing_of(snapshot);
		place = standing.place;
		list_open = standing.list;
		query = standing.query;
		reveal = null;
		menu = null;
		list_confirm = null;
		list_renaming = false;
		list_edit = "";
		want_scroll = offset_of(snapshot);
	}

	/** **Back and Forward** — an entry of this page's moves the place; an entry
	 *  of the shell's (its launcher, its search, another island's) does not, and
	 *  is not counted. A pop of ours leaves one fewer of our entries behind the
	 *  one it adopted, so this is the **only** place the count is read down. */
	function on_pop() {
		const snapshot = mine_of(state_now());
		if (!snapshot) return;
		if (pushes > 0) pushes -= 1;
		adopt(snapshot);
	}

	/** **The offset a pop landed with, once the level can hold it** — a pop can
	 *  arrive while the shelf or the family's lists are still being read, and a
	 *  scroll set over the loading plates is a scroll the level has no room for.
	 *  So it waits for the load (`loading` is the shelf *and* the fold — `load`
	 *  awaits both) and then lands clamped to the height the level really drew: a
	 *  shorter list must not leave a hand past its end. */
	async function put_back(at) {
		await tick();
		if (want_scroll !== at || !scroller) return;
		const max = Math.max(0, scroller.scrollHeight - scroller.clientHeight);
		scroller.scrollTop = Math.min(at, max);
		want_scroll = null;
	}

	/** The entry's own scroll, on a breath (`save_entry`). */
	const on_scroll = () => save_entry(place, list_open, query);

	/** …and the words that are not a press: typing in the root's search is where
	 *  you are, so the entry says it (§3.2b), with no entry stacked. */
	$: if (!loading) save_entry(place, list_open, query);
	$: if (want_scroll != null && !loading) put_back(want_scroll);

	/** **Where this page starts** — the entry it was mounted into, adopted when
	 *  it wears this page's key (a reload, or a Forward back into the island) and
	 *  `at_rest()` when it does not; and the entry is stamped either way, so the
	 *  first Back has a place of ours to land on. A mount does not restore the
	 *  offset (where the hand was belongs to the session that left it) and does
	 *  not know the count (`pushes` stays `0`: history.state carries places, not
	 *  how many entries of ours stand behind this one). */
	function start_from_history() {
		const starting = mine_of(state_now());
		if (!starting) return write(here(), 0);
		const standing = standing_of(starting);
		place = standing.place;
		list_open = standing.list;
		query = standing.query;
	}
	start_from_history();
	onDestroy(() => clearTimeout(save_timer));

	/** **The list's page put away** — a press (`on_tab`, `keep`, the chip) moves
	 *  the place itself; a delete that took the list out from under the page only
	 *  shuts it, and the page falls back to the tab. */
	const shut_list = () => {
		list_open = null;
		list_renaming = false;
		list_edit = "";
	};

	/** **One level up** — the chip's press, and the one rule it takes
	 *  (`drill.js::up_standing`): a list's page back to its tab, an album back to
	 *  its artist's albums, an artist back to the root. `null` where there is no
	 *  level above, which is also where the chip is not drawn (`can_go_up`) — a
	 *  second press at a root does nothing and grows nothing. With an entry of
	 *  ours behind it the press **pops**; with none (an island mounted deep) it
	 *  **replaces** this entry with the level above, so Back still leaves Rilti.
	 *  Either road is a chip press, so neither can push. */
	const up = () => {
		const next = up_standing(place, level, open_list ? list_open : null);
		if (!next) return;
		reveal = null;
		const to = snapshot_of(next.place, next.list, "");
		if (move_of(here(), to, { pushes }) === "pop") return pop();
		go(next.place, next.list, "");
	};
	const on_tab = (name) => {
		// a tab press is the tab's root: a list's page is one level down, a
		// drill's levels and the root's kind belong to the artists' place
		// (`drill.js::to_tab`), and a query belongs to nowhere. `go` closes the
		// list page and classifies the press as a top-level change — a tab press
		// is always a replace, never a pop, even when the tab's root is the level
		// the page is standing one below.
		reveal = null;
		go(to_tab(place, name), null, "");
	};
	/** **A list's sleeve / the desk's *Your lists***: open the list's page
	 *  (`docs/ui/rilti.md` §3.5, §3.6) — one press, the place the tab draws. */
	const show_list = (list) => go({ ...place, tab: "playlists" }, list.id, "");
	const on_artist = (entry) => {
		reveal = null;
		go(into_artist(place, entry));
	};
	const on_album = (album) => {
		reveal = null;
		/* **the artist the chip will wear** (§2.2 #8): an album opened from the
		   root's flat *Albums* list (or a search's album cards) used to leave
		   `place.artist` null, so the chip named one place and the press landed on
		   another. The album knows whose it is; the drill's way up is its artist
		   (`drill.js::open_album`, the same rule every road in takes). */
		go(open_album(place, album));
	};
	/** **A record found in the library** (`docs/ui/rilti.md` §3.2b, §7 C13): its
	 *  album's page, that row marked and scrolled into view — an inert reveal,
	 *  nothing plays. The query goes: the page it opens is the answer. */
	const on_find = (album, track) => {
		reveal = track.id;
		go(open_album({ ...place, tab: "artists" }, album));
	};
	/** **A rail row's *Go to the album*** (`docs/ui/rilti.md` §3.7): the album
	 *  page lives in the artists' drill, so the press moves the tab with it —
	 *  the one place the rail sends a hand to a page it does not own. */
	const on_go_album = (album) => {
		reveal = null;
		go(open_album({ ...place, tab: "artists" }, album));
	};
	/** **The bar's sleeve is a door** (the owner, 2026-11-24: *the album
	 *  cover/artist name area can become tappable to navigate to the album*): the
	 *  record the bar is on, opened where that thing's page lives — the same
	 *  landing the rail's *Go to the album* takes. The bar hands in its own key
	 *  and never decides where a page goes.
	 *
	 *  **The key is the bar's, not the hand's** (2026-12-03: *detached the
	 *  album/title is tappable and attached it isn't… fix that both should be
	 *  tappable*): while a screen takes the start the key is the room's session
	 *  (`album:<shelf key>` or `playlist:<id>`), so an album opens where an
	 *  album's page lives and a **list opens its own page** (§3.6) instead of a
	 *  press that lands nowhere. A film, or a record streamed alone, names no
	 *  key and its sleeve is not a press. */
	const bar_open = (key) => {
		const album = albums.find((a) => a.key === key);
		if (album) {
			reveal = null;
			go(open_album({ ...place, tab: "artists" }, album));
			return;
		}
		const list = $lists.lists.find((one) => `playlist:${one.id}` === key);
		if (list) show_list(list);
	};

	/** The page's one surface for a row's `⋯` (`Menu.svelte`). */
	const open_more = (subject, anchor) => (menu = { subject, anchor, step: "actions" });
	/** …and the album's `＋ Add to a list`, which opens the same surface on its
	 *  picker step (`§3.8`): one press, one question, no menu in between. */
	const open_picker = (subject) => (menu = { subject, anchor: null, step: "picker" });

	/** **The Playlists tab's `＋ New list`** (§7 C4): the field grows where the
	 *  press was, `Enter` makes the list (`lists.create`, one `Change` with an
	 *  empty `tracks`), `Escape` puts the field away. */
	async function open_naming() {
		naming = true;
		await tick();
		list_field?.focus();
	}
	async function make_list() {
		if (!list_name.trim()) return;
		const made = await lists.create(list_name);
		if (!made) return;
		list_name = "";
		naming = false;
		/* **land on the thing you just made** (§2.2 #17, §3.6): the create used to
		   leave the tab where it was, so the only answer to *make this* was a row
		   appearing. The press opens the new list's own page; the focus follows it
		   instead of falling to `<body>` with the field (audit row 14). */
		show_list(made);
		await tick();
		name_press?.focus();
	}
	function naming_esc(e) {
		if (e.key !== "Escape") return;
		e.stopPropagation();
		naming = false;
		list_name = "";
	}
	/** **Escape empties the root's search** (§2.2 #7's three ways back): a
	 *  keyboard's only road out of the matches used to be tabbing to the ✕. The
	 *  press is the field's own and goes no further — no surface under it closes. */
	function find_esc(e) {
		if (e.key !== "Escape" || !query) return;
		e.stopPropagation();
		query = "";
	}
	/** **A press away cancels an empty field** (§3.5): a hand that started
	 *  naming and left should not leave a form open behind it. A name already
	 *  typed is kept — leaving is not discarding. */
	function naming_away() {
		if (list_name.trim()) return;
		naming = false;
	}

	/** **A list's name, editable in place** (`docs/ui/rilti.md` §3.6): the page's
	 *  `⋯` → *Rename…* puts the header's h1 into a field with the caret in it;
	 *  `Enter` is one `Change` (`lists.rename`), and nothing is shown as saved
	 *  before the fold answers. Escape closes the field, and only the field. */
	async function open_list_rename(list) {
		list_renaming = true;
		list_edit = list.name;
		await tick();
		list_field?.focus();
		list_field?.select?.();
	}
	async function save_list_rename() {
		if (!list_edit.trim() || !open_list) return;
		const saved = await lists.rename(open_list, list_edit);
		if (!saved) return;
		list_renaming = false;
		list_edit = "";
		/* **the name the hand just saved is where it is** (§3.6, audit row 14):
		   the field is destroyed on submit, so the h1 takes the focus back. */
		await tick();
		name_press?.focus();
	}
	function list_rename_esc(e) {
		if (e.key !== "Escape") return;
		e.stopPropagation();
		list_renaming = false;
		list_edit = "";
	}

	/** **Delete a family list — the confirm and the honest sentence**
	 *  (`docs/ui/rilti.md` §4.4, §5.1). The question is asked first (a list is a
	 *  family's, not a thumb's), the write is the box's one tombstone
	 *  (`lists.js::forget`), and the undo — eight seconds — is a create at the
	 *  same id with a newer `at`, which is exactly the fold's own revive
	 *  (`playlist.rs`: *a tombstone is a change, not a wall*). */
	async function remove_list(list) {
		list_confirm = null;
		const gone = await lists.forget(list);
		if (!gone) {
			/* **a refused delete lands on its own retry** (§5.3, audit row 14): the
			   dialog took the focus away with it, and the refusal's *Try again* is
			   the one press it leaves behind. */
			await tick();
			lists_try?.focus();
			return;
		}
		if (list_open === list.id) {
			// **the list's page is gone under its own press** — the page falls back
			// to the tab and this entry rewrites to it at once: a *replace*, because
			// the level itself is gone, not a pop (there is nothing to go back to).
			shut_list();
			save_now();
		}
		clearTimeout(undo_timer);
		list_undo = list;
		undo_timer = setTimeout(() => (list_undo = null), 8000);
		/* **…and a saved one lands on *Undo*** (audit row 14): the delete's dialog
		   restored a press that no longer stands in the document. */
		await tick();
		undo_button?.focus();
	}
	async function put_list_back() {
		const list = list_undo;
		if (!list) return;
		list_undo = null;
		clearTimeout(undo_timer);
		await lists.save(change_of(list, now_s()));
	}

	/** **The places row** (`docs/ui/rilti.md` §3.0, §7 C14): the three places,
	 *  their marks, and the count each one holds — `Play` has none. The count is
	 *  the lens's `aria-label` (`Artists, 2 artists`), never a second text node
	 *  inside the button: the lane finds a lens by its word (`§9`). */
	$: places = [
		{ tab: "play", name: "Play", said: "Play", count: null },
		{
			tab: "artists",
			name: "Artists",
			/* **a count is a fact about what is held** — while the shelf is being
			   read it is not `0`, it is not known yet (§6's loading state), and the
			   drawn count and the spoken name are the same fact (audit row 19: a
			   visible `0` with `Artists` for a name is a number a screen reader
			   never hears) */
			count: loading ? null : artists.length,
			said: loading ? "Artists" : `Artists, ${artists_said(artists.length)}`,
		},
		{
			tab: "playlists",
			name: "Playlists",
			count: loading ? null : $lists.lists.length,
			said: loading ? "Playlists" : `Playlists, ${lists_said($lists.lists.length)}`,
		},
	];

	/** **An empty library says which nothing it is** (`docs/ui/rilti.md` §5.2,
	 *  §7 C15): no music at all is a door to kurji; rows with no album tag is a
	 *  fact about this slice, not a bug in the screen. */
	$: empty = albums.length
		? null
		: rows.length
			? {
					said: "Nothing tagged as an album yet. This box files music by its album tag; untagged files aren't shown here yet.",
					door: false,
				}
			: { said: "The library has no music in it yet.", door: true };

	/** The level's own shape while the shelf is read (`§5.3`, §6): the rail's
	 *  rows or the artists' card grid, drawn as three quiet plates. */
	$: plates = place.tab === "artists" ? "cards" : "rows";

	load();

	async function load() {
		loading = true;
		refused = "";
		try {
			const shelf = await load_shelf();
			albums = shelf.albums;
			rows = shelf.rows ?? [];
			complete = shelf.complete;
			said = shelf.said;
			await lists.load();
			load_history();
			refresh();
		} catch (e) {
			// A socket refusal arrives as a reason, a door's as a sentence:
			// both are words a person reads, never an object.
			refused = typeof e === "string" ? e : (e?.message ?? "The shelf didn't answer.");
		} finally {
			loading = false;
		}
	}

	/** Make a playlist from an album, then stand in the tab that holds it. */
	function keep(album) {
		lists.keep(album);
		// the tab, not the drill: the drill's place stays in the entry underneath
		// (`drill.js`'s history), so a Back comes back to the album's artist
		shut_list();
		go({ ...place, tab: "playlists" });
	}

	/** **Lately's read** — `GET /rilti/history` (`slepau/rilti/src/ends.rs::
	 *  history`), the asker's own plays, newest last. A refusal is no rows: the
	 *  strip is an aside, and a page that already has a rail (or its refusal)
	 *  must not grow a second complaint about an afternoon. */
	async function load_history() {
		try {
			const answer = await fetchJson("/rilti/history", { method: "GET", quiet: true }).then(
				(r) => r.json(),
			);
			plays = Array.isArray(answer?.plays) ? answer.plays : [];
		} catch {
			plays = [];
		}
	}

	/** **Ask what's next** (`docs/rilti.md` §3): the box ranks the shelf over the
	 * member's own history — never anyone else's — and the same history in the
	 * same hour answers the same pick, so a reload asks again rather than
	 * remembering. A refusal leaves no rail rather than a wrong one, and never
	 * stops the music.
	 *
	 * **One answer at a time, and only the newest one draws** (`asking`): a start
	 * and a departure can be milliseconds apart (press play on the rail's own
	 * lead), and the box answers two asks in whatever order the wire and the rank
	 * finish — the slower one used to land last and draw the rail from the
	 * history it asked *before* the press.
	 */
	let asking = 0
	async function refresh() {
		const mine = ++asking;
		if (!albums.length) {
			picks = [];
			quiet = false;
			ask_said = "";
			return;
		}
		try {
			const answer = await fetchJson("/rilti/suggest", {
				body: ask_of(albums, now_s(), {
					// **what is playing is the element's word, never the queue's**
					// (`docs/vidni.md` §7): a queue that stands on a track is not that
					// track playing — a fresh page with a restored queue used to tell
					// the ranker *it's on the bar* and brake the album it was not playing
					playing: $sound.playing ? $sound.id : "",
					ended: $last$?.id,
				}),
				quiet: true,
			}).then((r) => r.json());
			// **the newest ask is the one that draws** (`asking` above)
			if (mine !== asking) return;
			picks = picks_of(answer);
			cold = cold_of(answer);
			quiet = quiet_of(answer);
			ask_said = "";
		} catch {
			// **A refusal is not an empty library.** Saying nothing here drew a
			// rail-less Play tab that read as "there is nothing to suggest",
			// which is a claim about the member's library the box never made.
			picks = [];
			quiet = false;
			ask_said = "The box didn't answer with a pick.";
		}
	}

	/** **The ranker is asked again when the music moves** — when a queue is left
	 *  (the bar's ✕ or the last track running out) *and* when one starts, which
	 *  is the queue's own `key`: pressing play must take the album on the bar out
	 *  of the rail in the same breath, or the seed's `playing` brake never gets
	 *  to say *it's on now* (`docs/rilti.md` §3). `last$` is the store's word for
	 *  a departure, a fresh object each time; a track step inside one album
	 *  keeps both, and none of them is news. */
	$: if ($last$ !== ranked.last || $queue$?.key !== ranked.key) {
		ranked = { last: $last$, key: $queue$?.key };
		refresh();
		// a play fact lands when its track is left (`report.js`), so a departure
		// is also the moment *Lately* has something new to say
		load_history();
	}
</script>

<Notifications />
<!-- **Back and Forward are the drill's** (`Index.svelte`'s `on_pop`): a pop
     that wears this page's key adopts the entry's place; one that does not
     (the shell's launcher, its search, another island's) changes nothing. -->
<svelte:window on:popstate={on_pop} />
<Gate assert={user_assert_logged_in}>
	<!-- `#island` clips and does not scroll (`apps/talebox/shell.scss`), so this
	     is the island's own scroller — and the strip below the column is the one
	     thing that does not scroll with it. -->
	<main
		class="rilti"
		data-level={open_list
			? "list"
			: place.tab === "artists"
				? screen_level("artists", level, kind)
				: place.tab}
	>
		<div class="scroll" bind:this={scroller} on:scroll={on_scroll}>
			<!-- The notch discipline, paid once for everything below:
			     `.serration-pad` pays the top edge, and `--notch-inset` says how
			     far this centred column already stands from the viewport's left
			     edge — so the `.notch-clear` heading owes the corner only the
			     remainder and no screen hard-codes a number (`apps/auth`'s
			     `Index.svelte` and `.doc` do exactly this). -->
			<div class="page serration-pad">
				<!-- The heading block is the one line that hits the corner, so it starts
				     past it — the h1 *and* the quiet line under it, which ran through the
				     gear's teeth when only the h1 wore the class. A block, not a line: the
				     paragraph's first line is in the same band (`apps/tavla/Sidebar`,
				     `.sidebar-top`). -->
				<header class="notch-clear">
					<!-- The drill's way back: one level up, wearing the name of the
					     level it goes to (the artist's tag, or *Artists* from an
					     artist; *Playlists* from a list's page, §3.6). Inside the notch
					     block, so the chip is held off the gear exactly as the heading
					     and its lede are. It is drawn wherever a press up can land —
					     every level below a root (`drill.js::can_go_up`) — and nowhere
					     else. -->
					{#if can_go_up(place.tab, level, !!open_list)}
						<button
							class="back"
							on:click={up}
							title={`Back to ${up_word}`}
						>
							<svg viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"
								><path d={CHEVRON} /></svg
							>
							<span>{up_word}</span>
						</button>
					{/if}
					{#if face}
						<!-- **The page's face** (`docs/ui/rilti.md` §3.3, §3.4, §3.6; §11.6
						     T3): an album's sleeve beside its facts at 6.2em on a hand and 12em
						     at the desk, an artist's at 7.5em/8.5em, and a list's the album's
						     pose at the artist's desk size. It is the header's own child, so the
						     sleeve and the words share one grid instead of being two blocks a gap
						     apart (audit row 6). -->
						<div class="face" class:artist={face.artist} class:list={face.list}>
							<span class="portrait" class:on={face.lit}>
								<Cover src={face.cover} lit={face.lit} lazy={false} />
							</span>
							<div class="say">
								{#if open_list && list_renaming}
									<!-- **The name, editable in place** (§3.6): the h1 becomes a
									     field where it stood, `Enter` saves one `Change`, Escape
									     closes the field and only the field. -->
									<form
										class="name-it"
										on:submit|preventDefault={save_list_rename}
									>
										<input
											bind:this={list_field}
											bind:value={list_edit}
											on:keydown={list_rename_esc}
											type="text"
											aria-label={`Rename “${open_list.name}”`}
										/>
										<span class="hint">Enter to save it</span>
									</form>
								{:else if open_list}
									<!-- **The h1 is a rename press** (§3.6, §4.4): press the name and it
									     becomes the same field the page's `⋯` opens. A button inside the
									     heading keeps the heading's place in the outline and the lane's
									     `header h1` reading the same words. -->
									<h1>
										<button
											class="h1-press"
											bind:this={name_press}
											on:click={() => open_list_rename(open_list)}
											title={`Rename “${open_list.name}”`}
										>{title}</button
										>
									</h1>
								{:else}
									<h1>{title}</h1>
								{/if}
								<p>{blurb}</p>
							</div>
						</div>
					{:else}
						<div class="head">
							<h1>{title}</h1>
							<!-- **The tab's one create** (`docs/ui/rilti.md` §3.5, §7 C4; §11.6
							     T5): a 44px `＋ New list` pill on the h1's line at the header's
							     right (it was a 55px disc 1200px from its h1 at the desk); the
							     press grows the name field where it was rather than opening a dialog,
							     because naming one thing is one line. -->
							{#if place.tab === "playlists" && !naming}
								<button class="new" on:click={open_naming} aria-label="New list" title="New list">
									<svg viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"
										><path d={PLUS} /></svg
									>
									<span>New list</span>
								</button>
							{/if}
						</div>
						<!-- **The room's tool line** (`docs/ui/rilti.md` §12.16): under the
						     title band every header carries exactly one more line, and it is the
						     same band whatever the tab — the tab's sentence on Play and
						     Playlists, the library's search on the artist's root (the numbers
						     that line used to repeat are the kinds' own counts). It used to be a
						     missing line on the root (§11.6 T6) and a *second* band under the
						     places row wherever the search landed, so the three rooms' chrome
						     ended at three heights and their content started at three. One band,
						     one height, one start. The mark is the design's `SEARCH`, drawn — a
						     `⌕` is a glyph the reader's font owns. -->
						{#if place.tab === "artists" && level === "artists" && !loading && !refused}
							<div class="find">
								<svg
									class="lens-mark"
									viewBox="0 0 16 16"
									fill="none"
									stroke="currentColor"
									stroke-width="1.6"
									stroke-linecap="round"
									aria-hidden="true"><path d={SEARCH} /></svg
								>
								<input
									class="query"
									type="search"
									bind:value={query}
									placeholder="Find an album, an artist, a track"
									aria-label="Find an album, an artist, a track"
									on:keydown={find_esc}
									enterkeyhint="search"
									autocomplete="off"
								/>
								{#if query}
									<button
										class="clear"
										on:click={() => (query = "")}
										aria-label="Clear the search"
										title="Clear the search"
									>
										<svg viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"
											><path d={CROSS} /></svg
										>
									</button>
								{/if}
							</div>
						{:else}
							<p>{blurb}</p>
						{/if}
					{/if}
					{#if place.tab === "playlists" && naming}
						<form class="name-it" on:submit|preventDefault={make_list}>
							<input
								bind:this={list_field}
								bind:value={list_name}
								on:keydown={naming_esc}
								on:blur={naming_away}
								type="text"
								placeholder="Name this list"
								aria-label="Name this list"
							/>
							<span class="hint">Enter to make it</span>
						</form>
					{/if}
				</header>

				<!-- **The places row** (`docs/ui/rilti.md` §3.0, §7 C14, §12.16): the
				     house's top grammar without being a web nav — a mark, a word and a
				     count inside **one press**, the active one a plate instead of an
				     underline, and no full-width rule (the header keeps the one hairline).
				     A plate each is drawn even when it is not the active one, very faint,
				     because the room's three doors are three targets and a target that
				     only appears once you are standing on it is a target you cannot see
				     (the owner: *why's the tap area of the nav items just the text even tho
				     when they're selected it shows the actual div size of them?*). The
				     count is in the button and stays the lens's `aria-label` — the walk
				     reads a lens's word from `.word` (§9). -->
				<nav class="tabs" aria-label="Rilti">
					{#each places as one (one.tab)}
						<button
							class="lens"
							class:active={place.tab === one.tab}
							aria-label={one.said}
							on:click={() => on_tab(one.tab)}
						>
							<svg class="mark" viewBox="0 0 16 16" fill="currentColor" aria-hidden="true">
								{#if one.tab === "play"}
									<path d={PLAY} />
								{:else if one.tab === "artists"}
									<path d={DISC_OUT} /><path d={DISC_HOLE} />
								{:else}
									<path d={LIST} />
								{/if}
							</svg>
							<span class="word">{one.name}</span>
							{#if one.count !== null}
								<span class="count" aria-hidden="true">{one.count}</span>
							{/if}
						</button>
					{/each}
				</nav>

				<!-- **The kind switch is the room's level, and it stands under the
				     places row** (`docs/ui/rilti.md` §12.16): three counted words, not a
				     second tab strip — the active one bright at 700 with a 2px
				     `--selection` rule hugging its own width. §11.6 T6 put it on the h1's
				     line to save a band; the owner's word on that was *“these
				     artists/albums/tracks at the top is dumb, put it underneath of the
				     play/artists/playlists nav”* — a room's switch belongs with the rows it
				     switches. Its words are the root's h1 (`drill.js::kind_word`), and it
				     goes while a search asks its one question (§3.2b). -->
				{#if place.tab === "artists" && level === "artists" && !loading && !refused && !searching}
					<div class="kinds" role="group" aria-label="The library's kinds">
						{#each kinds as one (one.kind)}
							<button
								class="kind"
								class:active={kind === one.kind}
								aria-pressed={kind === one.kind}
								aria-label={`${one.word}, ${one.said(one.count)}`}
								on:click={() => go(into_kind(place, one.kind))}
							>
								<span class="word">{one.word}</span>
								<span class="n" aria-hidden="true">{one.count}</span>
							</button>
						{/each}
					</div>
				{/if}


				{#if refused}
					<!-- **A refusal is loud and has a door** (`docs/ui/rilti.md` §5.3, §7
					     C15): the screen's own words in `--tone-bad`, and one press that
					     asks again — never a grey line that reads like an empty shelf. -->
					<p class="said bad">
						{refused}
						<button class="try" on:click={load}>Try again</button>
					</p>
				{:else if loading}
					<!-- **Waiting has the level's shape** (§5.3, §6, §7 C15): the tab's
					     three plates, quiet, under the sentence it has always said. -->
					<p class="said">Reading the library…</p>
					<div class="plates" class:cards={plates === "cards"} aria-hidden="true">
						{#if plates === "cards"}
							<!-- §6's *4 plate boxes at the cards' places*: the desk's grid is four-up,
							     so the wait is that shape (audit row 13) -->
							<span></span><span></span><span></span><span></span>
						{:else}
							<span></span><span></span><span></span>
						{/if}
					</div>
				{:else if place.tab === "play"}
					{#if !complete}
						<!-- The rail is ranked over what this page could read; a partial
						     library is a fact about the picks, so it is said here. -->
						<p class="said">
							This isn't the whole library{said ? `: ${said}` : "."}
						</p>
					{/if}
					{#if ask_said}
						<p class="said bad">
							{ask_said}
							<button class="try" on:click={refresh}>Try again</button>
						</p>
					{/if}
					{#if empty}
						<p class="said">
							{empty.said}{#if empty.door}
								<a class="try" href={app_href("kurji", "/app")}>Open kurji</a>{/if}
						</p>
					{:else}
						<!-- **The Play board** (`docs/ui/rilti.md` §3.1, §7 C9/C10): the rail,
						     and at a desk the facts beside it — *Lately* and *Your lists*.
						     `refused` is the box's own silence: the tab says it above the board,
						     and the rail does not say *no pick* over it. -->
						<Play
							{picks}
							{quiet}
							refused={!!ask_said}
							lately={lately}
							lists={$lists.lists}
							{albums}
							{rows}
							on_picker={open_picker}
							on_album={on_go_album}
							on_open_list={show_list}
							on_playlists={() => on_tab("playlists")}
						/>
					{/if}
				{:else if place.tab === "artists"}
					{#if empty}
						<p class="said">
							{empty.said}{#if empty.door}
								<a class="try" href={app_href("kurji", "/app")}>Open kurji</a>{/if}
						</p>
					{:else}
						{#if level === "artists" && !complete}
							<p class="said">
								This isn't the whole library{said ? `: ${said}` : "."}
							</p>
						{/if}
						<Drill
							{level}
							{artists}
							{albums}
							{band}
							{opened}
							{kind}
							{query}
							{reveal}
							on_into_artist={on_artist}
							on_into_album={on_album}
							on_keep={keep}
							on_more={open_more}
							on_picker={open_picker}
							on_find={on_find}
							on_clear={() => (query = "")}
						/>
					{/if}
				{:else}
					{#if $lists.said}
						<!-- **A refusal is the thing that refused** (`docs/ui/rilti.md` §5.3):
						     a write's sentence names the write and its *Try again* re-posts the
						     body the box refused (`lists.js::retry`), never a re-read of the
						     fold dressed as a retry; a failed read says its reason and asks
						     again. -->
						<p class="said bad">
							{#if $lists.write}The box didn't take that — {$lists.said}.{:else}{$lists.said}.{/if}
							<button class="try" on:click={() => lists.retry()} bind:this={lists_try}>
								Try again
							</button>
						</p>
					{/if}
					{#if open_list}
						<!-- **A list's own page** (§3.6, §7 C11): its records, `▶ Play`,
						     `＋ Add tracks`, and the `⋯` that renames or deletes it. The page's
						     header above is the same block every page's is. -->
						<ListPage
							list={open_list}
							{albums}
							{rows}
							store={lists}
							on_rename={open_list_rename}
							on_delete={(list) => (list_confirm = list)}
							on_album={on_go_album}
						/>
					{:else}
						{#if list_undo}
							<!-- **The honest sentence after a delete** (§4.4, §5.1): eight
							     seconds of *Undo*, and the undo is a create at the same id with a
							     newer `at` — the fold's own revive, no special road. -->
							<p class="said undo">
								Deleted “{list_undo.name}”.
								<button class="try" on:click={put_list_back} bind:this={undo_button}>Undo</button>
							</p>
						{/if}
						{#if !$lists.lists.length && (!$lists.said || $lists.write)}
							<!-- **No lists yet — only when the fold answered** (`docs/ui/rilti.md`
							     §5.3): a refused read is drawn above, and drawing the empty family
							     under it would say the family has no lists when the box never said
							     anything. A refused *write* keeps the block: the family really is
							     empty, and this is where its one press is. The state owes the next
							     step, not a shrug — and the step is here as well as in the header,
							     because a sentence that names a door is a door. The words name the
							     press a hand finds (`Add to a list`) rather than quoting a menu's
							     mark (audit row 18). -->
							<p class="said">No lists yet.</p>
							<p class="said">
								Open an album and press Add to a list — or name one here and it's yours.
							</p>
							<button class="try" on:click={open_naming}>
								<svg viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"
									><path d={PLUS} /></svg
								>
								<span>New list</span>
							</button>
						{:else}
							<Lists
								store={lists}
								{albums}
								{rows}
								on_open={show_list}
								on_delete={(list) => (list_confirm = list)}
							/>
						{/if}
					{/if}
				{/if}
			</div>
		</div>

		<!-- **The row's `⋯` and its picker** (`Menu.svelte`, `docs/ui/rilti.md`
		     §3.7–§3.8) — one surface, drawn only while a press has it open. It is
		     mounted here because the rail and an album's list open the same one,
		     and the page owns the store the picker writes through. -->
		{#if menu}
			<Menu
				subject={menu.subject}
				anchor={menu.anchor}
				step={menu.step}
				store={lists}
				{rows}
				on_close={() => (menu = null)}
			/>
		{/if}

		<!-- **Delete a family list — the confirm** (`docs/ui/rilti.md` §4.4,
		     §5.1): the question and the two words that mean it. The house's
		     `Modal` is the top layer, so it is the same surface at both poses and
		     nothing can paint over it (`docs/ui/chrome.md` §The ladder). -->
		{#if list_confirm}
			<Modal
				label={`Delete “${list_confirm.name}”?`}
				on_close={() => (list_confirm = null)}
			>
				<div class="confirm">
					<p class="ask">Delete “{list_confirm.name}”?</p>
					<p class="why">It's a family list — everyone loses it.</p>
					<div class="picks">
						<button class="keep" on:click={() => (list_confirm = null)}>Keep it</button>
						<button class="delete" on:click={() => remove_list(list_confirm)}>Delete</button>
					</div>
				</div>
			</Modal>
		{/if}

		<!-- **The screens out there, in the corner** — the door the owner asked
		     for while the page is scrolling, or when nothing is playing here at
		     all. It reads the picker's own list and presses the page's one hold.

		     **And never over the player.** Two conditions, and they are the
		     owner's own two: the panel is up (a fixed pill over a list is a row
		     nobody can press, 2026-11-28, with the screenshot), or the bar is on
		     screen at all — *"when rilti doesn't have its player out"* (§7 C6).
		     While the bar is up it carries the same door (`Bar.svelte`'s
		     `.attach`): one press, one home — and that door exists for **every**
		     screen since the owner's 2026-12-03 word, so the corner no longer keeps
		     a press the bar cannot draw. -->
		{#if !player_open}
			<!-- **the corner's mark, and the bar's question lands here** (`@comps/
			     ScreenDoor`, the owner's 2026-12-03 word): the bar carries the same
			     door while it is on screen, so the corner's mark stands down then —
			     `ScreenDoor`'s own `quiet` — and the player being *open* is the one
			     reason to take it off the page (a fixed thing over a list is a thing
			     over a row nobody can press). The bar's press with more than one
			     screen calls `ask_screen` (`ScreenDoor`'s `ask`), which opens the list
			     here — one question, one list, whichever door a hand reached for. -->
			<!-- **The pill stands on the page, not on a bar that is not there** (§7
			     C6): it is drawn only while `on_air` is false, so the height it would
			     have cleared is zero — a remembered `bar_h` would float it over a list
			     the bar has already left. -->
			<ScreenDoor bar_h={on_air ? bar_h : 0} {hold} quiet={on_air} bind:this={corner} />
		{/if}

		<Bar
			bind:bar_h
			bind:open={player_open}
			bind:on_air
			bind:door
			{hold}
			on_door={ask_screen}
			on_open={bar_open}
		/>
	</main>
</Gate>

<style>
	/* The island's own scroller, and the strip: one column that scrolls over one
	   bar that does not (`apps/chunk/Index.svelte`'s `.main` is the precedent). */
	.rilti {
		position: absolute;
		inset: 0;
		display: flex;
		flex-direction: column;
	}
	.scroll {
		flex: 1;
		min-height: 0;
		overflow-y: auto;
		overscroll-behavior: contain;
	}

	/* The column. Its top is `.serration-pad`'s (the notch discipline), its
	   `--notch-inset` is what a `.notch-clear` line below owes the rest of, and
	   `--measure` is the column's own width — the bar's `.strip` keeps the same
	   68em (`Bar.svelte`) so its facts sit under the column they belong to,
	   while its hairline still runs the screen's whole width. The strip is not
	   inside this box, so the number is said in both places. */
	.page {
		--measure: 68em;
		--pad: 1.15em;
		--serration-gap: 0.9em;
		--notch-inset: calc(max(0px, (100vw - var(--measure)) / 2) + var(--pad));
		display: flex;
		flex-direction: column;
		gap: 1.15em;
		max-width: var(--measure);
		margin: 0 auto;
		padding-inline: var(--pad);
		padding-bottom: 1.8em;
	}
	/* The one line above the tabs. Its left margin is `.notch-clear`'s (the
	   notch discipline), and `margin-block` is here only so the block's own air
	   does not quietly take that indent away. **Its bottom is the page's one
	   hairline** (`docs/ui/rilti.md` §3.0, §7 C14): the places row below it draws
	   no full-width rule of its own, so the header keeps the one the house has
	   always had under the lede. */
	header {
		display: grid;
		gap: 0.3em;
		padding-bottom: 0.7em;
		border-bottom: 1px solid var(--border);
	}
	/* **The header is two bands, and they are the same two on every room**
	   (`docs/ui/rilti.md` §12.16): the title band and the tool line under it.
	   Both are 2.6rem — the house's 44px press, which is the tallest thing that
	   can stand on either (the kinds' words, the `＋ New list` pill, the search
	   field) — so the hairline lands at one height whatever the tab and the
	   content below starts at one. Before this, *Play*'s header was a title and
	   a sentence, *Playlists*' a title with a 44px pill, and *Artists*' a title
	   with the kinds and no sentence at all: three heights, three starts, and a
	   field in a band of its own under the places row on top of that. */
	.head,
	header > p,
	header > .find {
		min-height: 2.6rem;
	}
	header > p {
		display: grid;
		align-content: center;
	}
	/* the h1 and the header's right-hand furniture share a line: the Playlists
	   tab's `＋ New list` pill takes the column's right edge with `margin-left:
	   auto`. The artist's root used to share this line with its kind switch; the
	   switch is the room's level and lives under the places row now (§12.16). */
	.head {
		display: flex;
		align-items: center;
		flex-wrap: wrap;
		gap: 0.9em;
	}
	header h1 {
		margin-block: 0;
		font-size: 1.9em;
		line-height: 1.1;
		letter-spacing: -0.01em;
	}
	/* **The h1 that is a press** (§3.6, §4.4): a list's name is editable in
	   place, so the heading's words are a button that opens the rename field —
	   reset to the heading's own type so it reads as a name and not as a
	   control, and the focus ring is the house's. */
	.h1-press {
		padding: 0;
		border: 0;
		background: none;
		color: inherit;
		font: inherit;
		letter-spacing: inherit;
		line-height: inherit;
		text-align: left;
		cursor: text;
	}
	.h1-press:hover {
		color: var(--text-bright);
	}
	.h1-press:focus-visible {
		outline: 2px solid var(--focus);
		outline-offset: 3px;
	}
	header p {
		margin: 0;
		max-width: 40em;
		color: var(--text-muted);
		font-size: 0.95em;
		/* **the facts' line balances when it must wrap** (`docs/ui/rilti.md` §11.6
		   T3): beside a 6.2em sleeve on a hand the line is ~4px too wide, and an
		   unbalanced wrap leaves `<1` / `min` — the two lines are made even instead
		   (a one-line fact is untouched; a browser without `balance` keeps today's
		   wrap). */
		text-wrap: balance;
	}
	/* **The desk's album page: the verbs join the facts' line** (`docs/ui/rilti.md`
	   §11.6 T8). `Tracks.svelte`'s verbs are drawn under the header — and under
	   the places row at the hand, which is T3's order and stays — so at the desk
	   this page becomes a one-column grid and the verbs' block shares the
	   header's row, bottom-aligned at the column's right end. One line of the
	   header (its own `padding-bottom` off the hairline) holds both the facts and
	   the two pills; the records start a header and a places row below the top,
	   never a verbs band too. DOM order, the hooks (`.songs > li`, `.song`,
	   `.no`, `.title`, `.time`) and the tab strip are untouched. */
	@media (min-width: 42rem) {
		.rilti[data-level="tracks"] .page {
			display: grid;
			grid-template-columns: minmax(0, 1fr);
		}
		.rilti[data-level="tracks"] .page > header {
			grid-row: 1;
			grid-column: 1;
		}
		.rilti[data-level="tracks"] .page > :global(.album) {
			grid-row: 1;
			grid-column: 1;
			align-self: end;
			justify-self: end;
			/* the header's own `padding-bottom`: the facts' line stands inside it,
			   so the verbs' baseline meets the facts' instead of the hairline */
			margin-bottom: 0.7em;
		}
	}
	/* **The page's face** (`docs/ui/rilti.md` §3.3, §3.4, audit rows 6 and 17;
	   §11.6 T3): the sleeve and the words are one grid, not two blocks a
	   page-gap apart. On a hand the sleeve stands *beside* the h1 and its facts
	   at 6.2em (105.4px) — it was a centred 161px band under them and 193 of the
	   album page's first 493.5px — and a list's page wears the same pose; an
	   artist's is 7.5em beside its name. At the desk the album's is 12em beside
	   them and the artist's 8.5em. The portrait is `Cover.svelte`'s own box, so
	   its lit state is the same HEARD mark every sleeve wears; the ring is the
	   cards' `li.on` ring, drawn around this sleeve too. */
	.face {
		display: grid;
		grid-template-columns: 6.2em minmax(0, 1fr);
		grid-template-areas: "portrait say";
		gap: 0.9em;
		align-items: center;
	}
	.face.artist {
		grid-template-columns: 7.5em minmax(0, 1fr);
		grid-template-areas: "portrait say";
		align-items: center;
	}
	.say {
		grid-area: say;
		min-width: 0;
	}
	.portrait {
		grid-area: portrait;
		justify-self: start;
		width: 6.2em;
	}
	.face.artist .portrait {
		width: 7.5em;
	}
	.portrait.on :global(.cover) {
		box-shadow:
			inset 0 0 0 1px var(--serration),
			0 0 0 2px color-mix(in srgb, var(--serration) 40%, transparent),
			0 10px 20px -14px oklch(0 0 0 / 0.5);
	}
	@media (min-width: 42rem) {
		.face {
			grid-template-columns: 12em minmax(0, 1fr);
			grid-template-areas: "portrait say";
			align-items: end;
		}
		.face.artist {
			grid-template-columns: 8.5em minmax(0, 1fr);
			align-items: center;
		}
		.face.list {
			grid-template-columns: 8.5em minmax(0, 1fr);
			align-items: end;
		}
		.face.list .portrait {
			width: 8.5em;
		}
		.portrait {
			width: 12em;
		}
		.face.artist .portrait {
			width: 8.5em;
		}
	}
	/* **The tab's one create is a labelled pill** (`docs/ui/rilti.md` §11.6 T5):
	   a 44px `＋ New list` (9.5em × 44) on the h1's line at the header's right
	   — it was a 55px disc standing 1200px from the h1 it belongs to at the
	   desk. The visible words are the press's; `aria-label` stays *New list*. */
	.new {
		display: inline-flex;
		align-items: center;
		justify-content: center;
		gap: 0.4em;
		flex: none;
		margin-left: auto;
		box-sizing: border-box;
		/* the design's 9.5em is the root's (180.5px at the desk), so the type
		   size lives on the word and not on the press */
		min-width: 9.5em;
		min-height: 2.6rem;
		padding: 0.35em 0.9em;
		border: 1px solid var(--border);
		border-radius: 999px;
		background: var(--background-alt);
		color: var(--text-main);
		font: inherit;
		line-height: 1;
		cursor: pointer;
	}
	.new span {
		font-size: 0.95em;
		font-weight: 600;
	}
	.new svg {
		width: 0.95em;
		height: 0.95em;
	}
	.new:hover {
		color: var(--text-bright);
		background: color-mix(in srgb, var(--text-muted) 18%, var(--background-alt));
	}
	.new:active {
		background: color-mix(in srgb, var(--text-muted) 26%, var(--background-alt));
		transform: scale(0.97);
	}
	/* …and the field it grows: a `--background-alt` row, 44px, the caret in it,
	   `Enter` creates (`§3.5`). */
	.name-it {
		display: flex;
		align-items: center;
		gap: 0.5em;
		box-sizing: border-box;
		min-height: 2.6rem;
		margin-top: 0.2em;
		padding: 0.2em 0.6em;
		border-radius: 8px;
		background: var(--background-alt);
		box-shadow: inset 0 0 0 1px var(--border);
	}
	.name-it input {
		flex: 1;
		min-width: 0;
		padding: 0.35em 0.2em;
		border: 0;
		background: none;
		color: var(--text-bright);
		font: inherit;
	}
	.name-it input:focus {
		outline: none;
	}
	.name-it input::placeholder {
		color: var(--text-muted);
	}
	.hint {
		flex: none;
		color: var(--text-muted);
		font-size: 0.72em;
	}
	/* **The drill's way up**: a quiet chip above the heading, wearing the name
	   of the level it goes back to. It sits *inside* the `.notch-clear` block,
	   so the chevron starts where the h1 does and neither owes the gear a
	   number of its own; the chevron is drawn (`@comps/marks.js`) like every
	   other mark here, because `‹` is a glyph the reader's font owns. */
	.back {
		justify-self: start;
		justify-content: center;
		display: inline-flex;
		align-items: center;
		gap: 0.25em;
		/* **the thumb floor** (`docs/ui/rilti.md` §6, §7 C16): the chip is the
		   quiet control a thumb must find on every level below a root, and 3em
		   of its own type is the design's floor. The type is 0.9em so that floor
		   really clears the 44px it means at a hand's 17px root — 3 × 0.9 × 17 =
		   45.9px, where the old 0.86em left the one control at 43.86 — and
		   **5.5em across** is the floor too (the places row's own, §3.0): even a
		   one-letter artist's chip is a target and not a sliver. */
		box-sizing: border-box;
		min-height: 3em;
		min-width: 5.5em;
		margin-top: -0.15em;
		padding: 0.2em 0.7em 0.2em 0.35em;
		border: 0;
		border-radius: 999px;
		background: none;
		color: var(--text-muted);
		font: inherit;
		font-size: 0.9em;
		line-height: 1;
		cursor: pointer;
		transition:
			color 0.12s ease,
			background 0.12s ease;
	}
	.back svg {
		width: 0.85em;
		height: 0.85em;
	}
	.back:hover {
		color: var(--text-bright);
		background: color-mix(in srgb, var(--text-muted) 12%, transparent);
	}
	.back:active {
		transform: scale(0.97);
	}

	.said {
		margin: 0;
		color: var(--text-muted);
	}
	.said.bad {
		color: var(--tone-bad, var(--text-main));
	}
	/* **The undo line after a delete** (§4.4, §5.1): a sentence and the one press
	   that takes it back, in the page's reading ink — the same row a refusal
	   uses, without the alarm. */
	.said.undo {
		display: flex;
		align-items: center;
		gap: 0.5em;
		flex-wrap: wrap;
		color: var(--text-main);
	}
	/* **The delete's confirm** (§5.1): the question, the sentence that says what
	   it costs, and the two words that mean it — never `Yes`/`No`. */
	.confirm {
		display: flex;
		flex-direction: column;
		gap: 0.6em;
		min-width: 16em;
	}
	.confirm .ask {
		margin: 0;
		color: var(--text-bright);
		font-size: 1.02em;
		font-weight: 600;
	}
	.confirm .why {
		margin: 0;
		color: var(--text-muted);
		font-size: 0.92em;
		line-height: 1.4;
	}
	.confirm .picks {
		display: flex;
		justify-content: flex-end;
		gap: 0.6em;
		margin-top: 0.4em;
	}
	.confirm .picks button {
		box-sizing: border-box;
		min-height: 2.6rem;
		padding: 0.45em 1.1em;
		border: 1px solid transparent;
		border-radius: 999px;
		font: inherit;
		font-size: 0.95em;
		cursor: pointer;
	}
	.confirm .keep {
		background: color-mix(in srgb, var(--text-muted) 10%, transparent);
		color: var(--text-main);
	}
	.confirm .keep:hover {
		background: color-mix(in srgb, var(--text-muted) 18%, transparent);
		color: var(--text-bright);
	}
	.confirm .delete {
		background: color-mix(in srgb, var(--tone-bad, var(--text-main)) 14%, transparent);
		color: var(--tone-bad, var(--text-main));
		font-weight: 600;
	}
	.confirm .delete:hover {
		background: color-mix(in srgb, var(--tone-bad, var(--text-main)) 24%, transparent);
	}
	/* The page's one pill — a refusal's *Try again*. (The album card's ＋ is the
	   same object, and its rule is `Drill.svelte`'s: two components, two rules,
	   because a shared global `.try`/`.keep` would be a name any island could
	   mean.) */
	.try {
		display: inline-flex;
		align-items: center;
		gap: 0.35em;
		box-sizing: border-box;
		min-height: 2.6rem;
		padding: 0.35em 0.7em;
		border: 1px solid transparent;
		border-radius: 999px;
		background: color-mix(in srgb, var(--text-muted) 10%, transparent);
		color: var(--text-muted);
		font: inherit;
		font-size: 0.82em;
		line-height: 1;
		text-decoration: none;
		cursor: pointer;
	}
	.try:hover {
		color: var(--text-bright);
		background: color-mix(in srgb, var(--text-muted) 18%, transparent);
	}
	/* an svg in a pill is a mark, not the UA's 300×150 box */
	.try svg {
		flex: none;
		width: 0.95em;
		height: 0.95em;
	}
	.try:active {
		transform: scale(0.97);
	}

	/* **The places row** (`docs/ui/rilti.md` §3.0, §7 C14, §12.16): one plate per
	   place — mark, word and count — the active one `--background-alt` under a
	   1px inset ring at radius 8px instead of an underline, and **no full-width
	   rule**: the header block keeps the one hairline (`header` above).

	   **The plate is the box, not the button** (§12.16; §11.6 T2 was the third
	   patch on this seam). The count has to stay a *sibling* of the button — §9
	   finds a lens by its own word, and a count inside the button would make its
	   `textContent` “Artists2” and the walk would find no place at all — and
	   drawing the plate on the button while the count hung at an absolute
	   `bottom` measured the two separately: the plate's edge ran through the
	   number on one room and held it on another. So the plate is `.lens-box`: a
	   **row** of the press and the count, where the count cannot leave the plate
	   and every plate is one row high whether or not a place has a count (*Play*
	   has none). One row is also the owner's call on the shape — *“make those
	   nav items just icon text horizontal instead of this vertical madness”*: a
	   plate that stacks mark, word and number is three rows of a 44px press, a
	   plate that runs them in a line is one.

	   **The press is the plate.** There is no wrapper left: the visible box is
	   the button, so its target is its size and a hover can light the whole of
	   it (*“why's the tap area of the nav items just the text even tho when
	   they're selected it shows the actual div size of them? make each show as
	   their size (some very faint background with corner radius) and highlight
	   when hovered”*). Every plate is drawn, faint, and the active one is the
	   solid one. The count rides inside the button and the walk reads a lens's
	   word from `.word` (§9), so the number is out of every lookup's way. */
	.tabs {
		display: flex;
		align-items: stretch;
		gap: 0.4em;
	}
	.lens {
		/* **mark, word and count side by side** (§12.16) */
		display: flex;
		align-items: center;
		justify-content: center;
		gap: 0.45em;
		box-sizing: border-box;
		/* **a hand's three plates share the row** (§3.0's drawing): at 390 they
		   fill the column; at a desk they are content-sized, because a 1248px
		   row of three stretched plates is a web nav again. */
		flex: 1 1 0;
		min-width: 0;
		/* the house's smallest press */
		min-height: 2.6rem;
		padding: 0.25em 0.7em;
		border: 0;
		border-radius: 8px;
		/* the drawn-but-not-active plate: the room's doors are visible targets */
		background: color-mix(in srgb, var(--text-muted) 7%, transparent);
		box-shadow: inset 0 0 0 1px transparent;
		color: var(--text-muted);
		font: inherit;
		line-height: 1.05;
		white-space: nowrap;
		cursor: pointer;
		transition:
			background 0.12s ease,
			color 0.12s ease;
	}
	@media (min-width: 42rem) {
		.lens {
			flex: none;
			min-width: 5.5em;
		}
	}
	.lens .mark {
		flex: none;
		width: 1.05em;
		height: 1.05em;
	}
	.lens .word {
		font-size: 0.82em;
		font-weight: 600;
	}
	.lens:hover {
		background: color-mix(in srgb, var(--text-muted) 14%, transparent);
		color: var(--text-bright);
	}
	.lens:active {
		background: color-mix(in srgb, var(--text-muted) 22%, transparent);
	}
	.lens.active {
		background: var(--background-alt);
		box-shadow: inset 0 0 0 1px var(--border);
		color: var(--text-bright);
	}
	.lens.active .word {
		font-weight: 700;
	}
	.lens.active .mark {
		color: var(--serration);
	}
	/* the count: a fact at the end of the plate's one line, at the word's scale */
	.lens .count {
		color: var(--text-muted);
		font-size: 0.72em;
		font-variant-numeric: tabular-nums;
		line-height: 1;
		pointer-events: none;
	}
	.lens.active .count {
		color: color-mix(in srgb, var(--text-main) 80%, transparent);
	}

	/* **The library's search field** (`docs/ui/rilti.md` §3.2b, §7 C13): a
	   44px pill under the places row — `--background-alt`, a hairline ring,
	   radius 999, the mark and the clear press inside it. At the desk it caps at
	   the drawing's 20em and stands at the column's right, where the masthead
	   puts it. */
	.find {
		display: flex;
		align-items: center;
		gap: 0.55em;
		box-sizing: border-box;
		width: 100%;
		min-height: 2.6rem;
		padding: 0 0.55em 0 0.75em;
		border-radius: 999px;
		background: var(--background-alt);
		box-shadow: inset 0 0 0 1px var(--border);
	}
	@media (min-width: 40rem) {
		.find {
			max-width: 20em;
			justify-self: end;
		}
	}
	.find .lens-mark {
		flex: none;
		width: 1em;
		height: 1em;
		color: var(--text-muted);
	}
	.find .query {
		flex: 1;
		min-width: 0;
		padding: 0.45em 0;
		border: 0;
		background: none;
		color: var(--text-bright);
		font: inherit;
	}
	.find .query:focus {
		outline: none;
	}
	.find .query::placeholder {
		color: var(--text-muted);
	}
	/* the UA's own clear cross is a glyph in the reader's font (and a second
	   press beside the one this page draws) */
	.find .query::-webkit-search-cancel-button {
		display: none;
	}
	.clear {
		display: grid;
		place-items: center;
		flex: none;
		width: 2.6rem;
		height: 2.6rem;
		margin-right: -0.25em;
		padding: 0;
		border: 0;
		border-radius: 999px;
		background: none;
		color: var(--text-muted);
		cursor: pointer;
	}
	.clear svg {
		width: 0.85em;
		height: 0.85em;
	}
	.clear:hover {
		color: var(--text-bright);
		background: color-mix(in srgb, var(--text-muted) 14%, transparent);
	}
	.clear:active {
		background: color-mix(in srgb, var(--text-muted) 22%, transparent);
	}

	/* **The kind switch** (§3.2, §7 C13, §12.16): three counted words **centred**
	   under the places row, drawn as the nav's own grammar at a smaller scale —
	   a pressed plate for the active one (`--background-alt`, a 1px inset ring,
	   radius 8px) instead of an underline, because a rule under a word is
	   something the eye has to find while a plate is the row's own language. The
	   row is 2.1rem against the nav's 2.6rem, the words 0.75em against its
	   0.82em: the switch is the level's row, the nav is the room's. */
	.kinds {
		display: flex;
		align-items: center;
		justify-content: center;
		flex-wrap: wrap;
		gap: 0.4em;
		min-width: 0;
	}
	.kind {
		display: inline-flex;
		align-items: center;
		justify-content: center;
		gap: 0.45em;
		box-sizing: border-box;
		min-height: 2.1rem;
		padding: 0.2em 0.7em;
		border: 0;
		border-radius: 8px;
		/* drawn, faint, like the places row: the switch's words are targets too */
		background: color-mix(in srgb, var(--text-muted) 7%, transparent);
		box-shadow: inset 0 0 0 1px transparent;
		color: var(--text-muted);
		font: inherit;
		line-height: 1;
		white-space: nowrap;
		cursor: pointer;
		transition:
			color 0.12s ease,
			background 0.12s ease;
	}
	.kind .word {
		font-size: 0.75em;
		font-weight: 600;
	}
	.kind .n {
		font-size: 0.68em;
		font-variant-numeric: tabular-nums;
	}
	.kind:hover {
		background: color-mix(in srgb, var(--text-muted) 14%, transparent);
		color: var(--text-bright);
	}
	.kind:active {
		background: color-mix(in srgb, var(--text-muted) 22%, transparent);
	}
	.kind.active {
		background: var(--background-alt);
		box-shadow: inset 0 0 0 1px var(--border);
		color: var(--text-bright);
	}
	.kind.active .word {
		font-weight: 700;
	}
	.kind.active .n {
		color: color-mix(in srgb, var(--text-main) 80%, transparent);
	}

	/* **Waiting has the level's shape** (§5.3, §6, §7 C15): three quiet plates at
	   the row's or the card's own boxes. No colour and no motion — a wait is not
	   an event, and the sentence above already says what it is. */
	.plates {
		display: flex;
		flex-direction: column;
		gap: 0.5em;
		max-width: 52em;
	}
	.plates span {
		display: block;
		height: 3.2em;
		border-radius: 10px;
		background: var(--background-alt);
		box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--border) 70%, transparent);
	}
	.plates.cards {
		display: grid;
		/* **the level's own count** (§6: *4 plate boxes at the cards' places* at
		   the artist's root; audit row 13): two-up on a hand at 390 (the same
		   two cards the grid draws), four-up at a desk where the shelf is
		   four-up, so the wait has the shape of what is coming. */
		grid-template-columns: repeat(2, minmax(0, 1fr));
		gap: 1.2em 0.9em;
	}
	@media (min-width: 42rem) {
		.plates.cards {
			grid-template-columns: repeat(3, minmax(0, 1fr));
		}
	}
	@media (min-width: 64rem) {
		.plates.cards {
			grid-template-columns: repeat(4, minmax(0, 1fr));
		}
	}
	.plates.cards span {
		height: auto;
		aspect-ratio: 1;
		border-radius: 10px;
	}
</style>
