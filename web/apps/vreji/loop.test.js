import test from "node:test";
import assert from "node:assert";
import { get, writable } from "svelte/store";

import { create_loop } from "./loop.js";

/** The room's two buses: `view$` (a view change) and `refresh$` (the beat). */
const buses = () => ({ view$: writable("7d"), refresh$: writable(0) });

test("a released loop asks nothing: the subscriptions go, they aren't just ignored", () => {
	const loop = create_loop();
	const { view$, refresh$ } = buses();
	let asks = 0;
	assert.equal(
		loop.hold((keep) => {
			keep(view$.subscribe(() => asks++));
			// `refresh$` starts at 0 and only counts up, so the tick that isn't
			// one — svelte's replay of the current value on subscribe — is
			// skipped, exactly as the store subscribes it.
			keep(refresh$.subscribe((n) => n && asks++));
		}),
		true,
	);
	assert.equal(asks, 1, "the view's replay is the room's first gather");
	assert.equal(loop.watching, 2);

	refresh$.update((n) => n + 1);
	refresh$.update((n) => n + 1);
	assert.equal(asks, 3, "one ask per tick while the room is on screen");

	loop.stop();
	assert.equal(loop.watching, 0, "stop drops both subscriptions");
	refresh$.update((n) => n + 1);
	refresh$.update((n) => n + 1);
	view$.set("30d");
	assert.equal(asks, 3, "no tick and no view change reaches the log after stop");
	assert.equal(get(refresh$), 4, "the heartbeat still beats — it just wakes nobody");
});

test("a hidden tab has nobody looking at the paint", () => {
	let visible = true;
	const loop = create_loop({ is_visible: () => visible });
	assert.equal(loop.tickable(), false, "a room nobody has mounted");
	loop.hold(() => {});
	assert.equal(loop.tickable(), true);
	visible = false;
	assert.equal(loop.tickable(), false, "a background room doesn't ask");
	visible = true;
	assert.equal(loop.tickable(), true, "and asking resumes the moment it's looked at again");
	loop.stop();
	assert.equal(loop.tickable(), false, "released wins over visible");
});

test("a second hold is refused while the first is live, and a re-visit holds again", () => {
	const loop = create_loop();
	let holds = 0;
	const attach = () => holds++;
	assert.equal(loop.hold(attach), true);
	assert.equal(loop.hold(attach), false, "one room on screen holds one loop");
	assert.equal(holds, 1);
	loop.stop();
	assert.equal(loop.hold(attach), true, "leave and come back: the loop is held anew");
	assert.equal(holds, 2);
});
