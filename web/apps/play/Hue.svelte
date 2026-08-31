<script>
	/**
	 * The hue playground — docs/ui/plan.md, sequencing step 1.
	 *
	 * One MAIN hue paints the whole box; each island tilts it by a small
	 * offset. This page exists so the palette is chosen by eye on real
	 * water.css elements *before* anything is tokenized into `@styles` —
	 * "play first, tokenize after". The one RECIPES table below both
	 * paints the preview and generates the `Copy CSS` export, so what you
	 * chose is exactly what gets frozen.
	 */
	import { gear_path } from "@utils/utils_svg";
	import Gears from "@comps/Gears.svelte";
	import { HUES, SIZES } from "@stores/registry";

	// talebox is the main hue; the rest fan out around it. The list is the
	// registry's fan (islands + doors), ordered by fan position — |offset|
	// ascending, positive before negative — so a new app shows up here by
	// getting a hue, not by being remembered.
	const APPS = Object.keys(HUES).sort(
		(a, b) => Math.abs(HUES[a]) - Math.abs(HUES[b]) || HUES[b] - HUES[a]
	);
	// The locked-in palette (web/common/optics/styles/water.css) — Reset lands here.
	const DEFAULTS = { hue: 150, c_bg: 0.024, c_acc: 0.2, spread: 15 };

	let hue = DEFAULTS.hue,
		c_bg = DEFAULTS.c_bg,
		c_acc = DEFAULTS.c_acc,
		spread = DEFAULTS.spread;

	/**
	 * The machine's own scalars — the second half of this page.
	 *
	 * They are numbers and not colours because their hue isn't ours to fix: the
	 * rim takes the *safety* hue, a gear takes its island's. So water.css ships
	 * lightnesses and chroma multipliers, and the element that knows the hue
	 * composes the oklch(). Same reason the rest of this table works at all.
	 *
	 * Why they are here rather than in Gears.svelte's own dark-mode block,
	 * where they used to live: a component that decides light-vs-dark from
	 * `prefers-color-scheme` can only ever show you the theme your browser is
	 * in. These panels each paint a theme, so with the numbers up here you get
	 * both machines at once — which is the only honest way to judge a cut whose
	 * whole problem is that the two themes have headroom in opposite
	 * directions.
	 */
	const MACHINE = {
		light: {
			"--rim-l": 0.8,
			"--rim-cm": 0.25,
			"--etch-floor-d": -0.26,
			"--etch-d": 0.44,
			"--etch-cm": 0.55,
			"--grain-d": -0.1,
			"--grain-w": 0.5,
			"--sel-l": 0.5,
			"--sel-cm": 2.3,
			"--hov-l": 0.8,
			"--hov-cm": 0.9,
		},
		dark: {
			"--rim-l": 0.3,
			"--rim-cm": 0.3,
			"--etch-floor-d": 0.12,
			"--etch-d": 0.31,
			"--etch-cm": 0.7,
			"--grain-d": 0.1,
			"--grain-w": 0.5,
			"--sel-l": 0.68,
			"--sel-cm": 1.4,
			"--hov-l": 0.3,
			"--hov-cm": 0.65,
		},
	};
	/**
	 * key, label, min, max, step.
	 *
	 * The ranges are deliberately past the useful end. A knob resting on its
	 * stop tells you nothing — you can't see whether the answer is there or
	 * beyond — so every one of these has room to be obviously wrong.
	 *
	 * Note the chroma multipliers ride --c-acc (0.2), and oklch's gamut at these
	 * lightnesses runs out somewhere around ×1.3. Past that the paint stops
	 * changing however far the slider goes; that is the display clipping, not
	 * the range being short.
	 */
	const MACHINE_KNOBS = [
		["--rim-l", "Rim lightness", 0, 1, 0.01],
		["--rim-cm", "Rim chroma ×", 0, 3, 0.05],
		["--etch-floor-d", "Groove floor ±", -0.5, 0.5, 0.01],
		["--etch-d", "Wall step ±", 0, 0.6, 0.01],
		["--etch-cm", "Etch chroma ×", 0, 3, 0.05],
		["--grain-d", "Notch ±", -0.3, 0.3, 0.01],
		["--grain-w", "Notch width", 0, 1.5, 0.01],
		["--sel-l", "Gear line lightness", 0, 1, 0.01],
		["--sel-cm", "Gear line chroma ×", 0, 3, 0.05],
		["--hov-l", "Gear hover lightness", 0, 1, 0.01],
		["--hov-cm", "Gear hover chroma ×", 0, 3, 0.05],
	];
	let machine = structuredClone(MACHINE);
	/**
	 * …and the one knob that isn't a colour: how far the cut's walls sit from
	 * its floor, as a fraction of the cap height. Geometry, so it is a prop on
	 * the machine and lands in `solve_ring`'s default rather than in the CSS —
	 * but it belongs on this page, because relief and tone are the same
	 * judgement. It is one number for both themes: a groove doesn't get deeper
	 * when the lights go out.
	 */
	let cut = 0.1;
	/** the rim's finish: how many notches are scattered over it, and how long */
	let grain = 100;
	let grain_len = 0.18;
	/** …and how much room it leaves the rim's words, as a share of their arc */
	let clear = 0.2;
	/** the machine's other channel, so the rim can be watched taking the state */
	let safety = null;
	let etch = false;
	const KEY = "hue-playground";
	try {
		const s = JSON.parse(localStorage.getItem(KEY));
		if (s) {
			hue = s.hue ?? hue;
			c_bg = s.c_bg ?? c_bg;
			c_acc = s.c_acc ?? c_acc;
			spread = s.spread ?? spread;
			cut = s.cut ?? cut;
			grain = s.grain ?? grain;
			grain_len = s.grain_len ?? grain_len;
			clear = s.clear ?? clear;
			for (const mode of ["light", "dark"])
				machine[mode] = { ...machine[mode], ...(s.machine?.[mode] ?? {}) };
		}
	} catch {}
	$: localStorage.setItem(
		KEY,
		JSON.stringify({ hue, c_bg, c_acc, spread, cut, grain, grain_len, clear, machine })
	);

	// Derived, not stored — the registry's offsets were frozen at spread 15,
	// so the slider scales that frozen fan instead of re-deriving it from
	// list order. At 15 these are the registry's exactly.
	$: offsets = Object.fromEntries(
		APPS.map((name) => [name, (HUES[name] / 15) * spread])
	);

	/**
	 * The one table: water.css token -> [lightness, chroma source, chroma
	 * multiplier, alpha?]. "bg" rides the ground-chroma slider (the tint
	 * everything sits on), "acc" the accent one. OKLCH keeps perceived
	 * lightness constant across hue rotation, so islands differ in
	 * temperature, never in legibility.
	 */
	const RECIPES = {
		light: {
			"--background-body": [0.99, "bg", 1],
			"--background": [0.955, "bg", 1],
			"--background-alt": [0.975, "bg", 1],
			"--text-main": [0.32, "bg", 1],
			"--text-bright": [0.13, "bg", 1],
			"--text-muted": [0.55, "bg", 1],
			"--links": [0.55, "acc", 1],
			"--focus": [0.6, "acc", 1, 0.67],
			"--selection": [0.85, "acc", 0.5],
			"--border": [0.88, "bg", 1],
			"--button-base": [0.9, "bg", 1.5],
			"--button-hover": [0.8, "bg", 1.5],
			"--form-placeholder": [0.6, "bg", 1],
			"--form-text": [0.2, "bg", 1],
			"--code": [0.45, "acc", 1],
			"--scrollbar-thumb": [0.75, "bg", 1],
		},
		dark: {
			"--background-body": [0.27, "bg", 1],
			"--background": [0.23, "bg", 1],
			"--background-alt": [0.25, "bg", 1],
			"--text-main": [0.87, "bg", 0.5],
			"--text-bright": [0.98, "bg", 0.3],
			"--text-muted": [0.68, "bg", 1],
			"--links": [0.72, "acc", 1],
			"--focus": [0.68, "acc", 1, 0.67],
			"--selection": [0.5, "acc", 0.7],
			"--border": [0.45, "bg", 1],
			"--button-base": [0.33, "bg", 1.5],
			"--button-hover": [0.4, "bg", 1.5],
			"--form-placeholder": [0.6, "bg", 1],
			"--form-text": [0.95, "bg", 0.3],
			"--code": [0.8, "acc", 1],
			"--scrollbar-thumb": [0.35, "bg", 1],
		},
	};

	// Status tones never rotate with the hue — green must always mean
	// safe. Same lightness/chroma recipe as the palette so they sit *in*
	// it rather than beside it.
	const TONES = { ok: 150, warn: 85, bad: 25 };
	const TONE_LC = { light: [0.55, 0.16], dark: [0.72, 0.15] };

	const round = (x) =>
		typeof x === "number" ? Math.round(x * 1000) / 1000 : x;
	const col = (l, c, h, a) =>
		`oklch(${round(l)} ${round(c)} ${round(h)}${a ? ` / ${a}` : ""})`;

	/** Pure, so template calls re-run on every slider move. */
	function tokens(mode, h, cbg, cacc, mach) {
		// The hue itself, and not only the colours built from it: anything that
		// composes its own oklch() downstream (every gear, the rim) reads --h,
		// and --h resolves where it is declared — so overriding --hue alone up
		// here would never reach it.
		const out = { "--hue": h, "--h": h };
		for (const [name, [l, kind, mul, a]] of Object.entries(RECIPES[mode]))
			out[name] = col(l, (kind === "acc" ? cacc : cbg) * mul, h, a);
		const [tl, tc] = TONE_LC[mode];
		for (const [tone, th] of Object.entries(TONES)) {
			out[`--tone-${tone}`] = col(tl, tc, th);
			// the bare hue too: the machine's rim shades itself around it
			out[`--tone-${tone}-h`] = th;
		}
		Object.assign(out, mach[mode]);
		return out;
	}
	// `mach` is passed at every call site rather than defaulted to `machine`:
	// Svelte re-runs a template expression when something *named in it*
	// changes, and a default argument is named in here, where it can't be seen.
	// Defaulted, the knobs only landed on reload.
	const style_of = (mode, h, cbg, cacc, mach) =>
		Object.entries(tokens(mode, h, cbg, cacc, mach))
			.map(([k, v]) => `${k}:${v}`)
			.join(";");

	/** The freeze artifact: same recipe, symbolic form — two chroma
	 * knobs at the top, every token referencing them, ready for
	 * water.css. Pasting it back is a diff, not a transcription. */
	function export_css() {
		const h = "calc(var(--hue) + var(--hue-offset, 0))";
		const chroma_of = (kind, mul) =>
			kind === "acc"
				? mul === 1
					? "var(--c-acc)"
					: `calc(var(--c-acc) * ${mul})`
			: mul === 1
				? "var(--c-bg)"
				: `calc(var(--c-bg) * ${mul})`;
		const block = (mode, indent) =>
			Object.entries({
				...Object.fromEntries(
					Object.entries(RECIPES[mode]).map(([name, [l, kind, mul, a]]) => [
						name,
						`oklch(${round(l)} ${chroma_of(kind, mul)} ${h}${a ? ` / ${a}` : ""})`,
					])
				),
				...Object.fromEntries(
					Object.entries(TONES).flatMap(([tone, th]) => [
						[
							`--tone-${tone}`,
							`oklch(${round(TONE_LC[mode][0])} ${round(TONE_LC[mode][1])} ${th})`,
						],
						[`--tone-${tone}-h`, th],
					])
				),
				// scalars, verbatim — the machine composes its own oklch()
				...machine[mode],
			})
				.map(([k, v]) => `${indent}${k}: ${v};`)
				.join("\n");
		const islands = APPS.filter((a) => a !== "talebox")
			.map((a) => `.island-${a} { --hue-offset: ${offsets[a]}; }`)
			.join("\n");
		return `/* Painted in /web/hue — one hue, a small offset per island. */
:root {
	--hue: ${hue};
	--hue-offset: 0;
	--h: calc(var(--hue) + var(--hue-offset));
	--c-bg: ${c_bg};
	--c-acc: ${c_acc};
	--c-btn: calc(var(--c-bg) * 1.5);
${block("light", "\t")}
}
@media (prefers-color-scheme: dark) {
	:root {
${block("dark", "\t\t")}
	}
}
/* Each island tilts the one hue, never repaints. */
${islands}
`;
	}

	let copied = false;
	function copy() {
		navigator.clipboard.writeText(export_css()).then(() => {
			copied = true;
			setTimeout(() => (copied = false), 1500);
		});
	}

	function reset() {
		localStorage.removeItem(KEY);
		({ hue, c_bg, c_acc, spread } = DEFAULTS);
		machine = structuredClone(MACHINE);
		cut = 0.1;
		grain = 100;
		grain_len = 0.18;
		clear = 0.2;
	}

	const GEAR = gear_path({
		radius: 5,
		teeth: 9,
		toothHeight: 1.6,
		toothWidth: 2,
		center: [8, 8],
	});
	const sign = (n) => (n > 0 ? `+${n}` : `${n}`);
</script>

<header>
	<h1>
		<svg viewBox="0 0 16 16" class="gear title-gear"><path d={GEAR} /></svg>
		Hue
	</h1>
	<p>
		One hue, a small offset per island.<br />
		Drag until it looks right, then copy the tokens.
	</p>

	<div class="controls">
		<label class="wide">
			Hue <code>{hue}</code>
			<input type="range" min="0" max="360" bind:value={hue} />
		</label>
		<label>
			Ground chroma <code>{c_bg}</code>
			<input type="range" min="0" max="0.06" step="0.002" bind:value={c_bg} />
		</label>
		<label>
			Accent chroma <code>{c_acc}</code>
			<input type="range" min="0" max="0.3" step="0.005" bind:value={c_acc} />
		</label>
		<label title="How far the islands fan out around the main hue: +1, −1, +2, −2… × N">
			Fan out ±<code>{spread}</code>
			<input type="range" min="0" max="90" bind:value={spread} />
		</label>
		<span class="actions">
			<button on:click={copy}>{copied ? "Copied!" : "Copy CSS"}</button>
			<button on:click={reset}>Reset</button>
		</span>
	</div>

	<div class="controls">
		<label class="flat">
			<input type="checkbox" bind:checked={etch} /> Etch the rim
		</label>
		<label
			title="geometry, not colour — this one lands in solve_ring's default, not in the CSS"
		>
			Cut relief <code>{cut}</code>
			<input type="range" min="0" max="0.4" step="0.005" bind:value={cut} />
		</label>
		<label title="short marks scattered over the rim band — a worked surface">
			Notches <code>{grain}</code>
			<input type="range" min="0" max="600" step="5" bind:value={grain} />
		</label>
		<label title="as a fraction of the band's width">
			Notch length <code>{grain_len}</code>
			<input type="range" min="0" max="0.8" step="0.01" bind:value={grain_len} />
		</label>
		<label title="the share of each word arc the finish stays off">
			Word room <code>{clear}</code>
			<input type="range" min="0" max="1" step="0.01" bind:value={clear} />
		</label>
		<label class="flat" title="the frame is where safety lives — the rim takes its hue">
			Safety
			<select bind:value={safety}>
				<option value={null}>none</option>
				{#each Object.keys(TONES) as t}<option value={t}>{t}</option>{/each}
			</select>
		</label>
	</div>
	<p class="main-note">
		The machine is the same component the home island mounts, twice — once per
		theme. Its numbers are below each one, because an engraving's whole problem
		is that light and dark have room in <i>opposite</i> directions: at 0.955 there
		is nowhere to put a highlight, at 0.23 nowhere to put a shadow. That is why
		the rim left <code>--background</code> for a mid tone — in the middle of the
		range the cut has somewhere to go both ways, and oklch will actually hold a
		chroma there.
		<br />
		<b>Cut relief</b> is the odd one out — geometry, not colour, so one number
		for both themes and it lands in <code>solve_ring</code>'s default rather
		than in the copied CSS. Turn it with the wall tones, never before them:
		loud tones on a hairline offset read as ink, quiet tones on a wide one read
		as a blur, and only moving both tells you which you have.
	</p>
</header>

<div class="panels">
	{#each ["light", "dark"] as mode}
		<section class="panel" style={style_of(mode, hue, c_bg, c_acc, machine)}>
			<h2>{mode}</h2>

			<div class="stage">
				<Gears
					variant="hero"
					sizes={SIZES}
					layout="ring"
					{safety}
					{etch}
					{cut}
					{grain}
					{grain_len}
					{clear}
				/>
			</div>
			<div class="knobs">
				{#each MACHINE_KNOBS as [key, label, min, max, step]}
					<label>
						<span>{label}</span>
						<input
							type="range"
							{min}
							{max}
							{step}
							bind:value={machine[mode][key]}
						/>
						<code>{machine[mode][key]}</code>
					</label>
				{/each}
			</div>

			<div class="cards">
				{#each APPS as app}
					<div
						class="card"
						style={style_of(mode, hue + offsets[app], c_bg, c_acc, machine)}
					>
						<h3>
							<svg viewBox="0 0 16 16" class="gear"><path d={GEAR} /></svg>
							{app}
							<code class="off-badge"
								>{app === "talebox" ? "main" : sign(offsets[app])}</code
							>
						</h3>
						<p>
							Some text with <a href="#top">a link</a>.
							<small>And muted small print.</small>
						</p>
						<input placeholder="Search…" />
						<div class="row">
							<button>Button</button>
							<button class="accent">Accent</button>
						</div>
						<div class="row dots">
							<span class="dot" style="background: var(--tone-ok)" />
							<span class="dot" style="background: var(--tone-warn)" />
							<span class="dot" style="background: var(--tone-bad)" />
							<code>babab-dabab</code>
						</div>
					</div>
				{/each}
			</div>
		</section>
	{/each}
</div>

<style>
	/* Two panels want the room; water.css caps body at 800px. */
	:global(body) {
		max-width: 1500px;
	}

	header {
		text-align: center;
	}
	.controls {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		justify-content: center;
		gap: 0.5em 1.5em;
		margin-block: 1em;
	}
	.controls label {
		display: inline-flex;
		align-items: center;
		gap: 0.5em;
	}
	.controls .wide input[type="range"] {
		width: min(20em, 60vw);
	}
	.actions {
		display: inline-flex;
		gap: 0.5em;
	}
	.actions input[type="number"] {
		width: 3.5em;
		margin: 0 0 0 0.2em;
		padding: 0 0.2em;
	}

	.panels {
		display: grid;
		grid-template-columns: repeat(auto-fit, minmax(340px, 1fr));
		gap: 1em;
	}
	.panel {
		background: var(--background-body);
		color: var(--text-main);
		border-radius: 12px;
		padding: 1em;
	}
	.panel > h2 {
		margin-top: 0;
		text-transform: capitalize;
		color: var(--text-bright);
	}
	/* the machine asks for one thing: a positioned box. */
	.stage {
		position: relative;
		height: 300px;
		margin-bottom: 0.6em;
	}
	.knobs {
		display: grid;
		gap: 0.15em 0.6em;
		margin-bottom: 1em;
		font-size: 0.8em;
		color: var(--text-muted);
	}
	.knobs label {
		display: grid;
		grid-template-columns: 9.5em 1fr 3.2em;
		align-items: center;
		gap: 0.5em;
	}
	.knobs input[type="range"] {
		width: 100%;
		margin: 0;
	}
	.knobs code {
		text-align: right;
	}
	.controls .flat {
		gap: 0.35em;
	}
	.cards {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(240px, 1fr));
		gap: 0.8em;
	}
	.card {
		background: var(--background);
		color: var(--text-main);
		border: 1px solid var(--border);
		border-radius: 10px;
		padding: 0.8em;
	}
	.card h3 {
		display: flex;
		align-items: center;
		gap: 0.4em;
		margin-block: 0 0.4em;
		color: var(--text-bright);
	}
	.card p {
		margin-block: 0.5em;
	}
	.card small,
	.main-note {
		color: var(--text-muted);
	}
	.off-badge {
		margin-left: auto;
		font-size: 0.75em;
	}

	/* water.css paints inputs/buttons off the vars; these two only add
	   the accent usages the apps will have. */
	input[type="range"] {
		accent-color: var(--links);
	}
	button.accent {
		background: var(--links);
		color: var(--background-body);
	}

	.row {
		display: flex;
		align-items: center;
		gap: 0.5em;
	}
	.dots {
		margin-top: 0.5em;
	}
	.dot {
		width: 0.75em;
		height: 0.75em;
		border-radius: 99px;
		flex-shrink: 0;
	}

	.gear {
		width: 1em;
		height: 1em;
		fill: var(--links);
		animation: rotate 30s linear infinite;
		transform-origin: center;
		transform-box: fill-box;
	}
	.title-gear {
		fill: currentColor;
		width: 0.9em;
		height: 0.9em;
	}
	@keyframes rotate {
		to {
			transform: rotate(360deg);
		}
	}
</style>
