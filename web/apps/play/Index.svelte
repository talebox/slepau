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
	import { landed, failed, resolved, remote, work$ } from "@stores/chrome";

	// ── scene 1: the chrome ──

	const TONES = ["ok", "warn", "bad"];
	const DEFAULTS = {
		...KNOBS,
		teeth: 24, // chunk's
		safety: "ok",
		graffiti: 0.5,
		still: false,
		label: "chunk",
	};
	let k = { ...DEFAULTS };

	const KEY = "chrome-playground";
	try {
		const s = JSON.parse(localStorage.getItem(KEY));
		if (s) k = { ...k, ...s };
	} catch {}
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
	function copy() {
		const body = Object.entries(knobs)
			.map(([n, v]) => `\t${n}: ${JSON.stringify(v)},`)
			.join("\n");
		navigator.clipboard.writeText(`export const KNOBS = {\n${body}\n};\n`).then(() => {
			copied = true;
			setTimeout(() => (copied = false), 1500);
		});
	}
	const reset = () => {
		localStorage.removeItem(KEY);
		k = { ...DEFAULTS };
	};

	// ── scene 2: the machine ──

	const APPS = ["auth", "chunk", "media", "vreji"];
	// the sizes the machine is drawn at today (Home.svelte), as gear ratios
	const SIZES = { vreji: 18 / 26, auth: 20 / 26, chunk: 24 / 26, media: 1 };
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
		the top-left corner. The chrome insets itself into the top of it and
		declares what it covers, so the crowding question can actually be seen
		rather than imagined.
	-->
	<div class="stage island">
		<Chrome
			teeth={+k.teeth}
			label={k.label}
			hue={-15}
			safety={k.safety}
			graffiti={+k.graffiti}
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
