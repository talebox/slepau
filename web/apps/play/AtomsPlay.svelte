<script>
	/**
	 * The atoms playground — `docs/ui/interiors.md`, "The motion layer",
	 * sequencing step 1: the five choreographies, tuned by eye. Pays triple:
	 * guest-door heroes, empty states, and the dive's stage material.
	 *
	 * Two rules, same as the gears room: it mounts the **real component**
	 * (`@comps/Atoms.svelte`), and the knobs are the **real defaults**
	 * (`@utils/atoms`' KNOBS) — so whatever survives the sliders transplants
	 * without rework: a copy writes out exactly the KNOBS entry the solver
	 * would ship. Each stage takes its island's hue offset from the registry,
	 * the same tilt the island's own threshold has.
	 */
	import Atoms from "@comps/Atoms.svelte";
	import { DIALECTS, KNOBS } from "@utils/atoms";
	import { REGISTRY } from "@stores/registry";

	const names = Object.keys(DIALECTS);
	const HUE = Object.fromEntries(REGISTRY.map((e) => [e.name, e.hue_offset ?? 0]));
	const LINES = {
		chunk: "links close, a graph grows — a thought forming",
		media: "settle into a grid — matter finding its shelf",
		vreji: "moments ping in, the trace extends — time, recorded",
		auth: "two sides gather, a ring closes — the handshake",
		tavla: "words gather into a line — a reply forming",
	};

	// [min, max, step] per knob name; a dialect renders the ones its KNOBS
	// entry carries, so a new knob costs one row here and nothing else.
	const SLIDERS = {
		count: [1, 16, 1],
		stagger: [0, 0.4, 0.01],
		duration: [0.5, 5, 0.1],
		amplitude: [0, 0.49, 0.01],
		width: [120, 480, 10],
		pulse: [0, 5, 0.1],
		span: [30, 90, 1],
		spread: [6, 26, 1],
		lead: [0.05, 0.95, 0.01],
		drop: [4, 40, 1],
		sway: [0, 80, 1],
		jitter: [0, 1, 0.01],
		ring_r: [6, 20, 1],
		apart: [6, 50, 1],
		meet: [0.3, 0.95, 0.01],
	};

	const KEY = (d) => `atoms-playground:${d}`;
	const kept = (d) => {
		try {
			const s = JSON.parse(localStorage.getItem(KEY(d)));
			if (s) return { ...KNOBS[d], ...s };
		} catch {}
		return { ...KNOBS[d] };
	};

	let dialect = names[0];
	let k = kept(dialect);
	let loop = true;
	function select(d) {
		dialect = d;
		k = kept(d);
	}
	$: localStorage.setItem(KEY(dialect), JSON.stringify(k));
	$: moved = Object.entries(k).filter(([n, v]) => KNOBS[dialect][n] !== v);

	let copied = false;
	const copy = () => {
		const body = Object.entries(k)
			.map(([n, v]) => `${n}: ${JSON.stringify(v)}`)
			.join(", ");
		navigator.clipboard
			.writeText(
				`// @utils/atoms — KNOBS.${dialect}, tuned in the playground.\n${dialect}: { ${body} },\n`,
			)
			.then(() => {
				copied = true;
				setTimeout(() => (copied = false), 1500);
			});
	};
	const reset = () => {
		localStorage.removeItem(KEY(dialect));
		k = { ...KNOBS[dialect] };
	};

	// Replay: a nonce that remounts the component so a dialect/loop/timing
	// change restarts the timeline from zero. The other knobs tune live —
	// mid-flight, which is exactly how you judge them — and the button is
	// for the once case, where the settled pose is the thing being judged.
	let nonce = 0;
	$: dialect, loop, k.duration, k.count, (nonce += 1);
</script>

<header>
	<h1>Atoms</h1>
	<p>
		Slepau means atoms, and the dots are slepau: one grammar, five dialects —
		each island choreographing the same seven dots by its noun. Turn the knobs
		until a dialect reads as its line below, then copy its entry into
		<code>@utils/atoms</code>.
	</p>
</header>

<section class="room">
	<nav class="dialects">
		{#each names as n}
			<button class:active={n === dialect} on:click={() => select(n)}>{n}</button>
		{/each}
	</nav>
	<p class="line">{LINES[dialect]}</p>

	<div
		class="stage"
		class:wide={dialect === "vreji"}
		style="--hue-offset: {HUE[dialect] ?? 0}"
	>
		{#key nonce}
			<Atoms {dialect} {loop} width={k.width ?? 240} knobs={k} />
		{/key}
	</div>

	<div class="knobs">
		{#each Object.keys(KNOBS[dialect]) as name (dialect + name)}
			{#if SLIDERS[name]}
				<label>
					<code>{name} <span class="val">{k[name]}</span></code>
					<input
						type="range"
						min={SLIDERS[name][0]}
						max={SLIDERS[name][1]}
						step={SLIDERS[name][2]}
						bind:value={k[name]}
					/>
				</label>
			{/if}
		{/each}
		<label class="flat">
			<input type="checkbox" bind:checked={loop} />
			<span>loop (loading) vs once (empty state)</span>
		</label>
		<span class="actions">
			<button on:click={() => (nonce += 1)}>replay</button>
			<button class="accent" on:click={copy}>{copied ? "copied" : "copy"}</button>
			<button on:click={reset} disabled={!moved.length}>reset</button>
		</span>
	</div>
</section>

<style>
	header {
		max-width: 44em;
		margin: 0 auto;
		padding: 1em 1em 0;
	}
	.room {
		max-width: 44em;
		margin: 0 auto;
		padding: 1em;
	}
	.dialects {
		display: flex;
		gap: 0.5em;
		margin-bottom: 0.5em;
	}
	.dialects button.active {
		font-weight: bold;
		outline: 1px solid var(--selection);
	}
	.line {
		margin: 0 0 0.8em;
		color: var(--text-muted, #888);
		font-style: italic;
	}
	.stage {
		border: 1px solid var(--border, #ccc);
		border-radius: 8px;
		padding: 1.5em 1em;
		margin-bottom: 1em;
		background: var(--background);
	}
	/* vreji is a strip and wants its box's width; the pictures keep a
	   postcard's. */
	.stage:not(.wide) {
		max-width: 300px;
		margin-inline: auto;
		margin-bottom: 1em;
	}
	.knobs {
		display: grid;
		grid-template-columns: 1fr 1fr;
		gap: 0.5em 1em;
	}
	@media (max-width: 500px) {
		.knobs {
			grid-template-columns: 1fr;
		}
	}
	.knobs label {
		display: flex;
		flex-direction: column;
		gap: 0.2em;
		font-size: 0.9em;
	}
	.knobs label.flat {
		flex-direction: row;
		align-items: center;
		gap: 0.4em;
		grid-column: 1 / -1;
	}
	.knobs code {
		opacity: 0.7;
	}
	.knobs .val {
		opacity: 0.8;
		font-weight: bold;
	}
	.knobs input[type="range"] {
		width: 100%;
	}
	.actions {
		grid-column: 1 / -1;
		display: flex;
		gap: 0.5em;
	}
	button.accent {
		font-weight: bold;
	}
</style>
