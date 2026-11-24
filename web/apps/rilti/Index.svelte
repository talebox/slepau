<script>
	/**
	 * Rilti's root — the shelf, the playing, what's next and the playlists
	 * (`docs/rilti.md`, slices 1–4).
	 *
	 * **Tabs: Play, Artists, Playlists.** The Play screen is the box's
	 * arithmetic over the member's own history (`POST /rilti/suggest`,
	 * `rank.rs`): the top few albums with the one line each was offered for,
	 * one tap to play one through the queue. The first pick is not stored —
	 * the same history in the same hour folds to the same pick, which is why
	 * a reload shows it again.
	 *
	 * **The Artists tab is a drill, not a shelf** (the owner, 2026-11-22:
	 * *"wouldn't it be useful instead of albums to show grouping by artist THEN
	 * once an artist is selected all their albums, then once an album is
	 * selected all its songs"*). Three levels, one surface:
	 *
	 *     Artists ›  one artist's albums  ›  one album's tracks
	 *
	 * The root lists the `artist` tags the shelf's albums agree on, each with
	 * its album count and a cover borrowed from one of its own albums; a tap
	 * draws that artist's albums, in album-title order, as the same sleeve
	 * cards slice 1 drew; a tap on a card opens the album's **track list** —
	 * numbered, in the shelf's filename order, with the length kurji measured.
	 * The heading says which of the three you are standing in, and a back chip
	 * goes up one. The fold is `browse.js` (pure, `browse.test.js`), and where a
	 * person is standing is the island's own — two phones cannot disagree about
	 * it because nobody is told.
	 *
	 * **An album plays from its tile; a track plays from its row.** The card's
	 * ▶ loads the album into the queue as the album and starts it — the owner's
	 * *"quickly put it AS the playlist and play it"* — while the sleeve itself
	 * opens the track list. A tap on track *n* opens the same album at *n*
	 * (`@stores/queue`'s `begin_at`), so the bar says `3 of 9` and the rest of
	 * the album follows; the row that is playing is the one the bar is on.
	 *
	 * **The shelf is grouped by the box** (`POST /rilti/shelf`), so this draws
	 * what it is handed and never folds an album itself — two phones cannot
	 * group the library differently. The queue is this device's (`@stores/queue`,
	 * the shell's store, so it outlives the island and keeps playing while you
	 * are elsewhere) and the element is the shell's (`@stores/sound`), so the
	 * sound survives a route change. Every track start is reported to the box as
	 * one fact (`report.js`, `POST /rilti/played`), posted from the queue's own
	 * store — a track heard out in chunk is recorded exactly like one heard here.
	 *
	 * **A playlist is a fact** (slice 4, `post /rilti/playlist`): one shape for
	 * create, rename, reorder and delete, folded by the box LWW by
	 * `(counter, author, op_id)` — exactly one reorder survives, no conflict
	 * copies. The tab draws the fold (`GET /rilti/playlists`), resolves its
	 * stored ids against the rows kurji still lists (`playlists.js`), and
	 * plays one through slice 1's queue. Reorder is a pair of arrows,
	 * deliberately not drag and drop.
	 *
	 * **Three tabs, three shapes** — the house's own grammar, read off
	 * `apps/kurji` and `apps/chunk`: the Play tab is a *rail* (one row per
	 * offer, its sleeve, and the ranker's sentence under it), the Artists tab is
	 * a *drill* (sleeves down to a numbered track list), and the Playlists tab
	 * is a *list of rows* (a list's name, then its tracks, each moveable in
	 * place). One strip at the bottom is the room's only player, at both sizes.
	 *
	 * Deliberately absent (`docs/rilti.md` §"The slices"): a history screen,
	 * download, search, tag editing, a liked button, a second player, music with
	 * no album tag, and playlists on more than one screen.
	 */
	import { onDestroy } from "svelte";
	import Gate from "@comps/Gate.svelte";
	import Notifications from "@comps/Notifications.svelte";
	import { user_assert_logged_in, user_claims } from "@stores/user";
	import { sound, stop as sound_stop, toggle } from "@stores/sound";
	/** **A record's own name** (`@stores/facts`): a caller's word for a sound can be
	 *  its record's *id* (a note's fallback anchor, a chat's uploader word), and an
	 *  id is never a name (`@comps/SoundPill` asks the same door the same way). */
	import { as_named, facts_of } from "@stores/facts";
	/** **The screen a hand is following** (`docs/vidni.md` §7.2): while a cast
	 *  stands, this bar is the *screen's* bar — its item, its place and its clock —
	 *  and the transport presses write intents at it rather than moving the
	 *  hand's own element. */
	import {
		attach,
		cast as cast_at,
		claim,
		detach,
		present_step,
		present_toggle,
		remote$,
		screens$,
	} from "@stores/screens";
	import { attached$ } from "@stores/queue";
	import { active_of, attach_row, clock_of } from "../talebox/cue.js";
	import { exclusive_of } from "../talebox/stage.js";
	/** **The queue is the shell's, not this island's** (`@stores/queue`): a track
	 *  that plays out advances it with any island on screen, and coming back
	 *  reads the queue that is *playing* rather than a fresh one. This screen
	 *  says what is loaded in it and hands it the hand's taps. */
	import {
		begin,
		begin_at,
		finished,
		last$,
		next,
		place_of,
		previous,
		queue$,
		step,
		stop,
		track_of,
	} from "@stores/queue";
	import { POSTER_Q, VIDEO_POSTER_Q, duration_pretty, time_readout } from "@utils/media";
	import { media_url } from "@utils/origin";
	import { fetchJson } from "@utils/network";
	import { load_shelf } from "./shelf.js";
	import { ask_of, now_s, picks_of } from "./suggest.js";
	import {
		album_of as shelf_album_of,
		albums_said,
		artist_name,
		artist_of,
		artists_of,
		tracks_of,
	} from "./browse.js";
	import {
		album_of,
		change_of,
		deleted_of,
		lists_of,
		moved,
		playlist_of,
		resolved,
		without,
	} from "./playlists.js";

	/** Which of the three screens is on. Play first: §5's first screen. */
	let tab = "play";
	let albums = [];
	let picks = [];
	let rows = [];
	let lists = [];
	let loading = true;
	let complete = true;
	let said = "";
	let refused = "";
	let lists_said = "";
	/** The departure the rail was last asked about (the store's `last$` object,
	 *  so the same stop never asks twice and a mount that finds one asks once). */
	let ranked = $last$;
	/** **Where the drill is standing**: the artist tag tapped (`""` is the
	 *  blank bucket, `null` is the root) and the album key opened below it. Two
	 *  words of the island's own — none of this is a fact, and no box is told
	 *  where anybody is looking. */
	let artist = null;
	let album_key = null;

	/** **The shelf by artist, folded here** (`browse.js`): the box said what an
	 *  album is; these say how a person walks it — the artists in tag order, the
	 *  one that is open, and the album below it. A tag or a key the reloaded
	 *  shelf no longer names falls back a level rather than drawing a stale
	 *  row. */
	$: artists = artists_of(albums);
	$: band = artist_of(albums, artist);
	$: opened = shelf_album_of(albums, album_key);
	$: level = opened ? "tracks" : band ? "albums" : "artists";

	/** One level up: an album back to its artist's albums, an artist back to
	 *  the root. */
	function up() {
		if (level === "tracks") album_key = null;
		else artist = null;
	}

	/** …and the word that chip wears: the level it goes back to. */
	$: up_word = level === "tracks" ? (band?.name ?? artist_name(opened?.artist)) : "Artists";

	/** **A tap on the tab is a tap on its first level** — the tab is the
	 *  screen's, so asking for it again asks for the artists. */
	function to_tab(name) {
		tab = name;
		artist = null;
		album_key = null;
	}

	/** A tap on an artist opens their albums; a tap on an album opens its
	 *  tracks. Neither plays anything — the ▶ on the sleeve and the row's own
	 *  tap do that, so browsing never starts a sound by surprise. */
	function into_artist(entry) {
		artist = entry.artist;
		album_key = null;
	}
	const into_album = (album) => (album_key = album.key);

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
			await load_lists();
			refresh();
		} catch (e) {
			// A socket refusal arrives as a reason, a door's as a sentence:
			// both are words a person reads, never an object.
			refused = typeof e === "string" ? e : (e?.message ?? "The shelf didn't answer.");
		} finally {
			loading = false;
		}
	}

	/** **The family's playlists, folded by the box** (`GET /rilti/playlists`):
	 *  one winner per list, newest first. The tab draws this order and never
	 *  guesses one locally. */
	async function load_lists() {
		try {
			const answer = await fetchJson("/rilti/playlists", {
				method: "GET",
				quiet: true,
			}).then((r) => r.json());
			lists = lists_of(answer);
			lists_said = "";
		} catch (e) {
			lists = [];
			lists_said = typeof e === "string" ? e : (e?.message ?? "The playlists didn't answer.");
		}
	}

	/** One playlist change, then the fold again: the box is the truth, and a
	 *  local reorder is never presented as saved before it is. */
	async function save(body) {
		try {
			await fetchJson("/rilti/playlist", { body });
			lists_said = "";
			await load_lists();
			refresh();
		} catch (e) {
			lists_said = typeof e === "string" ? e : (e?.message ?? "The playlist didn't save.");
		}
	}

	/** Make a playlist from an album: its tracks, in the album's own order. */
	function keep(album) {
		const at = now_s();
		const token =
			globalThis.crypto?.randomUUID?.() ??
			`${at}-${Math.random().toString(36).slice(2)}`;
		save(playlist_of(album, { owner: user_claims.user || "member", at, token }));
		tab = "playlists";
	}

	/** Move one track up or down: a new whole list at a new version. */
	const move = (list, at, by) =>
		save(change_of(list, now_s(), { tracks: moved(list.tracks, at, by) }));

	/** Take one track off the list. */
	const drop = (list, at) =>
		save(change_of(list, now_s(), { tracks: without(list.tracks, at) }));

	/** Delete the whole list: a tombstone fact, never an absence. */
	const forget = (list) => save(deleted_of(list, now_s()));

	/** Open an album: its queue, on its first track. The queue is the shell's
	 *  (`@stores/queue`), so an album opened over a playing one leaves it as
	 *  `stop` there — a hand left it, not a skip — and this screen only asks. */
	const open = (album) => begin(album);

	/** **A film owns the screen, and therefore this bar** (§7.3, the owner: *"it
	 *  should probably be able to hand any media not just songs so even a movie
	 *  can be seeked"*). Its clock is the row's `show` group, not the bed's — the
	 *  bed is paused underneath it — so everything the bar says about *what is
	 *  playing* reads from `present` while this is true, and every transport press
	 *  is the film's own act (`present_toggle` / `present_step`). */
	$: film = !!remote?.present && exclusive_of(remote.present.kind);
	$: film_record = film ? String(remote.present.record ?? "") : "";
	/** the film's own second: the row's sample extrapolated by the store already
	 *  (`@stores/bar` does the same arithmetic for the sound slot) */
	$: film_clock = film
		? {
				position: Number(remote.present.position) || 0,
				duration: Number(remote.present.duration) || 0,
				playing: !!remote.present.playing,
			}
		: null;

	/** **A transport press goes to the screen while a cast stands** (§7.2): one
	 *  intent, and the echo comes back — the hand's bar is the screen's bar. */
	async function remote_act(verb) {
		if (!remote) return;
		refused = "";
		try {
			await cast_at(remote.device, verb);
		} catch (e) {
			refused = e?.message ?? "The box wouldn't take that.";
		}
	}

	/** **The bar's one play/pause**, whatever it is on: the film's own clock when a
	 *  film owns the screen, the screen's bed while following one, the hand's own
	 *  element otherwise. */
	function bar_press() {
		if (film) return present_toggle(remote.device).catch((e) => (refused = e?.message ?? ""));
		return remote ? remote_act(playing ? "pause" : "play") : toggle();
	}

	/** Next/previous: a film's own ±10 s when one owns the screen (it has no
	 *  list), the screen's session's next item while following one, the hand's
	 *  own queue otherwise. A session has no `previous` intent in B, so the back
	 *  control is disabled while following. */
	const go = (by) =>
		film
			? present_step(by > 0 ? 10 : -10, remote.device).catch(() => {})
			: remote
				? by > 0
					? remote_act("skip")
					: undefined
				: step(by);

	/** **Stop, whichever thing the bar is on.** The queue's stop writes the `stop`
	 *  fact and puts the album down (`@stores/queue`), and the element then lets go
	 *  of the item (`@stores/sound::stop`) — otherwise the track the album left
	 *  would come straight back as a "record played on its own" and the bar would
	 *  have stopped nothing. A sound streamed on its own has no queue to stop, so
	 *  the element's own stop is the whole of it. */
	function stop_bar() {
		stop();
		sound_stop();
	}
	/** What the ✕ stops: an album or a playlist while the bar is a queue's, and one
	 *  sound when it is a record's — the button says which, to a screen reader
	 *  first. */
	$: stop_label = remote || on_queue ? "Stop the album" : "Stop the sound";

	/** **Start the album at a tap's track**: the whole album is the queue and
	 *  the tap chooses where it stands (`@stores/queue`'s `begin_at`), so the
	 *  bar says `3 of 9` and the rest of the album follows. */
	const open_at = (album, at) => begin_at(album, at);

	/** Open a playlist through the same queue: its tracks the library still
	 *  has, in the order the hand left them (`playlists.js`'s `album_of`). */
	function open_list(list) {
		open(album_of(list, rows));
	}

	/**
	 * **Ask what's next** (`docs/rilti.md` §3): the box ranks the shelf over the
	 * member's own history — never anyone else's — and the same history in the
	 * same hour answers the same pick, so a reload asks again rather than
	 * remembering. A refusal leaves no rail rather than a wrong one, and never
	 * stops the music.
	 */
	async function refresh() {
		if (!albums.length) {
			picks = [];
			return;
		}
		try {
			const answer = await fetchJson("/rilti/suggest", {
				body: ask_of(albums, now_s(), {
					playing: track_of($queue$)?.id,
					ended: $last$?.id,
				}),
				quiet: true,
			}).then((r) => r.json());
			picks = picks_of(answer);
		} catch {
			picks = [];
		}
	}

	/** **The ranker is asked again when a queue is left** — by the bar's ✕ or by
	 *  the last track running out, which can happen with another island on
	 *  screen (the store advances the queue wherever you are). `last$` is the
	 *  store's word for that departure, a fresh object each time. */
	$: if ($last$ !== ranked) {
		ranked = $last$;
		refresh();
	}

	$: current = $queue$ ? track_of($queue$) : undefined;
	/** **The screen's bar** (§7.2): the echo the hand follows. While a cast
	 *  stands the bar is the screen's **even before an echo names an item** — so
	 *  a hand that just started another album shows the screen's nothing (or the
	 *  item it is still on) beside its request, never its own queue pretending to
	 *  be the room. */
	$: remote = $remote$ ?? ($attached$ ? blank_remote($attached$) : null);
	/** **A request in flight** (§7.2) — the item this hand asked for and the echo
	 *  has not confirmed; drawn as "sending…" beside the echoed item, which stays
	 *  authoritative until the screen says otherwise. */
	$: pending = remote?.pending ?? null;

	/** What a bar draws while attached and the screen's echo has not arrived yet:
	 *  the screen's *nothing* — its name as the title, no place, no clock — never
	 *  a fallback to the hand's own queue. */
	function blank_remote(device) {
		return {
			device,
			name: device,
			session: "",
			index: 0,
			title: "",
			artist: "",
			place: "",
			of: 0,
			position: 0,
			duration: 0,
			playing: false,
			at: 0,
			pending: null,
		};
	}
	/** **Is the shell's one element really on the queue's track?** A queue is what
	 *  this hand *loaded*; `@stores/sound`'s `id` is the record the one element is
	 *  *holding* (`@stores/queue`'s `item_of` hands it the track's own id). While an
	 *  album plays through they are one fact — and they are two the moment
	 *  something else owns the element: a sound streamed from kurji, a voice note in
	 *  chunk, a clip from anywhere. Every line of the bar below is drawn off this
	 *  question, so the bar can never claim a queue that is not playing. */
	$: on_queue = !!current && !!$sound.id && current.id === $sound.id;
	/** The queue's place in the album — `2 of 9`, the *other* number the bar
	 *  says, kept apart from the track's own clock (`@stores/queue`'s
	 *  `place_of`) — and `""` when the bar is not on a queue's track: a record
	 *  played on its own has no place in an album to claim. */
	$: place = remote ? remote.place : on_queue ? place_of($queue$) : "";
	/** **The record's own name, when the caller's word is only its id.** The
	 *  facts door (`@stores/facts`) answers the stored filename — `null` is "no
	 *  better word yet", never a wait — and the ask is one per record. */
	let named = null;
	let named_for = null;
	$: if ($sound.id && $sound.id !== named_for && !as_named($sound.title, $sound.id)) {
		named_for = $sound.id;
		named = null;
		facts_of($sound.id).then((f) => {
			if (named_for === $sound.id) named = f?.name ?? null;
		});
	}
	/** **A *cast* record's own name, asked the same door.** The screen's echo
	 *  carries the record's id and kind and no title (the row's closed shape), so
	 *  the bar asks `@stores/facts` once per id — never the record's id, never the
	 *  screen's name standing in for a title (the screen's name is *where* it
	 *  plays, `album_line` below). While the answer is out the title is empty,
	 *  which is the honest word until the box says one. */
	let remote_named = null;
	let remote_named_for = null;
	/** **Which record the bar needs a name for**: the screen's film while one owns
	 *  it (its row carries the record and its kind, never its tags), else the bed's
	 *  item. One ask, one answer — a film's title is kurji's, not the bed's. */
	$: named_for = film ? film_record : remote?.id ?? "";
	$: if (named_for && named_for !== remote_named_for) {
		remote_named_for = named_for;
		remote_named = null;
		facts_of(named_for).then((f) => {
			if (remote_named_for === named_for) remote_named = f?.name ?? null;
		});
	}
	/** **The one record the element holds, when the queue is not it** — a sound
	 *  streamed on its own with no album behind it. `null` once a body has played
	 *  out (`@stores/queue`'s `finished`): a record at its end is nothing to hold,
	 *  so the bar goes with it. */
	$: streamed =
		$sound.src && !finished($sound)
			? { id: $sound.id, title: as_named($sound.title, $sound.id) || as_named(named, $sound.id) }
			: undefined;
	/** What the bar is on: the screen's item, the hand's own queue's track, or
	 *  the record the element is holding on its own. **A screen on a single
	 *  record has an id and no title** (`@stores/screens`'s `remote$.id` is the
	 *  echo's own `record`), so the bar asks the facts door for its name and says
	 *  the screen's name only when there is no record at all (a blank screen). */
	$: on_bar = film
		? { id: film_record, title: as_named(remote_named, film_record) }
		: remote
		? remote.id
			? {
					id: remote.id,
					title: as_named(remote.title, remote.id) || as_named(remote_named, remote.id),
				}
			: // **a screen with nothing on it has no track** (§7.2): its empty remote's
			  // `title` is the device id, and drawing that as a track put a machine's
			  // name in the strong line over a flat wave (the owner: *"rilti's player
			  // itself goes blank and weird with a strange id"*, 2026-11-27). The name
			  // is the screen's; what it is doing is the line under it.
			  { id: "", title: remote.name }
		: on_queue
			? current
			: streamed;
	/** The album line under the title: the screen's name while following, the
	 *  album and artist while the queue plays, and a streamed record's own tags
	 *  (`@stores/sound::play` keeps the caller's) when there is no album to name.
	 *  **The screen's name is kept even for a bare cast**, and it is the honest
	 *  word there: the echo carries the record's id and kind, not its tags, so an
	 *  album · artist line would be invented — while `name` really does answer
	 *  *where* the record is playing, which is what this line means. */
	$: album_line = film
		? remote.name
		: remote
		? remote.id
			? remote.name
			: // the screen is attached and playing nothing yet: say that, in the words
			  // the card and home use (`cue.js::shown_said`'s three)
			  remote.playing
				? "playing"
				: remote.duration > 0 || remote.position > 0
					? "paused"
					: "nothing playing"
		: on_queue
			? `${$queue$?.title ?? ""}${$queue$?.artist ? ` · ${$queue$.artist}` : ""}`
			: [$sound.album, $sound.artist].filter(Boolean).join(" · ");
	/** As the bar's own hooks, in the words it says them: which item of how many,
	 *  in which album. `0`/`""` is "no queue" — a record played on its own has no
	 *  place, and `1 of 1` would be one invented. A **screen on a single record**
	 *  has no session at all, so it is the same `0`/`""`, even though its echo's
	 *  `index` is an honest zero of nothing. */
	$: in_queue = film
		? 0
		: remote
		? remote.session
			? remote.index + 1
			: 0
		: on_queue
			? $queue$.index + 1
			: 0;
	$: of_queue = film ? 0 : remote ? remote.of : on_queue ? $queue$.tracks.length : 0;
	$: queue_key = remote ? remote.session : on_queue ? $queue$.key : "";
	/** The cover is the hand's queue's, when the screen is on that same session. */
	$: local_session = $queue$
		? `${$queue$.kind === "playlist" ? "playlist" : $queue$.kind}:${$queue$.key}`
		: "";
	/** **Two sources, and they are two because a bar can be on two things.** An
	 *  album's sleeve sits right there in the queue — one picture for nine tracks —
	 *  so while the element holds the queue's track the bar wears that. A record
	 *  played on its own has no queue to borrow one from, so it wears **its own**:
	 *  `$sound.id` at the gallery's poster rung, which kurji answers with the
	 *  file's picture or the waveform it drew for a sound with none (`POSTER_Q`).
	 *  **And a screen's record is the same picture**: while a cast stands and the
	 *  screen is not on the hand's own queue, the echo's `remote.id` is the record
	 *  the bar wears — a cast single record included (the owner's report:
	 *  *“Rilti's player still don't show cover for cast music”*). The queue's
	 *  sleeve is only the right one when there really is a session both ends know
	 *  — `local_session` alone is not enough, because a hand with no queue and a
	 *  screen with no session are both `""`, and `null` is not a picture. */
	$: cover = film
		? film_record || null
		: remote
			? local_session && remote.session === local_session
				? ($queue$?.cover ?? null)
				: remote.id || null
			: on_queue
				? ($queue$?.cover ?? null)
				: $sound.id || null;
	/** …and which rung that record's picture lives at: a video's poster is asked a
	 *  millisecond in and a sound's is not (`@utils/media`'s two keys — `500_2`
	 *  alone is a key nothing builds for a video, and frame 0 is a black tile).
	 *  A cast record's kind is the echo's own (`remote.kind`). */
	$: cover_kind = film ? "video" : remote ? remote.kind || "" : on_queue ? "" : $sound.kind;
	/** **The door to the screen that is playing** — the same row home draws under
	 *  *you* (`cue.js::attach_row`), because a person listening on this page is the
	 *  person who wants that sound on the screen (the owner: *"shouldn't devices
	 *  also show up on rilti player while playing audio, shouldn't it have a button
	 *  to attach?"*). One active screen is one press; attached, the same press lets
	 *  go; more than one is the card's question and this bar has no card, so it
	 *  says nothing rather than guessing. Nothing is cast either way — the screen
	 *  keeps what it was playing (§7.2: attaching joins, casting asks). */
	let release_screen = null;
	/** the bar's own height, in px — the corner sits above it (`--bar-h`) */
	let bar_h = 0;
	const let_go = () => {
		release_screen?.();
		release_screen = null;
	};
	$: door = attach_row($screens$ ?? [], $attached$ ?? "");
	/** **There is a screen out there, even when no player is** — the door the
	 *  owner asked for while the page is scrolling (or when nothing is playing
	 *  here at all): *"what if a screen is sharing when rilti doesn't have its
	 *  player out? shouldn't rilti have a corner icon … to tell u that u can
	 *  attach to any screen to play? active or passive"*. Any screen the picker
	 *  lists is attachable — a passive one is where your next press will play —
	 *  so this mark reads the whole list, not the audible half (`attach_row`), and
	 *  its press opens the one card every surface shares (`@stores`'s `card$`,
	 *  drawn by `Shell.svelte`): which screen, and which of them to pause, is the
	 *  card's question, not a corner's. */
	$: screens_out = ($screens$ ?? []).filter((row) => row?.device);
	/** **The screen you are on is always a pill** — even after its row has aged out
	 *  of the picker (a box that stopped pinging, a screen whose page went quiet):
	 *  otherwise a hand that attached and detached a few times could end up with no
	 *  door at all while the music was still playing (the owner, 2026-11-27). Its
	 *  name is the last one the row gave, or its id. */
	$: marks = $attached$ && !screens_out.some((row) => String(row.device) === String($attached$))
		? [...screens_out, { device: String($attached$), name: "", gone: true }]
		: screens_out;
	const name_of = (row) => String(row?.name || row?.device || "");
	/** **One mark's press**: the one you are on lets go, any other is the attach —
	 *  one press, and nothing is cast (§7.2: attaching joins, casting asks). */
	function mark_press(row) {
		if (!row?.device) return;
		if (String($attached$ ?? "") === String(row.device)) {
			detach();
			let_go();
			return;
		}
		let_go();
		release_screen = claim(row.device);
		attach(row.device);
	}
	function door_press() {
		if (!door || door.act === "card") return;
		if (door.act === "detach") {
			detach();
			let_go();
			return;
		}
		let_go();
		release_screen = claim(door.device);
		attach(door.device);
	}
	// crossing away is not a detach: the attachment is the session's (§7.2), and
	// only the claim this row took is this page's to give back
	onDestroy(let_go);

	/** **The clock is the screen's while following** (§7.2) — never the paused
	 *  element's, which is why a cast hand's bar still moves. */
	$: playing = film ? !!film_clock?.playing : remote ? remote.playing : $sound.playing;
	$: shown_at = film
		? { position: film_clock.position, duration: film_clock.duration }
		: remote
			? { position: remote.position, duration: remote.duration }
			: { position: $sound.position, duration: $sound.duration };
	$: played =
		shown_at.duration > 0 ? Math.min(100, (shown_at.position / shown_at.duration) * 100) : 0;
	/** …and its clock, `0:07 / 0:44` (`@utils/media::time_readout`, the house's
	 *  player readout, so this bar and a Player say a second the same way). */
	$: clock = remote || film ? clock_of(shown_at.position, shown_at.duration) : time_readout($sound.position, $sound.duration);

	$: title =
		tab === "play"
			? "Play"
			: tab === "playlists"
				? "Playlists"
				: level === "tracks"
					? opened.title
					: level === "albums"
						? band.name
						: "Artists";

	/** **One quiet line a tab, never the spec.** The longer truth lives where
	 *  a person goes looking for it — a `title` on the thing it is about (the
	 *  shelf, the lists, the tracks) — because the sentence above the albums
	 *  used to read like a manual: *grouped by the tags kurji read…*. A drilled
	 *  level says only what it is standing in: whose albums, which album's
	 *  tracks and how many. */
	$: blurb =
		tab === "play"
			? "Next, from what you've been listening to."
			: tab === "playlists"
				? "The family's lists, newest first."
				: level === "tracks"
					? `${artist_name(opened.artist)} · ${count_said(opened.tracks.length)}`
					: level === "albums"
						? `${albums_said(band.albums.length)} — a tap opens one, ▶ plays it through.`
						: "The library by artist — a tap lists their albums.";

	const shelf_note =
		"An artist is the artist tag kurji read; a tap lists that artist's albums.";
	const album_note =
		"An album is the artist and album tag kurji read — a tap opens its tracks, ▶ plays it through.";
	/** The track list's own truth, in the tooltip rather than in the lede: the
	 *  shelf orders by filename because kurji reads no track number
	 *  (`slepau/rilti/src/shelf.rs`), and a row's tap starts the album *there*. */
	const tracks_note =
		"The shelf's order is the filename's — kurji reads no track number. A tap starts the album at that track.";
	const lists_note = "A tap on the name plays the list; the arrows reorder it.";

	/** A cover is kurji's to draw — the album's first track with a picture —
	 *  at the gallery's poster rung, the key the policy pre-warms. */
	const cover_src = (id, kind = "") =>
		media_url(`/kurji/kurji/${id}?${kind === "video" ? VIDEO_POSTER_Q : POSTER_Q}`);

	/** `3 tracks`, `1 track` — the one plural on the screen. */
	const count_said = (n) => `${n} track${n === 1 ? "" : "s"}`;

	/**
	 * **The marks are drawn, never typed.** The strip's transport was
	 * `⏮ ⏸ ▶ ⏭ ✕`, which this machine draws as orange emoji blocks, and the
	 * `＋` (U+FF0B) beside "playlist" drew as nothing at all — a glyph belongs
	 * to the reader's font, not to us (kurji's ✎ learned it first,
	 * `apps/kurji/Tabs.svelte`). So every mark here is drawn in `currentColor`
	 * and takes its ink, and its box, from the button that holds it.
	 *
	 * The transport's paths fill their 16×16 box rather than sitting in the
	 * middle of it as the bootstrap grid's do: at the strip's size a glyph that
	 * uses half the square reads as a speck in a circle, which is the whole
	 * reason the first pass of this strip looked like four dots.
	 */
	const PLAY =
		"M4.3 3.02c0-.79.86-1.28 1.54-.88l8.32 5.03a1.03 1.03 0 0 1 0 1.76l-8.32 5.03c-.68.4-1.54-.09-1.54-.88V3.02z";
	const PAUSE = "M4.4 3.2h2.7v9.6H4.4zm4.5 0h2.7v9.6H8.9z";
	const BACK = "M3.2 3.3h2.2v9.4H3.2V3.3zM10.4 3.2 5.7 8l4.7 4.8z";
	const FORWARD = "M12.8 3.3h-2.2v9.4h2.2V3.3zM5.6 3.2 10.3 8l-4.7 4.8z";
	const STOP = "M4.1 4.6c0-.28.22-.5.5-.5h6.8c.28 0 .5.22.5.5v6.8c0 .28-.22.5-.5.5H4.6a.5.5 0 0 1-.5-.5V4.6z";
	const PLUS =
		"M8 2a.5.5 0 0 1 .5.5v5h5a.5.5 0 0 1 0 1h-5v5a.5.5 0 0 1-1 0v-5h-5a.5.5 0 0 1 0-1h5v-5A.5.5 0 0 1 8 2z";
	const UP =
		"M7.646 2.646a.5.5 0 0 1 .708 0l5 5a.5.5 0 0 1-.708.708L8.5 4.207V13.5a.5.5 0 0 1-1 0V4.207L3.354 8.354a.5.5 0 1 1-.708-.708l5-5z";
	const DOWN =
		"M8.5 2.5a.5.5 0 0 0-1 0v9.293L3.354 7.646a.5.5 0 1 0-.708.708l5 5a.5.5 0 0 0 .708 0l5-5a.5.5 0 0 0-.708-.708L8.5 11.793V2.5z";
	const CROSS =
		"M1.293 1.293a1 1 0 0 1 1.414 0L8 5.586l5.293-5.293a1 1 0 0 1 1.414 1.414L9.414 8l5.293 5.293a1 1 0 0 1-1.414 1.414L8 9.414l-5.293 5.293a1 1 0 0 1-1.414-1.414L6.586 8 1.293 2.707a1 1 0 0 1 0-1.414z";
	/** The drill's own mark: one level up. A chevron band, drawn in the same box
	 *  as the transport's and pointing at the level it goes *back* to — `←` and
	 *  `‹` were never glyphs to trust either, and the first pass of this one
	 *  pointed the wrong way, which a picture of the drill said at once. */
	const CHEVRON = "M10.4 1.9 5 8l5.4 6.1L12 12.7 7.7 8 12 3.3z";
	/** The blank's mark: a record — the groove, the hole, in a hairline of ink
	 *  rather than a disc. An album with no picture is still an album, so it gets
	 *  a sleeve that was chosen to be plain, not a broken image box. */
	const DISC_OUT = "M8 1.6a6.4 6.4 0 1 0 0 12.8A6.4 6.4 0 0 0 8 1.6zm0 1.1a5.3 5.3 0 1 1 0 10.6A5.3 5.3 0 0 1 8 2.7z";
	/** a screen's own mark: a frame with a stand, the shape `docs/vidni.md` draws */
	const SCREEN = "M2.2 3.1h11.6v7.2H2.2zM3.4 4.3v4.8h9.2V4.3zm5.9 7.2h1.5l.8 1.4H4.4l.8-1.4h1.5z";
	const DISC_HOLE = "M8 6a2 2 0 1 0 0 4 2 2 0 0 0 0-4z";
	/** …and the mark on the sleeve that is on: three bars, the level meter. */
	const HEARD = "M2.4 7.2h2.2v6.4H2.4V7.2zm5-5h2.2v11.4H7.4V2.2zm5 6.6h2.2v4.8h-2.2V8.8z";
</script>

<Notifications />
<Gate assert={user_assert_logged_in}>
	<!-- `#island` clips and does not scroll (`apps/talebox/shell.scss`), so this
	     is the island's own scroller — and the strip below the column is the one
	     thing that does not scroll with it. -->
	<!-- `--bar-h` is the bar's own height, measured once per layout: the corner
	     door sits above it, and the bar is a different height at 390 than on a TV -->
	<main class="rilti" data-level={tab === "artists" ? level : tab} style:--bar-h={`${bar_h}px`}>
		<div class="scroll">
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
					     artist). Inside the notch block, so the chip is held off the
					     gear exactly as the heading and its lede are. -->
					{#if tab === "artists" && level !== "artists"}
						<button class="back" on:click={up} title={`Back to ${up_word}`}>
							<svg viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"
								><path d={CHEVRON} /></svg
							>
							<span>{up_word}</span>
						</button>
					{/if}
					<h1>{title}</h1>
					<p>{blurb}</p>
				</header>

				<!-- The house's tab grammar (`apps/kurji/Tabs.svelte`): a segment of
				     one bottom rule, never a box; the active one is bright, bold and
				     underlined. -->
				<nav class="tabs" aria-label="Rilti">
					<button class="lens" class:active={tab === "play"} on:click={() => to_tab("play")}>
						Play
					</button>
					<button
						class="lens"
						class:active={tab === "artists"}
						on:click={() => to_tab("artists")}
					>
						Artists
					</button>
					<button
						class="lens"
						class:active={tab === "playlists"}
						on:click={() => to_tab("playlists")}
					>
						Playlists
					</button>
				</nav>

				{#if refused}
					<p class="said bad">
						{refused}
						<button class="try" on:click={load}>Try again</button>
					</p>
				{:else if loading}
					<p class="said">Reading the library…</p>
				{:else if tab === "play"}
					{#if picks.length}
						<ul class="shelf rail">
							{#each picks as pick (pick.key)}
								<li class:on={$queue$?.key === pick.key}>
									<button
										class="open"
										on:click={() => open(pick)}
										title={`Play “${pick.title}”`}
									>
										<span class="cover">
											{#if pick.cover}
												<img src={cover_src(pick.cover)} alt="" loading="lazy" />
											{:else}
												<span class="blank" aria-hidden="true">
													<svg viewBox="0 0 16 16" fill="currentColor"
														><path d={DISC_OUT} /><path d={DISC_HOLE} /></svg
													>
												</span>
											{/if}
											{#if $queue$?.key === pick.key}
												<span class="mark" aria-hidden="true">
													<svg viewBox="0 0 16 16" fill="currentColor"
														><path d={HEARD} /></svg
													>
												</span>
											{/if}
										</span>
										<span class="name">{pick.title}</span>
										<span class="by">{pick.artist || "Unknown artist"}</span>
										<span class="why">{pick.why}</span>
									</button>
								</li>
							{/each}
						</ul>
					{:else}
						<p class="said">Nothing to suggest yet — the shelf has no albums to offer.</p>
					{/if}
				{:else if tab === "artists"}
					{#if !albums.length}
						<p class="said">No albums yet — the library has no tagged music.</p>
					{:else if level === "artists"}
						{#if !complete}
							<p class="said">
								This isn't the whole library{said ? `: ${said}` : "."}
							</p>
						{/if}
						<!-- **Artists first** (the owner's drill, 2026-11-22): a person knows
						     who before they know which record, so the first level is the tags'
						     own names — a sleeve per artist, borrowed from one of their albums,
						     and the album count under it. The sleeve is *lit* while that
						     artist's record is the one on the bar. -->
						<ul class="shelf" title={shelf_note}>
							{#each artists as entry (entry.artist)}
								<li class:on={!!$queue$ && $queue$.artist === entry.artist}>
									<div class="sleeve">
										<button
											class="open"
											on:click={() => into_artist(entry)}
											title={`Open ${entry.name}`}
											aria-label={`${entry.name} — ${albums_said(entry.albums.length)}`}
										>
											<span class="cover">
												{#if entry.cover}
													<img src={cover_src(entry.cover)} alt="" loading="lazy" />
												{:else}
													<span class="blank" aria-hidden="true">
														<svg viewBox="0 0 16 16" fill="currentColor"
															><path d={DISC_OUT} /><path d={DISC_HOLE} /></svg
														>
													</span>
												{/if}
												{#if $queue$?.artist === entry.artist && $queue$}
													<span class="mark" aria-hidden="true">
														<svg viewBox="0 0 16 16" fill="currentColor"
															><path d={HEARD} /></svg
														>
													</span>
												{/if}
											</span>
										</button>
									</div>
									<button class="pick" on:click={() => into_artist(entry)}>
										<span class="name">{entry.name}</span>
										<span class="by">{albums_said(entry.albums.length)}</span>
									</button>
								</li>
							{/each}
						</ul>
					{:else if level === "albums"}
						<!-- **One artist's albums**, in album-title order, as the same sleeve
						     cards slice 1 drew — and each one's ▶ puts that album in the queue
						     as the album and starts it, which is the owner's *quickly put it AS
						     the playlist and play it*. The sleeve itself opens the tracks. -->
						<ul class="shelf" title={album_note}>
							{#each band.albums as album (album.key)}
								<li class:on={$queue$?.key === album.key}>
									<div class="sleeve">
										<button
											class="open"
											on:click={() => into_album(album)}
											title={`Open “${album.title}”`}
											aria-label={`${album.title} — ${count_said(album.tracks.length)}`}
										>
											<span class="cover">
												{#if album.cover}
													<img src={cover_src(album.cover)} alt="" loading="lazy" />
												{:else}
													<span class="blank" aria-hidden="true">
														<svg viewBox="0 0 16 16" fill="currentColor"
															><path d={DISC_OUT} /><path d={DISC_HOLE} /></svg
														>
													</span>
												{/if}
												{#if $queue$?.key === album.key}
													<span class="mark" aria-hidden="true">
														<svg viewBox="0 0 16 16" fill="currentColor"
															><path d={HEARD} /></svg
														>
													</span>
												{/if}
											</span>
										</button>
										<!-- The quick play: the album as the queue, from its first track. -->
										<button
											class="play"
											on:click={() => open(album)}
											aria-label={`Play “${album.title}”`}
											title="Play this album"
										>
											<svg viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"
												><path d={PLAY} /></svg
											>
										</button>
									</div>
									<button class="pick" on:click={() => into_album(album)}>
										<span class="name">{album.title}</span>
										<span class="by">{album.artist || "Unknown artist"}</span>
									</button>
									<div class="foot">
										<span class="count">
											{count_said(album.tracks.length)}
										</span>
										<button
											class="keep"
											on:click={() => keep(album)}
											title={`Make a playlist from “${album.title}”`}
										>
											<svg viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"
												><path d={PLUS} /></svg
											>
											<span>playlist</span>
										</button>
									</div>
								</li>
							{/each}
						</ul>
					{:else}
						<!-- **The album, opened**: its tracks in the shelf's order, numbered
						     from one, each with the length kurji measured — and a tap starts the
						     album *there*, the whole album still the queue (the bar says `3 of
						     9`). The row the bar is on wears the meter where its number was. -->
						<ol class="songs" title={tracks_note} data-album={opened.key}>
							{#each tracks_of(opened) as track (track.id)}
								<li class:on={current?.id === track.id} data-id={track.id}>
									<button
										class="song"
										on:click={() => open_at(opened, track.no - 1)}
										title={`Play from “${track.title}”`}
									>
										<span class="no">
											{#if current?.id === track.id}
												<svg viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"
													><path d={HEARD} /></svg
												>
											{:else}
												{track.no}
											{/if}
										</span>
										<span class="title">{track.title}</span>
										<span class="time">
											{duration_pretty(track.duration) ?? ""}
										</span>
									</button>
								</li>
							{/each}
						</ol>
					{/if}
				{:else}
					{#if lists_said}
						<p class="said bad">{lists_said}</p>
					{/if}
					{#if !lists.length}
						<p class="said">No playlists yet — make one from an album.</p>
					{:else}
						<ul class="lists" title={lists_note}>
							{#each lists as list (list.id)}
								<li class:on={$queue$?.key === `playlist:${list.id}`}>
									<div class="head">
										<button
											class="open"
											on:click={() => open_list(list)}
											title={`Play “${list.name}”`}
										>
											<span class="name">{list.name}</span>
											<span class="by">
												{list.author || "Unknown"} · {count_said(list.tracks.length)}
											</span>
										</button>
										<button
											class="drop"
											on:click={() => forget(list)}
											aria-label="Delete {list.name}"
											title="Delete this list"
										>
											<svg viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"
												><path d={CROSS} /></svg
											>
										</button>
									</div>
									<ol class="tracks">
										{#each resolved(list, rows) as track, i (`${track.id}:${i}`)}
											<li class:missing={track.missing}>
												<span class="no">{i + 1}</span>
												<span class="what">
													<span class="title">{track.title}</span>
													<span class="album">
														{track.missing ? "no longer in the library" : track.album}
													</span>
												</span>
												<span class="moves">
													<button
														on:click={() => move(list, i, -1)}
														disabled={i === 0}
														aria-label="Move up"
														title="Move up"
													>
														<svg viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"
															><path d={UP} /></svg
														>
													</button>
													<button
														on:click={() => move(list, i, 1)}
														disabled={i === list.tracks.length - 1}
														aria-label="Move down"
														title="Move down"
													>
														<svg viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"
															><path d={DOWN} /></svg
														>
													</button>
													<button
														on:click={() => drop(list, i)}
														aria-label="Remove from the list"
														title="Remove from the list"
													>
														<svg viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"
															><path d={CROSS} /></svg
														>
													</button>
												</span>
											</li>
										{/each}
									</ol>
								</li>
							{/each}
						</ul>
					{/if}
				{/if}
				<!-- **The screens out there, in the corner** — one pill per screen the
				     picker lists, pinned above the bar (the owner: *"bottom right corner on
				     that button and a bit more prominent plz. And the button should name the
				     screen"*). An **active** one is full and breathes while it plays; a
				     passive one is dimmed and still a door. A press attaches to *that*
				     screen; the one you are on presses to let go. -->
				{#if marks.length}
					<div class="screen-marks" data-ritli-screens={marks.length}>
						{#each marks as row (row.device)}
							{@const live = active_of(row)}
							{@const here = String($attached$ ?? "") === String(row.device)}
							<button
								class="screen-mark"
								class:active={live}
								class:breathing={live && row.bed?.playing !== false}
								class:here
								data-ritli-screen={row.device}
								data-ritli-screen-live={live ? "active" : "passive"}
								title={here ? `Detach from ${name_of(row)}` : `Attach to ${name_of(row)}`}
								aria-label={here ? `Detach from ${name_of(row)}` : `Attach to ${name_of(row)}`}
								on:click={() => mark_press(row)}
							>
								<svg viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"
									><path d={SCREEN} /></svg
								>
								<span class="name">{name_of(row)}</span>
							</button>
						{/each}
					</div>
				{/if}
			</div>
		</div>

		{#if on_bar}
			<!-- The bar's own numbers, as hooks: the pixels lane (`web/e2e/pixels/rilti.mjs`)
			     asserts the bar against the shell's one sound store, and a picture of a bar
			     cannot say which track it is on, where in it the element is, or that
			     `$sound.playing` is true. `data-position`/`data-duration` are the *track's*
			     clock in whole seconds — rounded exactly as the words are
			     (`@utils/media::duration_pretty`) — and `data-place` is the album's place
			     (`2 of 9`): two different numbers, the whole of the owner's report.
			     While a cast stands these are the **echo's** numbers, not the element's,
			     and a record played on its own has no queue to number — so
			     `data-index`/`data-tracks` are `0`, `data-album` and `data-place` are
			     `""`, and `data-track` is that record's own id. -->
			<div
				class="now"
				bind:clientHeight={bar_h}
				class:remote
				class:pending={!!pending}
				data-playing={playing}
				data-track={on_bar.id}
				data-pending={pending?.verb ?? ""}
				data-pending-title={pending?.title ?? ""}
				data-index={in_queue}
				data-tracks={of_queue}
				data-album={queue_key}
				data-position={Math.round(shown_at.position)}
				data-duration={Math.round(shown_at.duration)}
				data-film={film ? "1" : ""}
				data-place={place}
			>
				<!-- The strip's own top edge is **this track's** clock: a hairline that fills
				     from the left as the song plays, so where you are in the song is the
				     bar's edge. It used to be the album's place — nine songs' worth of
				     progress instead of one song's, which told a reader nothing they could
				     act on (the owner's report). -->
				<span class="progress" aria-hidden="true"><i style:width={`${played}%`} /></span>
				<div class="strip">
					<!-- **Two sources** (`cover` above): the queue's sleeve while the element
					     holds the queue's track, the record's own when the bar is on a sound
					     streamed on its own — never an empty sleeve beside a name. -->
					<span class="cover">
						{#if cover}
							<img src={cover_src(cover, cover_kind)} alt="" />
						{:else}
							<span class="blank" aria-hidden="true">
								<svg viewBox="0 0 16 16" fill="currentColor"><path d={DISC_OUT} /><path d={DISC_HOLE} /></svg>
							</span>
						{/if}
					</span>
					<span class="what">
						<strong>{on_bar.title}</strong>
						<span
							>{album_line}{#if pending}<span class="sending" data-sending
									> · {pending.title ? `sending ${pending.title}…` : "sending…"}</span
								>{/if}</span
						>
					</span>
					<!-- **Two numbers, and they are not the same number.** The clock is where
					     the element is in the song (`0:07 / 0:44`, `@utils/media::time_readout`);
					     the place is which song of the album (`2 of 9`), quieter and its own
					     line, because a hand looking for "how long is this" and a hand looking
					     for "how far in the album" are asking two questions. -->
					<span class="at">
						<span class="clock">{clock}</span>
						<span class="place">{place}</span>
					</span>
					<span class="acts">
						{#if door && door.act !== "card"}
							<button
								class="attach"
								data-ritli-attach={door.act}
								on:click={door_press}
								aria-label={door.say}
								title={door.say}
							>
								<svg viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"
									><path d={SCREEN} /></svg
								>
							</button>
						{/if}
						<button
							on:click={() => go(-1)}
							disabled={film
								? shown_at.position <= 0
								: remote
									? true
									: !on_queue || !previous($queue$)}
							aria-label={film ? "Back 10 seconds" : "Previous track"}
							title={film ? "Back 10 seconds" : "Previous track"}
						>
							<svg viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"
								><path d={BACK} /></svg
							>
						</button>
						<button
							class="main"
							on:click={bar_press}
							aria-label={playing ? "Pause" : "Play"}
							title={playing ? "Pause" : "Play"}
						>
							<svg viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"
								><path d={playing ? PAUSE : PLAY} /></svg
							>
						</button>
						<button
							on:click={() => go(1)}
							disabled={film
								? shown_at.duration > 0 && shown_at.position >= shown_at.duration
								: remote
									? !remote.session || (!!remote.of && remote.index >= remote.of - 1)
									: !on_queue || !next($queue$)}
							aria-label={film ? "Forward 10 seconds" : "Next track"}
							title={film ? "Forward 10 seconds" : "Next track"}
						>
							<svg viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"
								><path d={FORWARD} /></svg
							>
						</button>
						<button
							on:click={() => (remote ? remote_act("stop") : stop_bar())}
							aria-label={stop_label}
							title={stop_label}
						>
							<svg viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"
								><path d={STOP} /></svg
							>
						</button>
					</span>
				</div>
			</div>
		{/if}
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
	   `--measure` is the one width the page and the strip's contents share — so
	   the strip's facts sit under the column they belong to, while its hairline
	   still runs the screen's whole width. */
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
	   does not quietly take that indent away. */
	header {
		display: grid;
		gap: 0.3em;
	}
	/* **the corner door**: one pill per screen, over the column's own measure, stuck
	   to the bottom of the scroller — which is the bottom of the page, because the
	   bar is its sibling underneath (`apps/chunk/Index.svelte`'s shape). A pill, not
	   a glyph: it names the screen, and a name is what a person recognises across a
	   room. */
	/* **fixed to the page's corner, above the bar** (the owner: *"bottom right
	   corner on that button"*): not sticky inside the column — a sticky element
	   lives inside its content's box, and the corner a thumb reaches for is the
	   viewport's, whatever the list is doing. `--bar-h` is the bar's own measured
	   height, so the corner clears it at 390 and on a TV alike. */
	.screen-marks {
		position: fixed;
		right: clamp(0.8rem, 2.5vw, 1.8rem);
		bottom: calc(0.8rem + var(--bar-h, 0px));
		display: flex;
		flex-wrap: wrap-reverse;
		justify-content: flex-end;
		gap: 0.35rem;
		z-index: 20;
		pointer-events: none;
	}
	.screen-mark {
		pointer-events: auto;
		display: inline-flex;
		align-items: center;
		gap: 0.4rem;
		max-width: 14rem;
		padding: 0.35rem 0.7rem 0.35rem 0.5rem;
		border: 1px solid color-mix(in srgb, var(--text-main) 14%, transparent);
		border-radius: 999px;
		background: color-mix(in srgb, var(--background) 88%, transparent);
		backdrop-filter: blur(6px);
		color: var(--text-main);
		font: inherit;
		font-size: 0.82rem;
		line-height: 1.1;
		box-shadow: 0 2px 10px rgb(0 0 0 / 18%);
		cursor: pointer;
		/* **a passive screen is a door, not a fact** (the owner, 2026-11-27): the
		   list is always touchable, and only what is making a sound is drawn at full
		   strength — a glance says which of these is playing right now */
		opacity: 0.55;
		transition: opacity 0.25s ease, border-color 0.25s ease;
	}
	.screen-mark .name {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.screen-mark.active {
		opacity: 1;
	}
	/* the screen this hand is on: the pill wears the scene's own hue */
	.screen-mark.here {
		border-color: color-mix(in srgb, var(--sc, var(--text-main)) 60%, transparent);
		opacity: 1;
	}
	.screen-mark:hover,
	.screen-mark:focus-visible {
		border-color: color-mix(in srgb, var(--text-main) 40%, transparent);
		opacity: 1;
	}
	/* **breathing, one breath a bar** (the owner: *"active ones maybe pulsing based
	   on … current play state"*): a playing screen moves, a paused one is still, so
	   the pill answers "is it playing" without a word. Peaks are the room's own and
	   live in another store; the corner's job is the state, and a breath says it. */
	.screen-mark.breathing svg {
		animation: breathe 2.4s ease-in-out infinite;
	}
	@keyframes breathe {
		0%,
		100% {
			opacity: 1;
			transform: scale(1);
		}
		50% {
			opacity: 0.5;
			transform: scale(0.86);
		}
	}
	@media (prefers-reduced-motion: reduce) {
		.screen-mark.breathing svg {
			animation: none;
		}
	}
	.screen-mark svg {
		width: 1rem;
		height: 1rem;
		flex: none;
	}
	header h1 {
		margin-block: 0;
		font-size: 1.9em;
		line-height: 1.1;
		letter-spacing: -0.01em;
	}
	header p {
		margin: 0;
		max-width: 40em;
		color: var(--text-muted);
		font-size: 0.95em;
	}
	/* **The drill's way up**: a quiet chip above the heading, wearing the name
	   of the level it goes back to. It sits *inside* the `.notch-clear` block,
	   so the chevron starts where the h1 does and neither owes the gear a
	   number of its own; the chevron is drawn (`CHEVRON`) like every other mark
	   here, because `‹` is a glyph the reader's font owns. */
	.back {
		justify-self: start;
		display: inline-flex;
		align-items: center;
		gap: 0.25em;
		margin-top: -0.15em;
		padding: 0.2em 0.55em 0.2em 0.3em;
		border: 0;
		border-radius: 999px;
		background: none;
		color: var(--text-muted);
		font: inherit;
		font-size: 0.86em;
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
	.try,
	.keep {
		display: inline-flex;
		align-items: center;
		gap: 0.35em;
		padding: 0.35em 0.7em;
		border: 1px solid transparent;
		border-radius: 999px;
		background: color-mix(in srgb, var(--text-muted) 10%, transparent);
		color: var(--text-muted);
		font: inherit;
		font-size: 0.82em;
		line-height: 1;
		cursor: pointer;
	}
	.try:hover,
	.keep:hover {
		color: var(--text-bright);
		background: color-mix(in srgb, var(--text-muted) 18%, transparent);
	}
	.try:active,
	.keep:active {
		transform: scale(0.97);
	}
	.keep svg {
		width: 0.95em;
		height: 0.95em;
	}

	/* The bar's one grammar (`apps/kurji/Tabs.svelte`): one height, one
	   baseline, one gap scale; a tab is a segment of the bar's bottom rule. */
	.tabs {
		display: flex;
		gap: 2px;
		height: 2.5em;
		border-bottom: 1px solid var(--border);
	}
	.lens {
		display: flex;
		align-items: center;
		flex: none;
		margin-bottom: -1px;
		padding: 0 0.85em;
		border: 0;
		border-bottom: 2px solid transparent;
		border-radius: 0;
		background: none;
		color: var(--text-muted);
		font: inherit;
		line-height: 1;
		white-space: nowrap;
		cursor: pointer;
	}
	.lens:hover {
		color: var(--text-bright);
	}
	.lens.active {
		color: var(--text-bright);
		font-weight: 700;
		border-bottom-color: var(--selection);
	}
	.lens:active {
		transform: none;
	}

	/* ── the cards: a sleeve, its name, its facts ────────────────────────── */

	.shelf {
		display: grid;
		grid-template-columns: repeat(2, minmax(0, 1fr));
		gap: 1.2em 0.9em;
		margin: 0;
		padding: 0;
		list-style: none;
	}
	/* The desk's shelf breathes into the width: the sleeves are the same
	   object, larger — never a row of thumbnails beside a hole. */
	@media (min-width: 42rem) {
		.shelf {
			grid-template-columns: repeat(3, minmax(0, 1fr));
		}
	}
	@media (min-width: 64rem) {
		.shelf {
			grid-template-columns: repeat(4, minmax(0, 1fr));
		}
	}
	.shelf li {
		display: flex;
		flex-direction: column;
		gap: 0.2em;
		min-width: 0;
	}
	.shelf .open {
		display: flex;
		flex-direction: column;
		gap: 0.15em;
		width: 100%;
		padding: 0;
		border: 0;
		background: none;
		color: inherit;
		font: inherit;
		text-align: left;
		cursor: pointer;
	}
	.shelf .open:active {
		transform: none;
	}
	/* **The sleeve is the way in, the disc on it is the way to play.** One square
	   cannot mean both, so the card is three taps: the art opens, the ▶ on its
	   corner puts that album in the queue as the album and starts it (the
	   owner's *quickly put it AS the playlist and play it*), and the name under
	   it opens too — a thumb lands on words as readily as on art. */
	.sleeve {
		position: relative;
		min-width: 0;
	}
	.play {
		position: absolute;
		right: 0.45em;
		bottom: 0.45em;
		display: grid;
		place-items: center;
		width: 2.2em;
		height: 2.2em;
		padding: 0;
		border: 0;
		border-radius: 999px;
		background: color-mix(in srgb, var(--background-body) 86%, transparent);
		box-shadow:
			inset 0 0 0 1px color-mix(in srgb, var(--text-muted) 22%, transparent),
			0 1px 4px oklch(0 0 0 / 0.28);
		color: var(--text-bright);
		cursor: pointer;
		transition:
			background 0.12s ease,
			transform 0.12s ease;
	}
	.play svg {
		width: 0.9em;
		height: 0.9em;
	}
	.play:hover {
		background: var(--background-body);
	}
	.play:active {
		transform: scale(0.92);
	}
	.shelf .pick {
		display: grid;
		gap: 0.1em;
		width: 100%;
		padding: 0;
		border: 0;
		background: none;
		color: inherit;
		font: inherit;
		text-align: left;
		cursor: pointer;
	}
	.shelf .pick:active {
		transform: none;
	}

	/* A sleeve: square, rounded, off the page by a shadow — and *lit* when it is
	   the album the strip is on, in the island's own accent (the serration's
	   colour, the one ambient surface every screen keeps). */
	.cover {
		position: relative;
		display: grid;
		place-items: center;
		aspect-ratio: 1;
		overflow: hidden;
		border-radius: 10px;
		background: var(--background);
		box-shadow:
			inset 0 0 0 1px var(--border),
			0 1px 2px oklch(0 0 0 / 0.07),
			0 10px 20px -14px oklch(0 0 0 / 0.5);
		transition:
			box-shadow 0.16s ease,
			transform 0.16s ease;
	}
	.cover img {
		display: block;
		width: 100%;
		height: 100%;
		object-fit: cover;
	}
	.shelf .open:hover .cover {
		transform: translateY(-2px);
		box-shadow:
			inset 0 0 0 1px var(--border),
			0 2px 4px oklch(0 0 0 / 0.08),
			0 16px 28px -16px oklch(0 0 0 / 0.55);
	}
	.shelf .open:active .cover {
		transform: translateY(0);
		box-shadow:
			inset 0 0 0 1px var(--border),
			0 1px 2px oklch(0 0 0 / 0.1);
	}
	.shelf .open:focus-visible {
		outline: none;
	}
	.shelf .open:focus-visible .cover {
		outline: 2px solid var(--focus);
		outline-offset: 2px;
	}
	.shelf li.on .cover {
		box-shadow:
			inset 0 0 0 1px var(--serration),
			0 0 0 2px color-mix(in srgb, var(--serration) 40%, transparent),
			0 10px 20px -14px oklch(0 0 0 / 0.5);
	}
	/* An album with no picture is still an album: the house's ink on the quiet
	   ground, and a record drawn in it — never a broken image box. */
	.blank {
		display: grid;
		place-items: center;
		color: color-mix(in srgb, var(--text-muted) 70%, transparent);
	}
	.blank svg {
		width: 2.6em;
		height: 2.6em;
	}
	/* …and the sleeve that is on wears its meter, in the accent, on a plate so
	   it reads over whatever art the album chose. */
	.mark {
		position: absolute;
		left: 0.5em;
		bottom: 0.5em;
		display: grid;
		place-items: center;
		width: 1.9em;
		height: 1.9em;
		border-radius: 999px;
		background: color-mix(in srgb, var(--background-body) 88%, transparent);
		box-shadow: 0 1px 3px oklch(0 0 0 / 0.3);
		color: var(--serration);
	}
	.mark svg {
		width: 1em;
		height: 1em;
	}
	.name {
		overflow: hidden;
		color: var(--text-bright);
		font-weight: 600;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.by,
	.count {
		overflow: hidden;
		color: var(--text-muted);
		font-size: 0.86em;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.foot {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 0.5em;
		margin-top: 0.25em;
	}
	/* A card that grew at the desk keeps its facts together under the name — a
	   count at one edge and its button at the other were two things a glance
	   had to travel between. */
	@media (min-width: 42rem) {
		.foot {
			justify-content: flex-start;
			gap: 0.7em;
		}
	}
	.why {
		color: var(--text-muted);
		font-size: 0.86em;
		line-height: 1.35;
	}

	/* ── the Play rail: one row per offer, its reason under it ───────────── */

	.rail {
		display: flex;
		flex-direction: column;
		gap: 0.55em;
	}
	.rail .open {
		display: grid;
		grid-template-columns: 3.6em minmax(0, 1fr);
		grid-template-rows: auto auto auto;
		grid-auto-flow: row;
		column-gap: 0.8em;
		align-items: center;
		max-width: 46em;
		padding: 0.55em 0.7em;
		border-radius: 10px;
		background: var(--background-alt);
		box-shadow: inset 0 0 0 1px var(--border);
		transition:
			box-shadow 0.16s ease,
			transform 0.16s ease;
	}
	.rail .open:hover {
		transform: translateY(-1px);
		box-shadow:
			inset 0 0 0 1px var(--border),
			0 10px 20px -16px oklch(0 0 0 / 0.5);
	}
	.rail .open:active {
		transform: translateY(0);
	}
	.rail li.on .open {
		box-shadow: inset 0 0 0 1px var(--serration);
	}
	.rail .cover {
		grid-row: 1 / span 3;
		border-radius: 6px;
		box-shadow: inset 0 0 0 1px var(--border);
	}
	.rail .cover:hover,
	.rail .open:hover .cover,
	.rail .open:active .cover {
		transform: none;
		box-shadow: inset 0 0 0 1px var(--border);
	}
	.rail li.on .cover {
		box-shadow: inset 0 0 0 1px var(--serration);
	}
	.rail .blank svg {
		width: 1.4em;
		height: 1.4em;
	}
	.rail .mark {
		left: 0.25em;
		bottom: 0.25em;
		width: 1.3em;
		height: 1.3em;
	}
	.rail .name {
		grid-column: 2;
	}
	.rail .by {
		grid-column: 2;
		font-size: 0.8em;
	}
	.rail .why {
		grid-column: 2;
		font-style: italic;
	}

	/* ── the drill's track list: number, title, length ───────────────────── */

	/* The album opened: a reading column of rows, one tap each. A row's grid is
	   the number, the title, the length — the album's own order down the page,
	   and the same three facts the filename could once only imply. */
	.songs {
		display: flex;
		flex-direction: column;
		max-width: 46em;
		margin: 0;
		padding: 0;
		list-style: none;
	}
	.songs li {
		border-top: 1px solid color-mix(in srgb, var(--border) 70%, transparent);
	}
	.songs li:first-child {
		border-top: 0;
	}
	.songs .song {
		display: grid;
		grid-template-columns: 1.9em minmax(0, 1fr) auto;
		align-items: center;
		gap: 0.7em;
		width: 100%;
		padding: 0.5em 0.4em;
		border: 0;
		border-radius: 8px;
		background: none;
		color: inherit;
		font: inherit;
		text-align: left;
		cursor: pointer;
		transition: background 0.12s ease;
	}
	.songs .song:hover {
		background: color-mix(in srgb, var(--text-muted) 9%, transparent);
	}
	.songs .song:active {
		background: color-mix(in srgb, var(--text-muted) 16%, transparent);
	}
	/* The number is the place in the album; the track that is on wears the
	   meter in the accent instead, which is the same mark a sleeve wears. */
	.songs .no {
		display: grid;
		place-items: center;
		color: var(--text-muted);
		font-size: 0.82em;
		font-variant-numeric: tabular-nums;
	}
	.songs .no svg {
		width: 0.95em;
		height: 0.95em;
	}
	.songs .title {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.songs .time {
		color: var(--text-muted);
		font-size: 0.8em;
		font-variant-numeric: tabular-nums;
	}
	.songs li.on .no {
		color: var(--serration);
	}
	.songs li.on .title {
		color: var(--text-bright);
		font-weight: 600;
	}
	.songs li.on {
		background: color-mix(in srgb, var(--serration) 7%, transparent);
	}

	/* ── the lists: a name, then its tracks, each moveable in place ──────── */

	.lists {
		display: flex;
		flex-direction: column;
		gap: 1em;
		margin: 0;
		padding: 0;
		list-style: none;
	}
	/* On a desk a list is a column of its own, so the rows stay a reading
	   measure instead of a sentence with its controls a screen away. */
	@media (min-width: 64rem) {
		.lists {
			display: block;
			column-count: 2;
			column-gap: 1.1em;
		}
		.lists > li {
			break-inside: avoid;
			margin-bottom: 1.1em;
		}
	}
	.lists > li {
		padding: 0.75em 0.85em 0.25em;
		border-radius: 10px;
		background: var(--background-alt);
		box-shadow: inset 0 0 0 1px var(--border);
	}
	.lists > li.on {
		box-shadow: inset 0 0 0 1px var(--serration);
	}
	.head {
		display: flex;
		align-items: center;
		gap: 0.5em;
	}
	.head .open {
		display: grid;
		gap: 0.1em;
		flex: 1;
		min-width: 0;
		padding: 0;
		border: 0;
		background: none;
		color: inherit;
		font: inherit;
		text-align: left;
		cursor: pointer;
	}
	.head .open:active {
		transform: none;
	}
	.head .name {
		font-size: 1.02em;
	}
	.drop {
		display: grid;
		place-items: center;
		flex: none;
		width: 2.1em;
		height: 2.1em;
		padding: 0;
		border: 0;
		border-radius: 999px;
		background: none;
		color: var(--text-muted);
		cursor: pointer;
	}
	.drop svg {
		width: 0.85em;
		height: 0.85em;
	}
	.drop:hover {
		color: var(--tone-bad, var(--text-bright));
		background: color-mix(in srgb, var(--tone-bad, var(--text-muted)) 12%, transparent);
	}
	.tracks {
		margin: 0.5em 0 0;
		padding: 0;
		list-style: none;
	}
	.tracks li {
		display: grid;
		grid-template-columns: 1.7em minmax(0, 1fr) auto;
		align-items: center;
		gap: 0.55em;
		padding: 0.25em 0;
		border-top: 1px solid color-mix(in srgb, var(--border) 75%, transparent);
	}
	.tracks li:first-child {
		border-top: 0;
	}
	.no {
		color: var(--text-muted);
		font-size: 0.8em;
		font-variant-numeric: tabular-nums;
		text-align: right;
	}
	.tracks .what {
		display: grid;
		min-width: 0;
	}
	.tracks .title,
	.tracks .album {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.tracks .album {
		color: var(--text-muted);
		font-size: 0.78em;
	}
	.tracks .missing .title {
		color: var(--text-muted);
		font-style: italic;
	}
	.moves {
		display: flex;
		flex: none;
		gap: 1px;
	}
	.moves button {
		display: grid;
		place-items: center;
		width: 2em;
		height: 2em;
		padding: 0;
		border: 0;
		border-radius: 6px;
		background: none;
		color: var(--text-muted);
		cursor: pointer;
		transition:
			color 0.12s ease,
			background 0.12s ease;
	}
	.moves button svg {
		width: 0.95em;
		height: 0.95em;
	}
	.moves button:hover:not(:disabled),
	.moves button:active:not(:disabled) {
		color: var(--text-bright);
		background: color-mix(in srgb, var(--text-muted) 14%, transparent);
	}
	.moves button:disabled {
		opacity: 0.3;
		cursor: default;
	}

	/* ── the now bar: the room's one player strip ─────────────────────────── */

	/* It does not float in the column and it does not scroll away: the page
	   scrolls, the strip stays at the island's bottom edge. Its top hairline is
	   **this track's** progress, so the strip's edge is the one place the
	   position in the *song* is drawn; the bottom pays the home indicator
	   (`env(safe-area-inset-bottom)`, the house's bottom discipline — `.doc`'s
	   mirror of the notch's top). */
	.now {
		position: relative;
		flex: none;
		background: var(--background);
		box-shadow: 0 -1px 0 0 var(--border);
	}
	.progress {
		position: absolute;
		inset: 0 0 auto;
		height: 2px;
		background: color-mix(in srgb, var(--border) 80%, transparent);
	}
	.progress i {
		display: block;
		height: 100%;
		background: var(--serration);
		transition: width 0.25s ease;
	}
	.strip {
		display: grid;
		grid-template-columns: auto minmax(0, 1fr) auto;
		grid-template-areas:
			"cover what at"
			"acts acts acts";
		align-items: center;
		gap: 0.5em 0.7em;
		max-width: var(--measure, 68em);
		margin: 0 auto;
		padding: 0.5em var(--pad, 1.15em) calc(0.5em + env(safe-area-inset-bottom, 0px));
	}
	/* The desk has the room for one row; the hand does not — four thumb-sized
	   transports on their own line is what makes them a target instead of four
	   glyphs in a corner. */
	@media (min-width: 42rem) {
		.strip {
			grid-template-columns: auto minmax(0, 1fr) auto auto;
			grid-template-areas: "cover what at acts";
			padding-inline: 1.15em;
		}
	}
	.now .cover {
		grid-area: cover;
		width: 2.6em;
		border-radius: 6px;
		background: var(--background-alt);
		box-shadow: inset 0 0 0 1px var(--border);
	}
	.now .blank svg {
		width: 1.2em;
		height: 1.2em;
	}
	.now .what {
		grid-area: what;
		display: grid;
		min-width: 0;
	}
	.now .what strong {
		overflow: hidden;
		color: var(--text-bright);
		font-size: 0.95em;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.now .what span {
		overflow: hidden;
		color: var(--text-muted);
		font-size: 0.82em;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	/* **The request, in flight** (§7.2): the echoed item stays the bar's, and the
	   thing the hand just asked for is said here until an echo confirms it. */
	.now .what .sending {
		color: var(--accent, var(--text-main));
		font-style: italic;
	}
	.at {
		grid-area: at;
		display: grid;
		gap: 0.05em;
		justify-items: end;
		color: var(--text-muted);
		font-size: 0.78em;
		font-variant-numeric: tabular-nums;
		line-height: 1.25;
		text-align: right;
		white-space: nowrap;
	}
	/* The track's own clock — the bar's live number, so it is the louder of the
	   two. */
	.at .clock {
		color: var(--text-main);
	}
	/* …and the album's or playlist's place, its own quieter line: a second fact,
	   never a second reading of the first (they were `1 / 9` and nothing else). */
	.at .place {
		color: color-mix(in srgb, var(--text-muted) 78%, transparent);
		font-size: 0.9em;
	}
	.acts {
		grid-area: acts;
		display: flex;
		align-items: center;
		justify-content: center;
		gap: 0.3em;
	}
	@media (min-width: 42rem) {
		.acts {
			justify-content: flex-end;
		}
	}
	/* Quiet at rest, ink under the finger: the transport's own weight is the
	   hand's, never a row of coloured buttons. */
	.acts button {
		display: grid;
		place-items: center;
		width: 2.4em;
		height: 2.4em;
		padding: 0;
		border: 0;
		border-radius: 999px;
		background: none;
		color: var(--text-muted);
		cursor: pointer;
		transition:
			color 0.12s ease,
			background 0.12s ease,
			transform 0.12s ease;
	}
	.acts button svg {
		width: 1.4em;
		height: 1.4em;
	}
	.acts button:hover:not(:disabled) {
		color: var(--text-bright);
		background: color-mix(in srgb, var(--text-muted) 12%, transparent);
	}
	.acts button:active:not(:disabled) {
		color: var(--text-bright);
		background: color-mix(in srgb, var(--text-muted) 22%, transparent);
		transform: scale(0.92);
	}
	.acts button:disabled {
		opacity: 0.28;
		cursor: default;
	}
	/* The one control that is always ink: play/pause. */
	.acts .main {
		color: var(--text-main);
	}
	.acts .main svg {
		width: 1.55em;
		height: 1.55em;
	}
</style>
