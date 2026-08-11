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

	// talebox is the main hue; islands fan out around it in this order:
	// +1, −1, +2, −2, +3, −3 … × spread.
	const APPS = ["talebox", "auth", "chunk", "media", "vreji", "samn", "zarci"];
	// The locked-in palette (web/common/water.css) — Reset lands here.
	const DEFAULTS = { hue: 150, c_bg: 0.024, c_acc: 0.2, spread: 15 };

	let hue = DEFAULTS.hue,
		c_bg = DEFAULTS.c_bg,
		c_acc = DEFAULTS.c_acc,
		spread = DEFAULTS.spread;

	const KEY = "hue-playground";
	try {
		const s = JSON.parse(localStorage.getItem(KEY));
		if (s) {
			hue = s.hue ?? hue;
			c_bg = s.c_bg ?? c_bg;
			c_acc = s.c_acc ?? c_acc;
			spread = s.spread ?? spread;
		}
	} catch {}
	$: localStorage.setItem(KEY, JSON.stringify({ hue, c_bg, c_acc, spread }));

	// Derived, not stored — the spread slider IS the distribution.
	$: offsets = Object.fromEntries(
		APPS.map((name, i) => [
			name,
			i === 0 ? 0 : Math.ceil(i / 2) * (i % 2 === 1 ? 1 : -1) * spread,
		])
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
	function tokens(mode, h, cbg, cacc) {
		const out = {};
		for (const [name, [l, kind, mul, a]] of Object.entries(RECIPES[mode]))
			out[name] = col(l, (kind === "acc" ? cacc : cbg) * mul, h, a);
		const [tl, tc] = TONE_LC[mode];
		for (const [tone, th] of Object.entries(TONES))
			out[`--tone-${tone}`] = col(tl, tc, th);
		return out;
	}
	const style_of = (mode, h, cbg, cacc) =>
		Object.entries(tokens(mode, h, cbg, cacc))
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
					Object.entries(TONES).map(([tone, th]) => [
						`--tone-${tone}`,
						`oklch(${round(TONE_LC[mode][0])} ${round(TONE_LC[mode][1])} ${th})`,
					])
				),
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
</header>

<div class="panels">
	{#each ["light", "dark"] as mode}
		<section class="panel" style={style_of(mode, hue, c_bg, c_acc)}>
			<h2>{mode}</h2>
			<div class="cards">
				{#each APPS as app}
					<div
						class="card"
						style={style_of(mode, hue + offsets[app], c_bg, c_acc)}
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
