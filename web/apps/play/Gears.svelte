<script>
	/**
	 * The chrome playground — docs/ui/chrome.md, "The playground".
	 *
	 * One animation wracked brains harder than the rest: how the chrome shows
	 * work and trouble without crowding the eyes. That is settled here, by eye,
	 * with knobs — not in argument, and not by editing the shell and reloading
	 * an app until a save happens to fail.
	 *
	 * Two rules keep this from becoming a fork of the thing it is tuning:
	 *
	 * 1. **It mounts the real components.** `Chrome.svelte` and `Gears.svelte`,
	 *    the same ones the shell will. A copy would let every finding here be a
	 *    lie about the real chrome, and would be the *second machine* the doc
	 *    refuses.
	 * 2. **It speaks through the real channel.** Save and Fail call
	 *    `@stores/chrome`'s `landed`/`failed`/`resolved` — the same four events
	 *    an island reports. Nothing here reaches into the chrome's state.
	 *
	 * So whatever survives the knobs transplants without rework: the numbers go
	 * into `KNOBS` (there is a button that writes them out), the plumbing is
	 * already the shipping plumbing, and the per-gear progress this exercises is
	 * the same piece the overlay's entrance and the dive inherit.
	 *
	 * This page is a gate, not a destination. When the knobs stop moving, the
	 * values land in `@utils/chrome` and this can go.
	 */
	import Chrome from "@comps/Chrome.svelte";
	import Gears from "@comps/Gears.svelte";
	import { KNOBS } from "@utils/chrome";
	import { KNOBS as ENT } from "@utils/entrance";
	import { ADD } from "@utils/gears";
	import { landed, failed, resolved, remote, work$ } from "@stores/chrome";

	/** a knob set, remembered between reloads */
	const kept = (key, defaults) => {
		try {
			const s = JSON.parse(localStorage.getItem(key));
			if (s) return { ...defaults, ...s };
		} catch {}
		return { ...defaults };
	};
	/** …and the paste-back, which is the only output this page has */
	const clip = (name, knobs, then) => {
		const body = Object.entries(knobs)
			.map(([n, v]) => `\t${n}: ${JSON.stringify(v)},`)
			.join("\n");
		navigator.clipboard.writeText(`export const ${name} = {\n${body}\n};\n`).then(then);
	};

	// ── scene 1: the chrome ──

	const TONES = ["ok", "warn", "bad"];
	const DEFAULTS = {
		...KNOBS,
		teeth: 24, // chunk's
		safety: "ok",
		graffiti: 0.5,
		still: false,
		label: "chunk",
		// which corner the gear parks in (`Chrome.svelte`'s `corner`) — the
		// per-island fact the registry gives tavla, and one a person should be
		// able to look at instead of imagining (docs/ui/chrome.md)
		corner: "left",
	};
	const KEY = "chrome-playground";
	let k = kept(KEY, DEFAULTS);
	$: localStorage.setItem(KEY, JSON.stringify(k));

	/** the four events an island has, and the only way in here */
	const save = () => landed();
	const elsewhere = () => remote();
	let broken = false;
	function fail() {
		broken = !broken;
		broken ? failed() : resolved();
	}

	// The knobs `Chrome.svelte` takes, split out from the ones this page owns —
	// so the props below are exactly what the shell would pass, and "none of
	// them" is a visible finish line.
	$: knobs = {
		pitch: +k.pitch,
		sliver: +k.sliver,
		depth: +k.depth,
		roll: +k.roll,
		tick: +k.tick,
		linger: +k.linger,
		cap: +k.cap,
		gap: +k.gap,
		sink: +k.sink,
		whirr: +k.whirr,
		remote: k.remote,
		dir: +k.dir,
	};
	/** what changed from the defaults — the diff worth pasting back */
	$: moved = Object.entries(knobs).filter(([n, v]) => KNOBS[n] !== v);

	let copied = false;
	const copy = () =>
		clip("KNOBS", knobs, () => {
			copied = true;
			setTimeout(() => (copied = false), 1500);
		});
	const reset = () => {
		localStorage.removeItem(KEY);
		k = { ...DEFAULTS };
	};

	// ── scene 2: the machine ──

	const APPS = ["auth", "chunk", "kurji", "vreji"];
	// the sizes the machine is drawn at today (Home.svelte), as gear ratios
	const SIZES = { vreji: 18 / 26, auth: 20 / 26, chunk: 24 / 26, kurji: 1 };
	let jams = [];
	let stop = false;
	let m_safety = "ok";
	let m_etch = false;
	/**
	 * The layout, chosen rather than reached by resizing the window — comparing
	 * the two poses is the point, and "make your browser narrow and look again"
	 * is not a comparison. The stage's width still matters: the train solves its
	 * fold and rack spacing from the box it is handed.
	 */
	let m_layout = "ring";
	let stage_w = 700;

	const toggle = (name) =>
		(jams = jams.includes(name) ? jams.filter((n) => n !== name) : [...jams, name]);

	// ── the entrance ──
	/**
	 * The roll-in, which is the one animation whose *shape* nobody gets to
	 * choose: the path is the machine's own outline, walked in mesh, and every
	 * angle in it is the contact law's. What is left to turn is **tempo only**
	 * — how fast a gear goes (`tps`), the beat between departures (`stagger`),
	 * how many fly at once (`at_once`), and the two fades — so those are the
	 * sliders, and there are no others: depth, dwell, doors and drops all
	 * belong to the solver now.
	 *
	 * Replay is a **nonce**, and that is the contract, not a playground trick:
	 * the machine rolls in when somebody asks and never when it merely re-solves
	 * (docs/ui/chrome.md, "the bug not to re-create"). Drag the stage width and
	 * watch nothing fly.
	 */
	const E_KEY = "entrance-playground";
	/**
	 * The entries of `KNOBS` that are **not** knobs, and so are neither
	 * remembered nor restored.
	 *
	 * `cycle` is the machine's own rate, and `Gears.svelte` turns on `ENT.cycle`
	 * — the module's, read at import, not this page's. Let a remembered one
	 * through and the walk is timed against a rate the machine is not turning
	 * at, which is exactly the skid the note beside the slider warns about,
	 * dialled in by a stale localStorage rather than by hand. It survived a
	 * reset, too: `e_reset` clears the key, but a page that had already saved
	 * one had it back on the next keystroke.
	 */
	const NOT_KNOBS = ["cycle"];
	const mine = (o) =>
		Object.fromEntries(Object.entries(o).filter(([n]) => !NOT_KNOBS.includes(n)));
	let e = { ...kept(E_KEY, ENT), ...Object.fromEntries(NOT_KNOBS.map((n) => [n, ENT[n]])) };
	$: localStorage.setItem(E_KEY, JSON.stringify(mine(e)));
	/**
	 * Every knob `KNOBS` has, coerced — read off the knob set rather than listed
	 * out here, because a hand-copied list is a list that goes stale, and this
	 * one did: it went on passing a `near` the contact law had retired and
	 * omitting the `cycle` it had grown. That is not a cosmetic drift. This
	 * object **replaces** `KNOBS` rather than merging into it, so one missing
	 * name is an undefined in the arithmetic and a NaN in every pose — the whole
	 * stage below simply stops. Derived, a knob added in `entrance/knobs.js`
	 * arrives here on its own; it just has no slider until somebody wants one.
	 */
	$: ent_knobs = Object.fromEntries(Object.keys(ENT).map((n) => [n, +e[n]]));
	$: e_moved = Object.entries(ent_knobs).filter(([n, v]) => ENT[n] !== v);

	/**
	 * The entrance gets its own stage, and it is not a duplicate machine — it is
	 * the same component under the knobs that drive it. The one above is a
	 * screenful away by the time you reach Replay, and a knob whose effect you
	 * cannot see while you turn it is not a knob.
	 *
	 * Narrow and curved by default, because that is the pose the entrance was
	 * built for: the overlay's, hung off one rack, with your own gear leading.
	 * Both stages answer the same nonce, so Replay rolls them in together and
	 * the two shapes can be compared on one press.
	 */
	let e_layout = "curve";
	let e_w = 390;
	let e_h = 720;

	let nonce = 0;
	const replay = () => (nonce += 1);
	// a layout switch is a different machine arriving, and the comparison is the
	// point of having the switch
	$: m_layout, replay();

	let e_copied = false;
	const e_copy = () =>
		clip("KNOBS", ent_knobs, () => {
			e_copied = true;
			setTimeout(() => (e_copied = false), 1500);
		});
	const e_reset = () => {
		localStorage.removeItem(E_KEY);
		e = { ...ENT };
		replay();
	};
</script>

<header>
	<h1>Chrome playground</h1>
	<p>
		The serration, the visiting gear, and the machine's poses.<br />
		Turn the knobs until the tick, the visit and the jam feel right — then copy them
		into <code>KNOBS</code>.
	</p>
</header>

<section>
	<h2>1 — the chrome</h2>
	<p class="note">
		A serrated hairline is the whole standing rent. Everything else appears only
		when there is news: <b>Save</b> pays a visit, <b>Fail</b> parks the gear on the
		corner until you clear it. Motion is sync, hue is safety — two channels, two
		elements.
	</p>
	<p class="note">
		<b>Settled here.</b> A gear meshing a rack rides one pitch radius
		<i>below</i> its pitch line — that is what meshing is — so at rest what shows
		is the gear's right edge, half a diameter down, not a nub tucked against the
		serration's end. It still reads as one object, but only once enough of the
		crescent shows to be plainly a gear: <i>Rest sliver</i> settled at 40px, far
		above the ~8px the doc first proposed. Turn it down to see the two-marks
		reading it was traded against.
	</p>

	<div class="controls">
		<span class="actions">
			<button class="accent" on:click={save}>Save</button>
			<button on:click={elsewhere} disabled={!k.remote} title="another member's save">
				Someone else saved
			</button>
			<button class:bad={broken} on:click={fail}>
				{broken ? "Resolve" : "Fail"}
			</button>
		</span>
		<span class="counts">
			<code>{$work$.ticks}</code> ticks ·
			<code>{$work$.remotes}</code> remote ·
			<code>{$work$.jams}</code> jammed
		</span>
	</div>

	<!--
		A real island's box: positioned, with content that has an opinion about
		the corner its gear parks in. The chrome insets itself into the top of it
		and declares what it covers, so the crowding question can actually be seen
		rather than imagined — and the corner is a switch, because tavla's
		registry entry asks for the other one.
	-->
	<div class="stage island">
		<Chrome
			teeth={+k.teeth}
			label={k.label}
			hue={-15}
			safety={k.safety}
			graffiti={+k.graffiti}
			corner={k.corner}
			reduce={k.still}
			expose
			{knobs}
		/>
		<div class="fake">
			<div class="crumb">Notes / Today</div>
			<h3>A page that was here first</h3>
			<p>
				The corner is reserved by decree, and the rest of this pads
				<code>--serration-h</code> like a status bar. The visit and the jam
				overlap this text on purpose — the visit for a beat, the jam because it
				is an alarm. Nothing permanent is bigger than a hairline.
			</p>
			<p>
				Watch the contact point: at a visit depth of 0 the gear's centre is
				exactly on the edge and the mesh happens at the corner. Below that it
				is turning against something you can't see.
			</p>
		</div>
	</div>

	<div class="knobs">
		<label class="wide">
			Tooth pitch <code>{k.pitch}px</code>
			<input type="range" min="6" max="28" step="1" bind:value={k.pitch} />
		</label>
		<label
			title="how much of the gear's right edge shows — which is one radius below the serration, not beside it"
		>
			Rest sliver <code>{k.sliver}px</code>
			<input type="range" min="0" max="80" step="1" bind:value={k.sliver} />
		</label>
		<label class="marked" title="0 is where the mesh contact point reaches the screen">
			Visit depth <code>{k.depth}px</code>
			<input type="range" min="-40" max="60" step="1" bind:value={k.depth} />
			<small class:warn={k.depth < 0}>
				{k.depth < 0 ? "contact is off screen" : "contact visible"}
			</small>
		</label>
		<label>
			Roll <code>{k.roll}s</code>
			<input type="range" min="0.1" max="1.5" step="0.05" bind:value={k.roll} />
		</label>
		<label title="per pitch; the ease is not a knob — it is the gear ratio">
			Tick <code>{k.tick}s</code>
			<input type="range" min="0.05" max="1" step="0.05" bind:value={k.tick} />
		</label>
		<label>
			Linger <code>{k.linger}s</code>
			<input type="range" min="0" max="3" step="0.1" bind:value={k.linger} />
		</label>
		<label title="how many pitches may pile into one visit">
			Coalescing cap <code>{k.cap}</code>
			<input type="range" min="1" max="8" step="1" bind:value={k.cap} />
		</label>
		<label>
			Disengage gap <code>{k.gap}px</code>
			<input type="range" min="0" max="10" step="1" bind:value={k.gap} />
		</label>
		<label>
			Drop <code>{k.sink}s</code>
			<input type="range" min="0.05" max="1" step="0.01" bind:value={k.sink} />
		</label>
		<label title="catching up on what piled up behind a jam">
			Catch-up whirr <code>{k.whirr}/s</code>
			<input type="range" min="1" max="30" step="1" bind:value={k.whirr} />
		</label>
		<label>
			Graffiti <code>{k.graffiti}</code>
			<input type="range" min="0" max="1" step="0.05" bind:value={k.graffiti} />
		</label>
		<label>
			Teeth <code>{k.teeth}</code>
			<input type="range" min="10" max="40" step="1" bind:value={k.teeth} />
		</label>

		<span class="toggles">
			<label class="flat">
				<input type="checkbox" bind:checked={k.remote} /> Remote ticks
			</label>
			<label class="flat">
				<input type="checkbox" bind:checked={k.still} /> Reduced motion
			</label>
			<label class="flat">
				Spin
				<select bind:value={k.dir}>
					<option value={1}>one way</option>
					<option value={-1}>the other</option>
				</select>
			</label>
			<label class="flat">
				Safety
				<select bind:value={k.safety}>
					{#each TONES as t}<option value={t}>{t}</option>{/each}
				</select>
			</label>
			<label class="flat">
				Corner
				<select bind:value={k.corner}>
					<option value="left">left</option>
					<option value="right">right</option>
				</select>
			</label>
		</span>

		<span class="actions">
			<button on:click={copy}>{copied ? "Copied!" : "Copy KNOBS"}</button>
			<button on:click={reset} disabled={!moved.length}>
				Reset{moved.length ? ` (${moved.length} moved)` : ""}
			</button>
		</span>
	</div>
</section>

<section>
	<h2>2 — the machine</h2>
	<p class="note">
		The jam's vocabulary, scaled up. An island with work that isn't saved shows
		as <b>its gear disengaged</b> — off its bearing, off pitch, still — while the
		rest turn. The alternative is <b>stopping the machine</b>, which is what a
		real mesh does and may be far too much for one unsaved draft. The stop is
		also the frozen frame, which is why stillness alone can never be the signal.
	</p>
	<p class="note">
		Both stops are <b>coasts</b> — metal has mass, and neither is an event. The
		machine turns its own clock down over two teeth and then <i>leaves it
		stopped</i>, so letting go starts it where it stood instead of wherever the
		wall clock got to meanwhile. A gear does the same on its own, and coming
		back it <b>bites onto a tooth</b>: it stood still while the machine turned,
		so its phase is out by any old fraction — and a fraction of a tooth doesn't
		re-engage, it grinds. It pays the difference by turning a few percent slow
		or fast on the way in, where it is out of mesh anyway and has the room.
	</p>

	<div class="controls">
		<span class="toggles">
			{#each APPS as name}
				<label class="flat">
					<input
						type="checkbox"
						checked={jams.includes(name)}
						on:change={() => toggle(name)}
					/>
					{name}
				</label>
			{/each}
		</span>
		<span class="toggles">
			<label class="flat">
				<input type="checkbox" bind:checked={stop} /> Stop the machine
			</label>
			<label class="flat">
				<input type="checkbox" bind:checked={m_etch} /> Etch the rim
			</label>
			<label class="flat">
				Safety
				<select bind:value={m_safety}>
					{#each TONES as t}<option value={t}>{t}</option>{/each}
				</select>
			</label>
		</span>
	</div>

	<label class="wide">
		Stage width <code>{stage_w}px</code>
		<input type="range" min="320" max="1100" step="10" bind:value={stage_w} />
		<select bind:value={m_layout}>
			<option value="ring">ring (wide)</option>
			<option value="train">train (narrow)</option>
			<option value="curve">curve (overlay, narrow)</option>
			<option value="curve-inv">curve-inv (rack on the left)</option>
		</select>
	</label>

	<!-- the machine wants a real box; it insets itself into this one -->
	<div class="stage machine" style="width:{stage_w}px">
		<Gears
			variant="hero"
			sizes={SIZES}
			layout={m_layout}
			{jams}
			{stop}
			safety={m_safety}
			etch={m_etch}
			graffiti={+k.graffiti}
			entrance={nonce}
			{ent_knobs}
		/>
	</div>

	<h3>the entrance</h3>
	<p class="note">
		Nobody authored a path here. A gear comes in <b>on the rack</b>, rolls along
		the machine that is already there, and drops into its own slot. Nothing
		crosses open air, and the <i>speeding up, then settling</i> is not an ease:
		it is the gear ratio, and it decays to exactly nothing as the gear seats.
	</p>
	<p class="note">
		The walk rides <b>in mesh</b> — teeth in the gaps, nearly the whole way. A
		gear can only be phase-exact with <b>one</b> driver at a time, and every
		piece of metal it steps onto wants a phase of its own — but that
		disagreement is periodic in one tooth and every carrier turns at a known
		rate, so the solver buys each engagement with <i>time</i>: the departure
		and a touch of easing into each handoff, computed exactly. A gap whose
		price would be a stall is not bought — the referee lifts just that stretch
		to the kiss, where tangent tip circles cannot overlap.
	</p>
	<p class="note">
		The metal a gear rolls over is <b>turning</b>, and that is the other half of
		the law. The rotation the gear owes splits in two: a part paid <i>by the
		inch</i>, for the distance it travelled, and a part paid <i>by the second</i>,
		handed to it for free by the metal running underneath. Miss the second and
		it skids — near-invisibly against a carrier turning the other way, grossly
		against one turning with it, which is why it hid for so long.
	</p>
	<p class="note">
		<b>The drop had a second one, and it hid behind the first.</b> Two circles
		that roll on each other have to be <i>touching</i> — that is what makes them
		rolling circles. Partway down a drop the gear is still above its slot, so
		its pitch circle and its driver's are not touching: there is a gap of
		exactly that much between them. Roll on them anyway and the gear turns
		a few percent too fast, all the way down, and sheds about <b>a fifth of a
		tooth</b> — in precisely the frames where the teeth have gone into each
		other's gaps and your eye is reading them. That is the grind. The fix is
		not to close the gap but to roll on the circles that <i>are</i> touching,
		which for real teeth keeps the ratio exactly: the drop is now right to
		fourteen decimal places rather than to a fifth of a tooth.
	</p>
	<p class="note">
		That second term is what pays for the <b>phase</b>. Coming up on the next
		piece of metal a gear may ease off just long enough for the carrier's teeth
		to come round to where its own will land in the gaps — but it does not
		<i>freeze</i> while it waits, because the metal beneath it is still turning
		and still driving it. It stands there being carried round, visibly engaged,
		which is exactly what a part being fitted by hand does. Nobody dialled that
		in; the solver computes the wait to the tooth, every engagement, every trip.
	</p>
	<p class="note">
		So <b>they all come in from the same end</b>, whatever they will turn like
		when they get there — half of them roll against their resting direction on
		the way in and settle through zero, which is what happens to a part you roll
		into a running machine. On the curve that end is the <i>bottom</i>: the
		chain climbs away from the rack, and you cannot climb a ladder by falling
		past it.
	</p>
	<p class="note">
		<b>Drive order is why the shapes differ.</b> A planet's driver is the
		<i>ring</i> — on screen from the first frame and wrapped around everything —
		so planets may all come at once and <i>Stagger</i> is purely for the look of
		it. A gear that walked in waits only for the surfaces it will actually lean
		on, and only until it <i>reaches</i> them — so several are usually in the air
		at once. Later gears travel further, not less, and the last one climbs the
		lot.
	</p>
	<p class="note">
		<b>The train has one gear that genuinely cannot be rolled in</b>, and only
		one: a pinion caught between two racks that run <i>opposite ways</i>. It
		meshes both, so no motion on earth brings it in — the racks are there from
		the first frame, always, so it simply fades into its seat, already on its
		teeth, which is how a hand does it too.
	</p>
	<p class="note">
		It used to refuse a handful of others as well, where a seat sits
		<i>deeper than mesh</i> inside a rack's band: dropping onto its driver, a
		gear is phase-true to the driver, and down there the rack wants a phase of
		its own. That looked like a real conflict and it was not — most of the
		disagreement was the drop's own error above, being charged against the
		very gear the gear was rolling on. With the drop exact the teeth fit, and
		those gears roll in like everybody else.
	</p>
	<p class="note">
		Replay is a nonce, and that is the contract rather than a playground trick:
		the machine rolls in when somebody asks and never when it merely re-solves.
		Drag the stage width and watch nothing fly.
	</p>

	<div class="knobs">
		<label title="how fast a gear turns on its way in — its own teeth per second">
			Speed <code>{(+e.tps).toFixed(1)}t/s</code>
			<input
				type="range"
				min="1"
				max="40"
				step="0.5"
				bind:value={e.tps}
				on:change={replay}
			/>
		</label>
		<label title="between one gear seating and the next setting off">
			Stagger <code>{e.stagger}s</code>
			<input
				type="range"
				min="0"
				max="0.6"
				step="0.01"
				bind:value={e.stagger}
				on:change={replay}
			/>
		</label>
		<label title="how many gears may be in the air at the same time">
			At once <code>{+e.at_once === 0 ? "free" : e.at_once}</code>
			<input
				type="range"
				min="0"
				max="8"
				step="1"
				bind:value={e.at_once}
				on:change={replay}
			/>
			<small>
				{+e.at_once === 0
					? "as many as the metal allows — the release decides"
					: +e.at_once === 1
						? "strictly one at a time"
						: `never more than ${e.at_once} flying`}
			</small>
		</label>
		<label title="the frame fades — racks never fly">
			Frame fade <code>{e.frame}s</code>
			<input
				type="range"
				min="0"
				max="1.5"
				step="0.05"
				bind:value={e.frame}
				on:change={replay}
			/>
		</label>
		<label title="seconds a gear spends fading up, from the moment it reaches the frame">
			Gear fade <code>{e.fade}s</code>
			<input
				type="range"
				min="0"
				max="1.5"
				step="0.05"
				bind:value={e.fade}
				on:change={replay}
			/>
			<small>
				counted from where it <i>enters the box</i>, not from where it sets off —
				doors are off screen, and a fade spent out there is one nobody sees. 0 is
				the pop it exists to prevent.
			</small>
		</label>
		<label class="wide" title="not a knob — the machine's own rate">
			Cycle <code>{(+e.cycle).toFixed(2)}s</code>
			<small>
				the machine's own rate, and the one number the walk has to agree with —
				<code>Gears.svelte</code> turns on this too, which is why it lives in
				<code>KNOBS</code>. Deliberately not a slider: a walk timed against a rate
				the machine is not turning at is precisely the skid above, dialled in by
				hand.
			</small>
		</label>

		<span class="actions">
			<button class="accent" on:click={replay}>Replay</button>
			<button on:click={e_copy}>{e_copied ? "Copied!" : "Copy KNOBS"}</button>
			<button on:click={e_reset} disabled={!e_moved.length}>
				Reset{e_moved.length ? ` (${e_moved.length} moved)` : ""}
			</button>
		</span>
	</div>

	<label class="wide">
		Box <code>{e_w}×{e_h}</code>
		<input type="range" min="300" max="900" step="10" bind:value={e_w} />
		<input type="range" min="360" max="1000" step="10" bind:value={e_h} />
		<select bind:value={e_layout} on:change={replay}>
			<option value="curve">curve (overlay, narrow)</option>
			<option value="curve-inv">curve-inv (rack on the left)</option>
			<option value="train">train (narrow)</option>
			<option value="ring">ring (wide)</option>
		</select>
	</label>

	<!-- the same component, under the knobs that drive it — see e_layout -->
	<div class="stage machine" style="width:{e_w}px;height:{e_h}px">
		<Gears
			variant="hero"
			sizes={SIZES}
			layout={e_layout}
			safety={m_safety}
			etch={m_etch}
			graffiti={+k.graffiti}
			entrance={nonce}
			{ent_knobs}
		/>
	</div>

	<p class="note">
		In the train a disengaged gear breaks the chain, and everything downstream
		of it stops — including the far rack, if the gear that rides it is
		downstream. That makes narrow louder than wide for the same state, and it
		is louder because it is true. A gear with a rack on each side is
		<i>pinned</i>: it has nowhere to go, and the solver says so rather than
		inventing a direction.
	</p>
</section>

<style>
	:global(body) {
		max-width: 1100px;
	}
	header,
	section {
		margin-bottom: 2.5em;
	}
	.note {
		color: var(--text-muted);
		max-width: 62ch;
	}

	.controls,
	.knobs {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 0.5em 1.5em;
		margin-block: 1em;
	}
	.knobs label,
	.controls label {
		display: inline-flex;
		align-items: center;
		gap: 0.5em;
	}
	.knobs .wide,
	label.wide {
		flex-basis: 100%;
	}
	.wide input[type="range"] {
		width: min(24em, 60vw);
	}
	.knobs small {
		color: var(--text-muted);
	}
	.marked small {
		color: var(--text-muted);
	}
	.marked small.warn {
		color: var(--tone-warn);
	}
	.toggles,
	.actions {
		display: inline-flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 0.75em;
	}
	.toggles .flat {
		gap: 0.3em;
	}
	.counts {
		color: var(--text-muted);
	}

	/*
		A positioned box of the size we want, which is the whole contract both
		components ask for. Nothing here reaches inside them.
	*/
	.stage {
		position: relative;
		border: 1px solid var(--border);
		border-radius: 10px;
		overflow: hidden;
		background: var(--background);
	}
	.island {
		height: 340px;
	}
	.machine {
		height: 520px;
		max-width: 100%;
		background: var(--background-body);
	}

	/* the island's own furniture, laying out around the shell's intrusion the
	   way the notch discipline says it should */
	.fake {
		padding: calc(var(--serration-h, 6px) + 0.8em) 1.2em 1.2em;
	}
	.crumb {
		margin-left: var(--gear-notch-w, 0px);
		color: var(--text-muted);
		font-size: 0.85em;
		transition: margin-left 0.1s linear;
	}
	.fake h3 {
		margin-block: 0.3em 0.5em;
	}

	input[type="range"] {
		accent-color: var(--links);
	}
	button.accent {
		background: var(--links);
		color: var(--background-body);
	}
	button.bad {
		background: var(--tone-bad);
		color: var(--background-body);
	}
</style>
