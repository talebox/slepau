/**
 * **The room's one row** — `stage/{device}` (`docs/vidni.md` §7.1) — as pure
 * rules: its shape, the act a hand's press is, and the clocks it carries. No
 * browser, no box, no socket: `web/apps/talebox/cue.test.js` holds every cell
 * here, and `@stores/screens` is the store that writes and reads it.
 *
 * **A row is state, and a write is an act.** The row is
 *
 *     {at, by, age_ms, name?, idle, bed, show, error?}
 *
 * — the **box's own clock** at which the last act landed (`at`), the author who
 * wrote it (`by`), the box's age of that act (`age_ms`), the four **groups** a
 * write may name (`bed`, `show`, `idle`, `name`), and the device's own `error`
 * (§7.6). **The pose is not on this row**: it is `pose/{device}`'s one row
 * (§7.10), and the stage's old `pose` field was a writable second home no act
 * wrote and no reader read — deleted rather than kept in step. A hand does not send
 * a verb: [`act_of`] **translates** a press into the diff of the groups it
 * changes ("`skip`" is `{bed: {index: i + 1, position: 0, playing: true}}`), and
 * the box applies each named group and **stamps it with its own clock** — the
 * one order any room has (`docs/vidni.md` §7.2). So the writer's `at` is an
 * act's identity, never an order, and two machines' clocks are never compared:
 * a hand's press cannot lose to a faster group's writer, and a screen an hour
 * wrong still reports, beats and appears in every picker.
 *
 * **The three jobs of the old `at` are three fields now** (`docs/vidni.md`
 * §7.1, §7.6):
 *
 * - the **merge stamp** — the row's `at` and each group's `at`, written by the
 *   **box** when it accepts an act;
 * - the **sample anchor** — `bed.sampled_at` / `show.sampled_at`, written by the
 *   **device** beside the seconds it read, and the only clock [`session.js::
 *   bar_at`] extrapolates from (`0` for an intent, which does not tick);
 * - the **freshness age** — `age_ms`, the box's own age at the moment it served
 *   the row, which [`age_of`] carries forward on this page's own tick and
 *   [`up`]/[`stale`]/[`claim_up`] judge. A screen whose clock is off by a minute
 *   reads as fresh as it is.
 *
 * **`bed` names a list, or one record.** `{kind, source}` is an album's shelf
 * key or a playlist's `playlist:<id>`; `record` is a single record. The items
 * and the words (a title, an artist, a cover, an order) are the **list owner's**
 * — kurji's album, rilti's playlist — resolved by the surface that draws them,
 * never stored on the row (§7.2's session used to carry them, and a row that
 * carries a catalogue is a row that can disagree with it).
 *
 * **`show` carries a film's clock.** `position`/`duration`/`playing` are the
 * presentation video's own, written by the device: a film can be paused from a
 * hand and survives a reload. `bed` and `show` are the two groups with a clock
 * inside them, which is the whole of what "sending…" is derived from
 * ([`pending_of`]).
 *
 * **`idle` is what the screen shows at rest** (the gear, a list, a record).
 * **`error` is the device's own word** (§7.6), on this row; **the pose is not**
 * — it is §7.10's word for what this device should be, and the device **becomes**
 * it from `pose/{device}` ([`POSE`]), the one home the pose has.
 *
 * **One file, four subjects.** This module is the barrel the tree imports
 * (`@stores/screens`, rilti's bar, the cast card, the picker): the acts
 * (`./cue_acts.js`), the row and its drawings (`./cue_read.js`), the clocks
 * (`./cue_age.js`) and the sentences (`./cue_said.js`). Every name below is the
 * one those modules own — a re-export, never a second spelling — so a surface
 * reads the row's rules in one place and the file they live in stays one subject
 * long.
 */

/** **The wire's patch shape** — the act a press is, and the groups it may name
 *  (`docs/vidni.md` §7.1, §7.2). */
export {
	GROUPS,
	bed_of,
	show_of,
	NO_BED,
	act_of,
} from "./cue_acts.js"

/** **The row, and every line a surface draws off it** — read, never obeyed
 *  (`docs/vidni.md` §7.1, §7.5, §7.13). */
export {
	NOTE,
	listed,
	home_of,
	rest_of,
	rest_cover_of,
	home_key_of,
	row_of,
	clock_at,
	holder_of,
	cast_door_of,
	active_of,
	holds_of,
	channel_of,
	named_of,
	transport_of,
	screen_at,
	press_of,
	press_of_row,
	control_of,
	title_of,
	WORDS_SEP,
	words_line,
	words_of,
	poster_of,
	attach_row,
	witness_of,
	outranks,
	drawn_row,
	drawn_rows,
	owed,
	wire_body,
	show_body,
	same_body,
	shown_of,
	dismissable_of,
	dismissable_facts,
	bed_of_session,
	channels_of,
	clock,
	clock_of,
	strip_of_bar,
	room_pose,
	pose_word_of,
	pose_at_of,
	obey_pose,
} from "./cue_read.js"

/** **The clocks** — an age, never a difference of clocks (`docs/vidni.md` §6),
 *  and the box's own windows beside them. */
export {
	STAGE_FRESH_MS,
	AUTHORITY_MS,
	STAGE_BEAT_MS,
	CLOCK_TICK_MS,
	STAGE_LATE_MS,
	CUE_STALE_MS,
	age_of,
	seen_at,
	row_at,
	stale,
	contested,
	up,
	claim_up,
	fresh_rows,
	pending_of,
} from "./cue_age.js"

/** **The sentences**, and the closed words they are made of
 *  (`docs/vidni.md` §7.4, §7.6, §7.13). */
export {
	POSE_WORDS,
	ERRORS,
	ERROR_WORDS,
	error_said_of,
	home_said_of,
	QUIET_SAID,
	state_said,
	bed_said_of,
	shown_said,
	over_said_of,
	present_said_of,
	FAINT_ACTS,
	act_channel,
	held_said_of,
	age_said_of,
	ROOM_POSES,
	PENDING_SAID,
	pending_said,
	LOST_SAID,
	LIST_WORDS,
	list_said_of,
	LANDING_SAID,
	TAKEN_SAID,
	claim_said,
} from "./cue_said.js"
