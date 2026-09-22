/**
 * How old a node's last word is, and the line where "alive" ends.
 *
 * The dot on a node card is only honest if it ages, and it couldn't: the
 * card wrote `setInterval(update(), 1000)`, which ran the clock once at
 * mount and handed the timer the call's `undefined` return, so the age froze
 * and a node that went quiet an hour ago held green (`Node.svelte:37`;
 * docs/ui/audit_apps.md, S1).
 *
 * The rule lives here, svelte-free, because this lane can hold a pure rule
 * and cannot mount a component (`docs/app_testing.md` lane 3 is still a
 * plan): `is_quiet`'s answer is a function of *both* arguments, so a frozen
 * clock is a failing test rather than a green dot.
 */

/** A node that has not spoken for this long wears the dark dot. */
export const QUIET_AFTER = 60 * 5;

/**
 * Seconds since a node last spoke. `undefined` when it never has — the view
 * answers `last: 0` for a node it has no radio record of
 * (`slepau/samn/src/views.rs:56-60`), and that node has no age to draw rather
 * than an age of fifty-six years. A `last` in the future (a box's clock ahead
 * of this browser's) is `0`, not a negative age.
 */
export const age_s = (last, now_s) =>
  Number.isFinite(last) && last > 0 ? Math.max(0, now_s - last) : undefined;

/** True once a node's last word is older than `QUIET_AFTER`. */
export const is_quiet = (last, now_s) => age_s(last, now_s) > QUIET_AFTER;
