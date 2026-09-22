/**
 * The dot: the clock that feeds it, and the line where "alive" ends.
 *
 * The dot on a node card is only honest if it ages, and it couldn't: the card
 * wrote `setInterval(update(), 1000)`, which ran the clock once at mount and
 * handed the timer the call's `undefined` return, so the age froze and a node
 * that went quiet an hour ago held green — and the timer outlived the card
 * besides (`Node.svelte:37`; docs/ui/audit_apps.md, S1).
 *
 * Both halves live here, svelte-free, because this lane can hold a pure value
 * and cannot mount a component (`docs/app_testing.md` lane 3 is still a
 * plan): `is_quiet`'s answer is a function of *both* arguments, so a frozen
 * clock is a failing test rather than a green dot, and `create_clock` is
 * handed to the card so the timer that had the bug is the timer under test.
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

/**
 * The card's one-second clock: `tick` is the handler the timer is given, and
 * `on_tick` hears each fresh reading. Injectable (`now`, the two timer
 * functions) for `node --test`, the same way `SocketDB` takes a
 * `make_socket`.
 */
export function create_clock({
  period = 1000,
  now = () => Date.now(),
  set_interval = setInterval,
  clear_interval = clearInterval,
  on_tick = () => {},
} = {}) {
  const tick = () => on_tick(Math.floor(now() / 1000));
  let id;
  return {
    /** Read now, then every `period` — and again on a restart (a new node). */
    start() {
      clear_interval(id);
      tick();
      id = set_interval(tick, period);
    },
    /** The card is gone: no timer outlives it. */
    stop() {
      clear_interval(id);
      id = undefined;
    },
  };
}
