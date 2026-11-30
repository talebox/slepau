<script>
    import { onDestroy } from "svelte";
    import {
    passed_since_pretty,
    fraction_digits_chunk,
  } from "@utils/utils";

    export let epoch_seconds;
    export let fraction_digits = fraction_digits_chunk;
    let display_string;
    let clear;
    /** **A chain that throws is still owed its next tick** — `Machine.svelte:433`'s
     *  shape on a `setTimeout` chain: the work in a `try`, the next wait armed in
     *  the `finally`, and the burn said with its stack and then throttled. A
     *  frozen "passed since" is a lie about the clock, and a silent one cannot
     *  say why. */
    let burnt = 0;
    let said = -Infinity;
    const BURN_QUIET_MS = 5000;
    function update() {
        clearTimeout(clear);
        let wait = 0;
        try {
            let v_d = passed_since_pretty(epoch_seconds, fraction_digits);
            if (v_d) {
                const [v, d] = v_d;
                display_string = v;
                wait = d;
            }
            burnt = 0;
        } catch (e) {
            // a chain that cannot compute still ticks — a fallback second, never a
            // dead display
            wait = 1000;
            const now = performance.now();
            if (now - said >= BURN_QUIET_MS) {
                said = now;
                console.error(`the clock's tick threw (${++burnt} in a row); still counting`, e);
            } else burnt++;
        } finally {
            if (wait) clear = setTimeout(() => update(), wait);
        }
    }
    $: if(epoch_seconds) {update()};
    onDestroy(() => clearTimeout(clear));
</script>
{display_string}