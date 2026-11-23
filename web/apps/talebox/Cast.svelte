<script>
	/**
	 * **A hand's one act** (`docs/vidni.md` §2, §3, §5.7, §7.2): "play this on
	 * the screen", a picker of the screens that are up, and — once cast — the
	 * screen's own bar and the transport that writes intents at it. It lives in
	 * the shell, beside the one sound, because that is the surface that already
	 * names a record (`@stores/sound`) and now the queue (`@stores/queue`): a
	 * record's cast and an album's `load` are the same act, and the queue makes
	 * it a session.
	 *
	 * **The picker is not a directory read.** There is no member-visible device
	 * list in this tree; a screen makes itself pickable by echoing its `stage`
	 * row (`@stores/screens::screens$`, the box's own freshness window). A device
	 * left in the list since made a hand is still offered — a pose replicates to
	 * nobody — so the *named device* refuses it and the sentence says so. A name
	 * a hand gave it (§7.4) is what the row says, else the device id.
	 *
	 * **A cast now carries a session** (§7.2): when the hand has a queue (rilti
	 * playing an album or a playlist) the act writes `load`, and the screen plays
	 * item `index`; with only a record held it writes `play`, exactly as A did.
	 * **Casting moves the sound, and the hand is a remote while it is attached**
	 * (§7.2): the hand's own element pauses and the panel becomes the screen's bar
	 * — the name, `2 of 9`, the item's title, the screen's clock
	 * (`m:ss / m:ss`), playing or paused — and every transport press here writes
	 * one intent (`play`/`pause`/`skip`), never a local move. **There is no
	 * mirror**: attaching is the relationship, and one press **detaches** — the
	 * bar is the hand's own again and the screen plays on behind a quiet chip —
	 * while **Take it with me** adopts the session at the echo's position and
	 * leaves the screen.
	 *
	 * **The hand is authoritative for *what* and the screen for *where*** (§7.2):
	 * `@stores/screens` compares the echo with the hand's expectation and writes
	 * one `seek` past ~1.5 s; this panel only reads. The last drift is on the
	 * strip as a hook (`data-cast-drift`), because a picture cannot say it.
	 *
	 * **The hand is told when it loses the screen** (§7.4): it holds the cue row it
	 * wrote (`@stores/screens::claim`), and a hand's act from another device
	 * after its own word is "Another hand took the screen." — said here, in the
	 * place it asked, because a hand's own act answered is not a notification.
	 */
	import { onDestroy } from "svelte";
	import { sound } from "@stores/sound";
	import { pose$ } from "@stores/pose";
	import { attached$, queue$ } from "@stores/queue";
	import {
		attach,
		cast,
		claim,
		claimed$,
		detach,
		drop_nomination,
		holders$,
		me,
		nominate,
		nomination$,
		refresh_screens,
		screens$,
		take_with_me,
		watch_holders,
	} from "@stores/screens";
	import { cast_of, subject_act, word_of } from "./stage.js";
	import { subject$ } from "@stores/subject";
	import { chip_of, dismissable_of, home_said_of, strip_of } from "./cue.js";
	import { session_of } from "./session.js";
	import { clean_code, code_from_search, device_name, pair_payload } from "./pair.js";
	import { hand_key, sign_with } from "./keys.js";

	/** The screen this hand most recently cast to, and the release of its row. */
	let device = "";
	let releasing = null;
	/** "" — the picker; otherwise the sentence the hand is owed. */
	let open = false;
	let said = "";
	let busy = false;
	/** **The one-time name prompt** (§7.4's first half): shown when a hand first
	 *  casts at a screen that has no name yet, defaulted to its device id. */
	let naming = false;
	let name_in = "";
	/** **Pair a screen** (§7.9): the code field, and one sentence the box's own
	 *  answer fills — `Not on this box`, `expired`, or `paired`.
	 */
	let pairing = false;
	let pair_code = "";
	let pair_said = "";

	$: hand = $pose$ === "hand";
	$: held = !!$sound.src;
	$: attached = !!device && $attached$ === device;
	// **A record nominated on its own surface** (`docs/vidni.md` §7.12): the
	// picker is the entry point, so this panel opens on the nomination and a
	// press on a screen casts *that* record — the person chose it where it lives,
	// and a panel may not offer to present something nobody chose (§7.10.1).
	$: nom = $nomination$;
	$: deed = nom ? (nom.session ? { act: "load", said: "plays the album's pictures, one after another" } : cast_of(nom.kind)) : null;
	// **What the surface under this act is showing** (§7.12): the subject its
	// mounted surface published — the note page's note, kurji's viewer's picture,
	// an open album as a reel, a note body's strip's record. The corner act
	// presents *this*; the per-item buttons are gone.
	$: subject = $subject$;
	$: subject_deed = subject ? subject_act(subject) : null;
	// the sentence the press promises, out of the same function the picker's line
	// uses: a reel "plays the album's pictures", a record its kind's own deed
	$: subject_said = subject
		? subject.session
			? "plays the album's pictures, one after another"
			: cast_of(subject.kind).said
		: "";
	// …and the record the shell's one element is holding, whose Present acts on
	// it: its own sentence, out of the same function the record's surface used.
	$: held_deed = cast_of($sound.kind || "audio");
	// **the sentence names the button it belongs to** (§7.12): a sound is the bed,
	// and its cast is `Play this` (a `present` of a sound is the one thing the
	// stage refuses, below). Since the panel says one line of state (§7.13) this
	// is the row's own `title` — the promise rides the press it is about, instead
	// of a third sentence under a strip that already says where the hand is.
	$: held_line = `${held_deed.act === "play" ? "Play this" : "Present"}: it ${held_deed.said}.`;
	// **Row 2's one record, and its verb** (§7.13, §7.2). A hand may hold two
	// things at once — the record the shell's element holds, and a queue — so the
	// row says **one**: the queue's session when the element is carrying *the
	// queue's own item* (the id the queue handed `play`, which is `departure`'s
	// own equality, `@stores/queue`), or when the element holds nothing and a
	// queue is still there; otherwise the record the element holds, in the verb
	// `stage.js::cast_of` says its kind is. So a note held in the palm is
	// `Present` even while an album is queued behind it, and an album just
	// started is `Play this` — never both at once for one thing.
	$: session = $queue$ ? session_of($queue$) : null;
	$: queue_item = session ? session.items[session.index] : null;
	$: in_queue = held && !!queue_item && String($sound.id) === String(queue_item.id);
	$: cast_act = in_queue || (!held && session) ? "play" : held ? held_deed.act : null;
	$: cast_line = held && !in_queue ? held_line : "Play this: it plays the hand's queue on the screen.";
	// **what a pin would pin this screen to** (§7.5): the record the surface under
	// the hand is showing, else the record a surface nominated, else the reel the
	// hand's queue is holding (a photo frame's slideshow), else the record the
	// shell's one element holds — and *the gear* when nothing is held, which is
	// the one-press way back to "no pin"
	$: pin_home = (() => {
		if (subject)
			return subject.session
				? { session: subject.session }
				: { record: subject.record, kind: subject.kind, title: subject.title || subject.record };
		if (nom) return { record: nom.record, kind: nom.kind, title: nom.title || nom.record };
		const reel = $queue$?.kind === "reel" ? session_of($queue$) : null;
		if (reel) return { session: reel };
		if ($sound.id)
			return { record: $sound.id, kind: $sound.kind || "", title: $sound.title || $sound.id };
		return "gear";
	})();
	$: pin_words =
		typeof pin_home === "string"
			? "the gear"
			: pin_home.session
				? pin_home.session.title || "the reel"
				: pin_home.title || pin_home.record;
	// **The live strip** (`docs/vidni.md` §7.7): the screen's own echo, read as
	// the name (or the device id), the clock, whether it is playing — and, with
	// the cue's session, the item's title and the session's place.
	$: strip = strip_of(device, $claimed$?.stage, $claimed$?.session ? { session: $claimed$.session } : null);
	// **The detached hand's chip** (§7.2): the screen is still playing, so its
	// name, its item and one word that re-attaches are kept in the corner.
	$: chip = chip_of(device, $claimed$?.stage, $claimed$?.session ? { session: $claimed$.session } : null);
	$: drift = $claimed$?.drift;
	// **Is there anything up for a `Dismiss` to take down?** (§7.3): the echo's
	// own `present`, minus the one case a hand's dismiss is refused — a pin, which
	// is the screen's home and not a cast (§7.5). `cue.js::dismissable_of` is the
	// whole rule.
	$: dismissable = dismissable_of($claimed$?.stage);
	// **who holds each screen the picker lists** (§7.4) — one cue row per screen,
	// read only while the list is open, so a second hand sees `held by <who>` and
	// takes over with one press (a later `at`, which is the picker's own row)
	$: watch_holders(open && !device ? $screens$.map((row) => row.device) : []);
	// A hand is the only pose with this act; everything else the panel holds goes
	// with it. A hand with nothing held may still be *watching* a screen, so the
	// held record is the panel's joy, not its reason to exist.
	$: if (!hand) close();

	/** **A nomination opens this panel** (§7.12): the record's surface pressed
	 *  *Present on…*, and this is the one picker. Attached to a screen already,
	 *  the act goes there without a question — §7.10.1's rule is the card's `⋯`
	 *  for *which* screen, not a second question asked of every picture. */
	let seen_nom = null;
	$: if (nom && nom !== seen_nom) {
		seen_nom = nom;
		want_nominated(nom);
	}

	function want_nominated(want) {
		if (device) {
			send_named(want).then((ok) => ok && drop_nomination());
			return;
		}
		refresh_screens();
		open = true;
	}

	/** **The corner act, and what it knows** (§7.12). One press sends the subject
	 *  the surface published to the screen this hand was last on — the bar is
	 *  already that screen's (`device`) — or, with no screen yet, opens the
	 *  picker *on the subject* so the one question left is which screen. A press
	 *  with no subject falls back to the panel, which is the old road and still
	 *  the only thing a hand holding nothing needs.
	 */
	function act_press() {
		if (pressed_long) {
			pressed_long = false;
			return;
		}
		// **the one disc is the panel's door too**: a press with the card up puts
		// it away (the owner, 2026-11-25: *"i can't close it no matter which button
		// I touch"*). Before this there were **two** controls in the corner — the
		// disc and a chevron beside it — both about casting, which the owner met as
		// *"why are there 2 buttons doing the same thing"*. The hold already opens
		// the panel, so the chevron was a second door to one room; it is gone.
		if (open) {
			open = false;
			said = "";
			return;
		}
		if (!subject) {
			panel();
			return;
		}
		if (device) {
			send_subject(subject);
			return;
		}
		nominate(subject);
		refresh_screens();
		open = true;
	}

	/** **The full panel** — the questions a press did not answer: which screen,
	 *  how (once / pin / slideshow), and the bed's transport. A long-press on the
	 *  act opens it, and so does a press with nothing to present. */
	function panel() {
		if (open) {
			open = false;
			said = "";
			return;
		}
		refresh_screens();
		open = true;
	}

	/** Escape puts the card away too (`Shell.svelte` owns Escape for the launcher
	 *  and the search, so this is its own listener and it only claims the key
	 *  while the card is up and no field has it). */
	function cast_key(e) {
		if (!open || e.key !== "Escape") return;
		const tag = e.target?.tagName?.toLowerCase?.() ?? "";
		if (tag === "input" || tag === "textarea") return;
		e.preventDefault();
		open = false;
		said = "";
	}

	/** The act's press can become a **hold** (§7.12): half a second and the
	 *  panel opens; the click that follows is the press's own and is swallowed. */
	let hold_timer = 0;
	let pressed_long = false;
	function act_down() {
		clearTimeout(hold_timer);
		pressed_long = false;
		hold_timer = setTimeout(() => {
			pressed_long = true;
			panel();
		}, 500);
	}
	function act_up() {
		clearTimeout(hold_timer);
	}

	/** One subject sent to this hand's screen — the verb
	 *  `stage.js::subject_act` says its shape is: a `load` for a reel, else the
	 *  kind's own `play`/`present`. */
	function send_subject(want) {
		if (want.session) return send("load", { session: want.session });
		return send_named(want);
	}

	/** The line under the picker: the screen's own answer first, then who has it.
	 *  **A refusal is the screen's or this device's**, and they are two sentences
	 *  (§2): the device named is the one that answers. A `refused` row that names a
	 *  presentation is a **screen** saying it will not show that one over the
	 *  music (§7.3); anything else is a device that is a hand, which refuses every
	 *  cue it is sent. */
	/** **One line of state** (§7.13) — the screen's answer, never a restatement of
	 *  the strip: `Playing on <device>` was the strip's own name said twice, so the
	 *  panel says a sentence only when it has one (a takeover, a holder, a
	 *  refusal). Where the screen is, and what it is playing, is the strip. */
	$: status = $claimed$
		? $claimed$.taken
			? "Another hand took the screen."
			: $claimed$.held_by
				? `Held by ${$claimed$.held_by} — a press takes it over.`
				: $claimed$.row?.verb === "refused"
				? $claimed$.row.present
					? "The screen won't show that one over the music — cast it with Play."
					: "This device is a hand — nothing was sent."
				: ""
		: "";
	/** …and the one case the strip cannot say it: a screen picked a moment ago
	 *  whose first echo has not landed yet. */
	$: state = status || (attached && !strip ? `Playing on ${name_in || device}` : "");

	function close() {
		releasing?.();
		releasing = null;
		device = "";
		open = false;
		said = "";
		naming = false;
		pairing = false;
		pair_code = "";
		pair_said = "";
		// leaving the screen is letting go of its bar
		detach();
	}

	onDestroy(close);

	/** One write to the chosen screen. A failed write is said, never swallowed. */
	async function send(verb, extra = {}) {
		if (!device) return false;
		busy = true;
		try {
			await cast(device, verb, extra);
			said = "";
			return true;
		} catch (e) {
			said = e?.message ?? "The box wouldn't take that.";
			return false;
		} finally {
			busy = false;
		}
	}

	/** **Cast one nominated record** — the verb `stage.js::cast_of` says its kind
	 *  is: a `play` for the bed (music takes the music's place, §7.3), a `present`
	 *  for everything the stage draws over it. The wire is unchanged: these are
	 *  C's own two verbs, and the record is the field each already carries. */
	function send_named(want) {
		if (want.session) return send("load", { session: want.session });
		const act = cast_of(want.kind).act;
		return act === "play"
			? send("play", { record: want.record, kind: want.kind })
			: send("present", { present: want.record, kind: want.kind });
	}

	/** **Send what the hand is holding**: the queue as a session when there is
	 *  one (§7.2), else the single record A's act sent. */
	function send_current() {
		const session = $queue$ ? session_of($queue$) : null;
		if (session) return send("load", { session });
		return send("play", {
			record: $sound.id || "",
			// the hand's believed kind — a hint the screen gates against the
			// record's fetched probe (`docs/vidni.md` §4)
			kind: $sound.kind || "audio",
		});
	}

	/** Cast to a screen, start watching its row, and ask for a name if nobody
	 *  has named it yet (§7.4). **A nomination changes what the cast is, not
	 *  where it goes** (§7.12): the same press that would play the hand's queue
	 *  presents the picture the person chose, and the nomination is spent. */
	function pick(next, { play = true, ask_name = true } = {}) {
		const row = $screens$.find((r) => r.device === next);
		const want = nom;
		close();
		device = next;
		releasing = claim(next);
		open = true;
		name_in = row?.name || next;
		naming = ask_name && (!row?.name || row.name === next);
		// **A cast starts attached** (§7.2): the hand's bar is the screen's from
		// here, and its own element goes quiet.
		attach(next);
		if (!play) return;
		if (want) send_named(want).then((ok) => ok && drop_nomination());
		else send_current();
	}

	/**
	 * **Pin this screen to what the hand is holding** (§7.5) — a pin is a hand's
	 * act for the reason a name is: a screen has no input. The press picks the
	 * screen (so the strip and its `home:` line are where the person lands),
	 * writes the `pin` cue, and casts nothing: a pin is what a screen does when
	 * nobody is casting, not a cast. Pinning *the gear* is the way back to no pin,
	 * which is why the button says what it will pin.
	 */
	async function pin_screen(next) {
		const home = pin_home;
		pick(next, { play: false, ask_name: false });
		await send("pin", { home });
		drop_nomination();
	}

	/** **Release to its home** (§7.5, §7.6) — whatever is cast comes off and the
	 *  screen lands on its home: the pin, or the gear. */
	function release_home() {
		return send("release");
	}

	/** Back to the list of screens that are up, keeping nothing. */
	function another() {
		releasing?.();
		releasing = null;
		device = "";
		said = "";
		naming = false;
		detach();
		refresh_screens();
		open = true;
	}

	/** **C's two acts** (§7.3): show the held record *over* the screen's music — a
	 *  note, a picture or a video — or take down what is up. The channel is the
	 *  record's own kind's (the screen gates it against the probe), so the only
	 *  thing this panel decides is *which record*. */
	function present_here() {
		return send("present", { present: $sound.id || "", kind: $sound.kind || "" });
	}
	function dismiss() {
		return send("dismiss", { present: $claimed$?.stage?.present?.record || "" });
	}

	function toggle() {
		// closing the panel is not letting go of the screen: the cast stands, and
		// the bar and the chip keep drawing it
		if (open) {
			open = false;
			// a nomination is spent by a press or not at all — closing the picker
			// over it is the person not casting (§7.12)
			drop_nomination();
			return;
		}
		said = "";
		// The picker opens on the box's latest answer, not last minute's.
		refresh_screens();
		open = true;
	}

	/** What a picker row says a screen is showing, in the row's own words (a
	 *  `stage` row: `playing` and the element's clock). */
	const shown = (row) =>
		row.playing ? "playing" : row.position > 0 ? "paused" : "nothing playing";

	/** The row's name, or its id — a screen a hand has named is that name. */
	const name_of = (row) => row.name || row.device;

	/** **The transport writes intents** (§7.2): pause when the echo says the
	 *  screen is playing, play (resume) when it says it is paused. */
	function toggle_remote() {
		return send(strip?.playing ? "pause" : "play");
	}

	/** **Detach** (§7.2) — one press: the bar is the hand's own again and the
	 *  screen plays on. Its sibling **Attach** is the same press in the same place
	 *  once the hand is detached, and the chip in the corner says it a second way
	 *  because a corner is where a hand looks without opening anything. */
	function detach_here() {
		detach();
	}
	function detach_toggle() {
		if (attached) detach_here();
		else attach_here();
	}

	/** **Attach** (§7.2) — the chip's one press: the bar becomes the screen's
	 *  again and the hand's own sound goes quiet. */
	function attach_here() {
		attach(device);
	}

	/** **A field that exists only to be typed into takes the focus when it opens**
	 *  (§7.13, the owner's report 2026-11-25: *i can't type on the pair text input
	 *  or on the name input*). The pointer reaches it now (`shell.scss`'s `#chrome`
	 *  list — the panel is mounted inside a layer that is transparent to the
	 *  pointer); a person who opened the row should not have to press it twice. */
	function focus_here(node) {
		node.focus();
		node.select?.();
	}

	/** **Take it with me** (§7.2): the hand adopts the session at the echo's
	 *  position and leaves the screen behind. */
	async function take_here() {
		busy = true;
		try {
			await take_with_me();
			close();
		} catch (e) {
			said = e?.message ?? "The music wouldn't come along.";
		} finally {
			busy = false;
		}
	}

	/** Name the screen: the cue is the hand's, the `stage` row's one writer (the
	 *  screen) carries it, and the strip and the picker read it. */
	function save_name() {
		const value = (name_in || "").trim() || device;
		naming = false;
		return send("name", { name: value });
	}

	/** **§7.10's second way out** — a hand asks a screen to become a hand again.
	 *  It is one `pose` cue addressed to that device, and **the device writes
	 *  its own word when it hears it**: the hand only asks (a pose replicates to
	 *  nobody, so the box could not promise anything else). Revocation —
	 *  *Forget this screen* — is G's (§7.9) and is deliberately not here. */
	async function ask_pose(target) {
		if (!target) return;
		busy = true;
		try {
			await cast(target, "pose", { pose: "hand" });
			said = "";
		} catch (e) {
			said = e?.message ?? "The box wouldn't take that.";
		} finally {
			busy = false;
		}
	}

	/** One JSON answer, refusal and all — a door's sentence is the body, so it
	 *  is read before anything is decided. */
	async function post(path, body, method = "POST") {
		const r = await fetch(path, {
			method,
			credentials: "same-origin",
			headers: body === null ? {} : { "content-type": "application/json" },
			body: body === null ? undefined : JSON.stringify(body),
		});
		const text = await r.text();
		let parsed = text;
		try {
			parsed = text ? JSON.parse(text) : null;
		} catch {
			// a refusal is a plain sentence, and it stays one
		}
		return { status: r.status, ok: r.ok, body: parsed };
	}

	const sentence_of = (answer) => {
		if (typeof answer.body === "string" && answer.body) return answer.body;
		if (answer.body && typeof answer.body.why === "string") return answer.body.why;
		return `The box answered ${answer.status}.`;
	};

	/**
	 * **Pair a screen** (§7.9) — the hand's half, and the whole reason a
	 * television never needs a keyboard.
	 *
	 * The code is read from the wall, the box says which key it is bound to,
	 * and the hand signs `{device_pub, name, at}` with its own key. That key
	 * enrols through the door a login already uses, so `only a family member's
	 * signature approves` is a fact about the roster and not about a cookie.
	 */
	async function approve_screen() {
		const code = clean_code(pair_code);
		if (!code) {
			pair_said = "Six characters, from the screen.";
			return;
		}
		busy = true;
		pair_said = "";
		try {
			const facts = await post(`/auth/pair/${code}`, null, "GET");
			if (!facts.ok) throw new Error(sentence_of(facts));
			const key = await hand_key();
			const enrolled = await post("/auth/user/device", { key: key.public });
			if (!enrolled.ok) throw new Error(sentence_of(enrolled));
			const at = Date.now();
			const payload = pair_payload(facts.body.device_pub, facts.body.name ?? "", at);
			const sig = await sign_with(key, payload);
			const approved = await post(`/auth/pair/${code}/approve`, {
				at,
				by: key.public,
				sig,
			});
			if (!approved.ok) throw new Error(sentence_of(approved));
			const name = facts.body.name || device_name(facts.body.device_pub);
			pair_said = `Paired${name ? ` ${name}` : ""}. The screen will join your screens in a moment.`;
			pairing = false;
			pair_code = "";
		} catch (e) {
			pair_said = e?.message ?? "The box wouldn't take that.";
		} finally {
			busy = false;
		}
	}

	/** **Forget this screen** (§7.9, §7.10 item 3): the roster forgets the
	 *  key its session names, and the screen is nobody at its next request — on
	 *  every slepau at once, while this hand stays signed in. */
	async function forget_screen(target) {
		if (!target) return;
		busy = true;
		try {
			const answer = await post("/auth/user/device/forget", { device: target });
			if (!answer.ok) throw new Error(sentence_of(answer));
			pair_said = `${target} forgotten. It will ask for a code again.`;
			refresh_screens();
		} catch (e) {
			said = e?.message ?? "The box wouldn't forget that screen.";
		} finally {
			busy = false;
		}
	}

	function open_pairing() {
		pairing = true;
		pair_said = "";
		pair_code = code_from_search();
	}

	function pair_key(e) {
		if (e.key === "Enter") approve_screen();
	}

	function name_key(e) {
		if (e.key === "Enter") save_name();
	}

	async function stop() {
		await send("stop");
		close();
	}
</script>

<svelte:window on:keydown={cast_key} />

{#if hand}
	<div class="cast" class:open>
		<button
			class="act"
			aria-label="Present what you are looking at"
			title={subject
				? `Present ${subject.title || "this"} on the screen — it ${subject_said}`
				: "Play on the screen"}
			data-cast-subject
			data-cast-subject-record={subject?.record ?? ""}
			data-cast-subject-kind={subject?.kind ?? ""}
			data-cast-subject-title={subject?.title ?? ""}
			data-cast-subject-act={subject_deed ?? ""}
			data-cast-subject-said={subject_said}
			on:pointerdown={act_down}
			on:pointerup={act_up}
			on:pointercancel={act_up}
			on:pointerleave={act_up}
			on:click={act_press}
		>
			<!-- one screen, one arrow going into it -->
			<svg viewBox="0 0 24 24" aria-hidden="true">
				<path d="M3 5h18v12H3zM8 21h8" />
				<path class="in" d="M9 9.5 12 12l-3 2.5" />
			</svg>
		</button>
		<!-- **The detached hand's quiet chip** (§7.2): the screen is still
		     playing and its bar is not the hand's, so the chip says who and what,
		     and is itself the one press that attaches again. -->
		{#if !attached && chip}
			<button
				class="chip"
				data-cast-chip
				data-cast-attach
				title="Attach this hand to the screen"
				on:click={attach_here}
			>
				<span class="who" data-cast-chip-name>{chip.name}</span>
				<span class="what" data-cast-chip-what>{chip.doing}</span>
				{#if chip.title}<span class="title" data-cast-chip-title>{chip.title}</span>{/if}
				<span class="do">{chip.act}</span>
			</button>
		{/if}
		{#if open}
			<div class="picker">
				{#if device}
					<!-- **Three rows, one true thing each** (§7.13): the bed's transport, the
					     one record the hand holds (or the `Dismiss` that takes what is up
					     down), and the rare acts behind one quiet press. Detached is the same
					     shape with the transport row absent — the hand's bar is its own again
					     (§7.2), so there is no screen transport to press. -->
					{#if attached}
						{#if state}<p class="line" data-cast-status>{state}</p>{/if}
						<!-- the screen's own echo: its name (or the device id), the item's
						     place and title, its clock, and whether it is playing (§7.7) -->
						{#if strip}
							<p
								class="strip"
								data-cast-strip
								data-cast-drift={drift == null ? "" : Number(drift).toFixed(2)}
								data-cast-corrections={$claimed$?.corrections ?? 0}
								data-cast-index={$claimed$?.stage ? $claimed$.stage.index + 1 : ""}
								data-cast-session={$claimed$?.stage?.session ?? ""}
								data-cast-over={$claimed$?.stage?.present?.record ?? ""}
								data-cast-home={strip.home_said}
								data-cast-pending={$claimed$?.pending?.verb ?? ""}
								data-cast-pending-title={$claimed$?.pending?.title ?? ""}
							>
								<span class="who" data-cast-name>{strip.name}</span>
								{#if strip.place}<span class="place" data-cast-place>{strip.place}</span>{/if}
								<span class="clock" data-cast-clock>{strip.clock}</span>
								<span class="what" data-cast-what>{strip.said}</span>
								{#if strip.over_said}
									<!-- **what is up over the bed, off the echo** (§7.3, §7.12): the
									     screen's own `present` row, never the hand's request -->
									<span class="over" data-cast-over-said>{strip.over_said}</span>
								{/if}
								{#if strip.error_said}
									<!-- **why nothing played** (§7.6): the echo's `error`, one word from
									     the closed set, as a sentence — and it stays readable after the
									     room fades home, because it is why the room is home -->
									<span class="error" data-cast-error-said>{strip.error_said}</span>
								{/if}
								<!-- **where a released screen lands** (§7.5): the echo's own `home` -->
								<span class="home" data-cast-home-said>{strip.home_said}</span>
								{#if strip.title}<span class="title" data-cast-title>{strip.title}</span>{/if}
								{#if $claimed$?.pending}
									<span class="sending" data-cast-sending
										>{$claimed$.pending.title
											? `sending ${$claimed$.pending.title}…`
											: "sending…"}</span
									>
								{/if}
							</p>
						{/if}
						{#if naming}
							<div class="name">
								<input
									data-cast-name-input
									bind:value={name_in}
									on:keydown={name_key}
									use:focus_here
									aria-label="Name this screen"
									placeholder="Name this screen"
								/>
								<button data-cast-name-save on:click={save_name}>Name</button>
							</div>
						{/if}
						{#if said}<p class="said">{said}</p>{/if}
						<!-- **Row 1 — the bed's transport**, and nothing else (§7.13): the
						     same three presses a screen's own hairline wears (§7.3), writing
						     intents and never a local move (§7.2). -->
						<div class="acts">
							<button data-cast-toggle on:click={toggle_remote} disabled={busy}>
								{strip?.playing ? "Pause" : "Play"}
							</button>
							<button data-cast-skip on:click={() => send("skip")} disabled={busy}>Skip</button>
							<button on:click={stop} disabled={busy}>Stop</button>
						</div>
					{:else}
						<!-- detached: the chip above is the state, and the panel is the same
						     three rows without the bed's — C's two channels are still one
						     press away, and so is the way back (§7.2) -->
						<p class="line" data-cast-status data-cast-detached
							>{status || "Detached — the screen keeps playing."}</p
						>
						{#if said}<p class="said">{said}</p>{/if}
					{/if}
					<!-- **Row 2 — the one record the hand is holding**, and the one thing
					     that takes down what is up (§7.13). The record's press is **one**
					     button because `stage.js::cast_of` already decides its verb (§7.12)
					     — a sound is `Play this`, everything a screen draws is `Present` —
					     so `Play this` and `Present` can no longer stand side by side. And
					     `Dismiss` joins it **only when the echo says there is something to
					     take down** (§7.3: a `dismiss` with nothing up is a press that
					     answers nothing), which is the same place and one press. It is not
					     the *same* act as the record's — a hand may put a picture up while
					     a note is on the screen — so the two stand together and neither
					     replaces the other. -->
					{#if cast_act || dismissable}
						<div class="acts">
							{#if cast_act === "present"}
								<button data-cast-present title={cast_line} on:click={present_here} disabled={busy}
									>Present</button
								>
							{:else if cast_act === "play"}
								<button data-cast-play title={cast_line} on:click={send_current} disabled={busy}
									>Play this</button
								>
							{/if}
							{#if dismissable}
								<button
									data-cast-dismiss
									title={strip?.over_said || "Take what is up on the screen down"}
									on:click={dismiss}
									disabled={busy}>Dismiss</button
								>
							{/if}
						</div>
					{/if}
					<!-- **Row 3 — the rare acts, behind one quiet press** (§7.13): detaching
					     (or attaching again), carrying the session out, releasing the screen to
					     its home, and going to another screen. `Take it with me` is not the
					     detach toggle written twice: detaching leaves the screen playing what
					     it was (§7.2), and taking it *moves* the session into the palm (§7.2,
					     §7.3) — one is the relationship, the other is the music. -->
					<details class="rare" data-cast-more>
						<summary title="Detach, take it with me, release, another screen"
							>More…</summary
						>
						<div class="acts">
							<button data-cast-detach on:click={detach_toggle} disabled={busy}
								>{attached ? "Detach" : "Attach"}</button
							>
							<button data-cast-take on:click={take_here} disabled={busy || !chip}>
								Take it with me
							</button>
							<!-- **Release to its home** (§7.5): the cast comes off and the screen
							     lands on the pin a hand set, or on the gear -->
							<button data-cast-release on:click={release_home} disabled={busy}>
								Release to its home
							</button>
							<button class="another" on:click={another}>Another screen…</button>
						</div>
					</details>
				{:else}
					{#if nom}
						<!-- **The nominated record, named where the choice is made**
						     (§7.12): what it is, and the one sentence its kind promises —
						     `cast_of`'s, the same words the record's own button wore. -->
						<p class="line" data-cast-nomination>
							Present <span class="title" data-cast-nomination-title
								>{nom.title || nom.record}</span
							> (<span data-cast-nomination-kind>{nom.session ? "a slideshow" : word_of(nom.kind)}</span>) on the
							screen… it {deed.said}.
						</p>
					{:else}
						<p class="line">Play on the screen…</p>
					{/if}
					{#if said}<p class="said">{said}</p>{/if}
					<!-- **Pair a screen** (§7.9): the one thing a television cannot do
					     for itself. The field is an ordinary input because this is a
					     hand — the whole point is that the six characters are typed
					     where there is a keyboard. -->
					{#if pairing}
						<div class="name" data-cast-pairing>
							<input
								data-cast-pair-input
								bind:value={pair_code}
								on:keydown={pair_key}
								use:focus_here
								maxlength="9"
								autocapitalize="characters"
								autocomplete="off"
								spellcheck="false"
								aria-label="The six characters on the screen"
								placeholder="Six characters"
							/>
							<button data-cast-pair-approve on:click={approve_screen} disabled={busy}
								>Approve</button
							>
						</div>
					{:else}
						<button class="pair-act" data-cast-pair on:click={open_pairing} disabled={busy}
							>Pair a screen…</button
						>
					{/if}
					{#if pair_said}
						<p class="said" data-cast-pair-said>{pair_said}</p>
					{/if}
					{#each $screens$ as row (row.device)}
						<!-- **The screen's row** (§7.10): pick it to play on it, ask it to
						     become a hand again, or forget it. *Forget this screen* is
						     §7.9's revocation, at the seam slice D built. -->
						<div class="screen-row" data-cast-screen={row.device}>
							<button class="screen" on:click={() => pick(row.device)}>
								<span class="name">{name_of(row)}</span>
								<span class="what">{shown(row)}</span>
								<!-- **the screen's home** (§7.5) and **who holds it** (§7.4):
								     `home: the gear` / `home: Shopping list`, and the hand that
								     wrote the last intent while its hold is live -->
								<span class="home" data-cast-row-home>{home_said_of(row.home)}</span>
								{#if $holders$[row.device] && $holders$[row.device] !== me()}
									<span class="held" data-cast-held
										>held by {$holders$[row.device]}</span
									>
								{/if}
							</button>
							<!-- **The row's own three presses**, on one line under the state and
							     right-aligned (§7.13): a screen's name, what it is doing and its
							     home are the row's business, and its acts are a line of their own
							     rather than buttons threading through the words. -->
							<div class="row-acts">
								<!-- **Pin this screen to what the hand holds** (§7.5): one press,
							     no cast — a pin is what the screen does when nobody is casting.
							     With nothing held the press pins *the gear*, which is the way
							     back to no pin. -->
							<button
								class="pin"
								data-cast-pin
								title={`Pin this screen to ${pin_words}`}
								on:click={() => pin_screen(row.device)}
								disabled={busy}
							>Pin</button
							>
							<button
								class="pose"
								data-cast-pose
								title="Make this screen a hand again"
								on:click={() => ask_pose(row.device)}
								disabled={busy}
							>Switch to hand</button
							>
							<!-- **Forget this screen** (§7.9, §7.10 item 3): the roster
							     forgets the key the screen's session names, so the screen
							     drops back to the pairing pose at its next request — and
							     this hand stays signed in. -->
							<button
								class="forget"
								data-cast-forget
								title="Forget this screen — it will ask for a code again"
								on:click={() => forget_screen(row.device)}
								disabled={busy}
								>Forget</button
								>
							</div>
						</div>
					{:else}
						<p class="said">No screen is up. Turn one on and it will say so here.</p>
					{/each}
				{/if}
			</div>
		{/if}
	</div>
{/if}

<style>
	/* A hand's corner: one act, and the picker it opens. Fixed, because the
	   shell's corner stack is the launcher's and a hand is not always in it. */
	.cast {
		position: fixed;
		right: 1.2rem;
		bottom: 1.2rem;
		z-index: 30;
		display: flex;
		flex-direction: column;
		align-items: flex-end;
		gap: 0.7rem;
	}

	.act {
		width: 3rem;
		height: 3rem;
		/* **The button's own padding and margin, off.** water.css dresses every
		   `<button>` with 10px of padding, 30px each side, and a 6px right/bottom
		   margin. At 3rem a side (51px in a hand, 57px on a desk) the 30px inline
		   padding left the icon a content box of no width at all — so the cast act
		   drew as a blank pale disc — and the same padding floored the button's
		   min-content width at 62px while its height stayed 3rem, which is why it
		   was an ellipse on a phone (62×51 measured) and only looked round on a
		   desk (62×57). The identity card's doors (`Identity.svelte`'s `.act`)
		   reset both for exactly this reason; this is the same button in its
		   floating pose. */
		padding: 0;
		margin: 0;
		display: grid;
		place-items: center;
		border-radius: 999px;
		border: 1px solid var(--border, rgba(127, 127, 127, 0.4));
		background: var(--background-body, #fff);
		color: var(--text-main, #111);
		box-shadow: 0 2px 14px rgba(0, 0, 0, 0.18);
		cursor: pointer;
	}

	.act svg {
		width: 60%;
		height: 60%;
		fill: none;
		stroke: currentColor;
		stroke-width: 1.7;
		stroke-linecap: round;
		stroke-linejoin: round;
	}

	.act svg .in {
		stroke-width: 2;
	}

	/* **The panel's own door** (§7.12): small, beside the act, and quiet — a
	   chevron is the one affordance a phone can find without a hover. */
	.more {
		width: 2.2rem;
		height: 2.2rem;
		padding: 0;
		margin: 0;
		display: grid;
		place-items: center;
		border-radius: 999px;
		border: 1px solid var(--border, rgba(127, 127, 127, 0.4));
		background: var(--background-body, #fff);
		color: var(--text-main, #111);
		box-shadow: 0 2px 10px rgba(0, 0, 0, 0.14);
		cursor: pointer;
	}

	.more svg {
		width: 55%;
		height: 55%;
		fill: none;
		stroke: currentColor;
		stroke-width: 2;
		stroke-linecap: round;
		stroke-linejoin: round;
	}

	.picker {
		min-width: min(18rem, 78vw);
		max-width: 22rem;
		padding: 0.7rem;
		border-radius: 0.8rem;
		border: 1px solid var(--border, rgba(127, 127, 127, 0.4));
		background: var(--background-body, #fff);
		color: var(--text-main, #111);
		box-shadow: 0 6px 28px rgba(0, 0, 0, 0.22);
		display: flex;
		flex-direction: column;
		gap: 0.4rem;
	}

	/* **The sheet is not a surface, and that is said rather than implied.** A press
	   on the panel's own padding still falls through to the page behind it — the
	   `#chrome` layer arms only what is drawable-as-tappable (`shell.scss`), and
	   this panel adds nothing to that rule for itself. Making the sheet answer
	   `pointer-events` would fix this one panel's gaps **and** hide the general
	   rule: the only text controls inside `#chrome` today are these two fields, so
	   a lane that proved `input` reachable *through the sheet's own CSS* would
	   prove nothing about the next panel's field. It is a question for the chrome
	   (`docs/vidni.md` §8), not a line to slip into a panel. */
	.line {
		margin: 0 0.2rem 0.2rem;
		font-size: 0.88rem;
		opacity: 0.85;
	}

	/* The screen's live echo — legible, not a debug line: the name on one line
	   (a screen has almost no input, so a hand may name it, §7.4), the session's
	   place and the item's title, and the clock and state under it. Tabular
	   figures so the moving seconds do not jitter. */
	.strip {
		margin: 0 0.2rem 0.35rem;
		display: flex;
		flex-wrap: wrap;
		align-items: baseline;
		gap: 0.15rem 0.6rem;
		font-variant-numeric: tabular-nums;
	}

	.strip .who {
		font-size: 0.95rem;
		font-weight: 600;
	}

	.strip .place,
	.strip .title {
		font-size: 0.85rem;
		opacity: 0.8;
	}

	.strip .clock {
		font-size: 1.15rem;
		letter-spacing: 0.02em;
	}

	.strip .what {
		font-size: 0.82rem;
		opacity: 0.7;
		text-transform: lowercase;
	}

	/* **what is up over the bed** (§7.3, §7.12) — the echo's `present`, as one
	   phrase: `a picture over the music`. Quieter than the clock and louder than
	   the state, because it is news the room has that the hand did not send. */
	.strip .over {
		font-size: 0.82rem;
		opacity: 0.85;
	}

	/* **why nothing played** (§7.6) — the echo's `error`, beside `over_said` and
	   a little louder, because it is the one line that answers "why did the room
	   go home": a refusal's name, never a stack. */
	.strip .error {
		font-size: 0.82rem;
		opacity: 0.95;
		font-style: italic;
	}

	.line .title {
		font-weight: 600;
	}

	.said {
		margin: 0 0.2rem;
		font-size: 0.82rem;
		opacity: 0.7;
	}

	.name {
		display: flex;
		gap: 0.4rem;
		margin: 0 0.2rem;
	}

	.name input {
		flex: 1;
		min-width: 0;
		padding: 0.35rem 0.5rem;
		border-radius: 0.4rem;
		border: 1px solid var(--border, rgba(127, 127, 127, 0.4));
		background: transparent;
		color: inherit;
		font: inherit;
	}

	.name button {
		padding: 0.35rem 0.6rem;
		border-radius: 0.4rem;
		border: 1px solid transparent;
		background: rgba(127, 127, 127, 0.12);
		color: inherit;
		font: inherit;
		cursor: pointer;
	}

	/* **The detached chip** (§7.2): quieter than the strip it replaces — the
	   screen's name, what it is doing and the item, then the one word that
	   attaches. A button, because the chip *is* the press. */
	.chip {
		display: flex;
		align-items: baseline;
		flex-wrap: wrap;
		gap: 0.1rem 0.5rem;
		padding: 0.45rem 0.7rem;
		border-radius: 999px;
		border: 1px solid var(--border, rgba(127, 127, 127, 0.4));
		background: var(--background-body, #fff);
		color: var(--text-main, #111);
		font: inherit;
		font-size: 0.82rem;
		font-variant-numeric: tabular-nums;
		cursor: pointer;
		box-shadow: 0 2px 14px rgba(0, 0, 0, 0.12);
	}

	.chip .who {
		font-weight: 600;
	}

	.chip .what {
		opacity: 0.7;
		text-transform: lowercase;
	}

	.chip .title {
		opacity: 0.85;
	}

	.chip .do {
		font-weight: 600;
		text-decoration: underline;
	}

	/* **A screen's row**: the pick is the row's own width, and §7.10's way out
	   (and D's **Pin**) are quiet presses beside it — not a second half of the
	   pick, because casting, pinning and un-screening a device are different acts.
	   The presses sit at the top of the row: a screen with a home and a holder has
	   four lines of words, and three buttons stretched down them read as columns. */
	.screen-row {
		display: flex;
		align-items: flex-start;
		flex-wrap: wrap;
		gap: 0.4rem;
	}

	/* **Pair a screen** (§7.9): a door, not a row — one press opens the field a
	   hand types the wall's six characters into. */
	.pair-act {
		width: 100%;
		justify-content: center;
		text-align: center;
		font-size: 0.85rem;
		opacity: 0.9;
	}

	/* **The row's presses, on a line of their own** (§7.13): the state block takes
	   the whole width (a screen's name, what it is doing, its home), and its three
	   acts sit right-aligned underneath. They used to share the line with the
	   words, which at the panel's own width squeezed the state into a column and
	   left the presses threading through it — `Pin` over a wrapped name. */
	.screen-row .screen {
		flex: 1 1 100%;
		min-width: 0;
		overflow-wrap: anywhere;
	}

	.row-acts {
		display: flex;
		justify-content: flex-end;
		gap: 0.4rem;
		width: 100%;
	}

	.pin,
	.pose,
	.forget {
		flex: none;
		padding: 0.55rem 0.7rem;
		border-radius: 0.5rem;
		border: 1px solid var(--border, rgba(127, 127, 127, 0.4));
		background: transparent;
		color: inherit;
		font: inherit;
		font-size: 0.78rem;
		opacity: 0.85;
		cursor: pointer;
		white-space: nowrap;
	}

	.pin:hover,
	.pin:focus-visible,
	.pose:hover,
	.pose:focus-visible,
	.forget:hover,
	.forget:focus-visible {
		background: rgba(127, 127, 127, 0.16);
	}

	/* **A screen's home, and who holds it** (§7.4, §7.5) — quieter than the state
	   beside them: where a released screen lands is a fact about the room, and the
	   hand that wrote last is a fact about the hands. The row wraps rather than
	   squeezing four words onto one line. */
	.screen {
		flex-wrap: wrap;
	}

	.screen .home,
	.screen .held {
		font-size: 0.75rem;
		font-variant-numeric: tabular-nums;
		opacity: 0.6;
	}

	.strip .home {
		font-size: 0.82rem;
		opacity: 0.7;
	}

	.screen,
	.acts button {
		display: flex;
		justify-content: space-between;
		gap: 0.8rem;
		padding: 0.55rem 0.7rem;
		border-radius: 0.5rem;
		border: 1px solid transparent;
		background: rgba(127, 127, 127, 0.12);
		color: inherit;
		font: inherit;
		cursor: pointer;
		text-align: left;
	}

	.screen:hover,
	.acts button:hover {
		background: rgba(127, 127, 127, 0.22);
	}

	.screen .name {
		font-weight: 600;
	}

	.screen .what {
		opacity: 0.65;
	}

	.acts {
		display: flex;
		gap: 0.4rem;
	}

	/* **The one quiet press** (§7.13): `Detach`, `Take it with me`, `Release to
	   its home` and `Another screen…` are rare acts, so they live behind a
	   disclosure that says only `More…` until it is opened. The summary **is** the
	   press, and it is armed by `#chrome`'s own list (`shell.scss` names
	   `summary` beside `button` — a disclosure whose summary the pointer cannot
	   reach is a fold nobody can open; the lane opens this one with a real click).

	   `.rare`, never `.more`: the chevron that opens the panel is `.more`, and one
	   class on both drew the *fold* as a 2.2rem round button — its acts inside a
	   40 px box, which is the "hidden container" the owner found. */
	.rare {
		margin: 0;
		width: 100%;
	}

	.rare summary {
		list-style: none;
		width: auto;
		padding: 0.35rem 0.2rem;
		border-radius: 0.4rem;
		font-size: 0.78rem;
		line-height: 1;
		text-align: right;
		opacity: 0.6;
		cursor: pointer;
		user-select: none;
	}

	.rare summary::-webkit-details-marker {
		display: none;
	}

	.rare summary:hover,
	.rare summary:focus-visible,
	.rare[open] summary {
		opacity: 1;
		background: rgba(127, 127, 127, 0.14);
	}

	.rare[open] summary {
		margin-bottom: 0.4rem;
	}

	/* the four rare acts stack rather than share a row: their own words are whole
	   sentences, and a wrapped row of sentences reads as a paragraph of buttons */
	.rare .acts {
		flex-direction: column;
	}

	.rare .acts button {
		flex: none;
	}

	.acts button {
		flex: 1;
		justify-content: center;
	}
</style>
