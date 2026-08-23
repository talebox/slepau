<script>
	/**
	 * The atoms playground — `docs/ui/interiors.md`, "The motion layer".
	 *
	 * vreji's dialect — *atoms stream past, each leaving a mark; the trace
	 * becomes the sparkline* — tuned by eye, the way `Gears.svelte` is. The
	 * shared `@comps/Atoms.svelte` is the same component vreji's thresholds
	 * mount, so whatever survives the knobs transplants without rework: the
	 * numbers go into `Atoms.svelte`'s defaults.
	 *
	 * The vocabulary is shared (`interiors.md`, "The grammar"): chunk's dot
	 * radius, its `0.1s × i` stagger, the easing family in
	 * `web/common/styles/home.scss`. Those are the defaults; the knobs are the
	 * ones a dialect might tilt — count, stagger, duration, amplitude, loop.
	 */
	import Atoms from "@comps/Atoms.svelte";

	// The defaults ARE the shipping values — `Atoms.svelte`'s own. A reset lands
	// here, and a copy writes out exactly what the component would import.
	const DEFAULTS = {
		count: 7,
		stagger: 0.1,
		duration: 2,
		amplitude: 1 / 3,
		loop: true,
		width: 240,
	};
	const KEY = "atoms-playground";
	const kept = (key, defaults) => {
		try {
			const s = JSON.parse(localStorage.getItem(key));
			if (s) return { ...defaults, ...s };
		} catch {}
		return { ...defaults };
	};
	let k = kept(KEY, DEFAULTS);
	$: localStorage.setItem(KEY, JSON.stringify(k));

	$: moved = Object.entries(k).filter(([n, v]) => DEFAULTS[n] !== v);

	let copied = false;
	const copy = () => {
		const body = Object.entries(k)
			.filter(([n]) => n !== "width")
			.map(([n, v]) => `\t${n}: ${JSON.stringify(v)},`)
			.join("\n");
		navigator.clipboard
			.writeText(
				`// Atoms.svelte defaults — paste back into the component props.\nconst ATOMS = {\n${body}\n};\n`,
			)
			.then(() => {
				copied = true;
				setTimeout(() => (copied = false), 1500);
			});
	};
	const reset = () => {
		localStorage.removeItem(KEY);
		k = { ...DEFAULTS };
	};

	// Replay: a nonce that remounts the component so a `loop → once` toggle or a
	// duration change restarts the timeline from zero.
	let nonce = 0;
	$: k.loop, k.duration, k.count, (nonce += 1);
</script>

<header>
	<h1>Atoms</h1>
	<p>
		vreji's dialect: atoms stream past, each leaving a mark; the trace becomes
		the sparkline. Turn the knobs until the stream and the trace feel right —
		then copy them into <code>Atoms.svelte</code>.
	</p>
</header>

<section class="room">
	<div class="stage" style="width:{k.width}px">
		{#key nonce}
			<Atoms
				loop={k.loop}
				count={k.count}
				stagger={k.stagger}
				duration={k.duration}
				amplitude={k.amplitude}
				width={k.width}
			/>
		{/key}
	</div>

	<div class="knobs">
		<label>
			<code>count</code>
			<input type="range" min="1" max="16" step="1" bind:value={k.count} />
		</label>
		<label>
			<code>stagger</code>
			<input type="range" min="0" max="0.4" step="0.01" bind:value={k.stagger} />
		</label>
		<label>
			<code>duration</code>
			<input type="range" min="0.5" max="5" step="0.1" bind:value={k.duration} />
		</label>
		<label>
			<code>amplitude</code>
			<input type="range" min="0" max="0.49" step="0.01" bind:value={k.amplitude} />
		</label>
		<label>
			<code>width</code>
			<input type="range" min="120" max="480" step="10" bind:value={k.width} />
		</label>
		<label class="flat">
			<input type="checkbox" bind:checked={k.loop} />
			<span>loop (loading) vs once (empty state)</span>
		</label>
		<span class="actions">
			<button class="accent" on:click={copy}>{copied ? "copied" : "copy"}</button>
			<button on:click={reset} disabled={!moved.length}>reset</button>
		</span>
	</div>
</section>

<style>
	.room {
		max-width: 44em;
		margin: 0 auto;
		padding: 1em;
	}
	.stage {
		border: 1px solid var(--border, #ccc);
		border-radius: 8px;
		padding: 1.5em 1em;
		margin-bottom: 1em;
		background: var(--background);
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
