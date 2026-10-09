<script>
	export let style;

	const chips = [{ x: 450, y: 150, w: 100, h: 100 }];
	const n_padspside = 4;
	const pad_size = 10;
	const pad_chip_separation = 5;
	const pads = chips
		.map((c) =>
			Array(n_padspside * 4)
				.fill(0)
				.map((_, i) => ({
					x:
						i / n_padspside < 2
							? c.x +
								c.w * 0.1 +
								(i % n_padspside) *
									((c.w * 0.9) / n_padspside) /**top/bottom*/
							: // The pads on the left need chipx - pad_chipseparation - pad_size, on the right its opposite
								i / n_padspside < 3
								? c.x - pad_chip_separation - pad_size
								: c.x +
									c.w +
									pad_chip_separation /**left/right*/,
					y:
						i / n_padspside < 2
							? // top/bottom needs top to be chipy - pad_separation - padsize
								i / n_padspside < 1
								? c.y - pad_chip_separation - pad_size
								: c.y + c.h + pad_chip_separation
							: // left/right
								c.y +
								c.h * 0.1 +
								(i % n_padspside) * ((c.h * 0.9) / n_padspside),
				})),
		)
		.flat();

	const tl = pads[0];
	const rtl = pads[1];
	const tr = pads[n_padspside - 1];
	const ltr = pads[n_padspside - 2];
	const br = pads[n_padspside * 2 - 1];
	const lbr = pads[n_padspside * 2 - 2];
	const l_all = pads.slice(n_padspside * 2, n_padspside * 3 - 1);
	// Pad separation
	const pad_s = Math.abs(pads[0].x - pads[1].x);

	const traces = [
		`M${tl.x + pad_size / 2} ${tl.y + pad_size / 2}l0 -40l-10 -10l-2000 0`,
		`M${rtl.x + pad_size / 2} ${rtl.y + pad_size / 2}l0 -60l-10 -10l-640 0l-2000 -2000`,
		`M${tr.x + pad_size / 2} ${tr.y + pad_size / 2}l0 -20l400 0l200 -200l2000 0`,
		`M${ltr.x + pad_size / 2} ${ltr.y + pad_size / 2}l0 -30l10 -10l400 0l300 -300l2000 0`,

		`M${br.x + pad_size / 2} ${br.y + pad_size / 2}l10 10l300 0l200 200l2000 0`,
		`M${lbr.x + pad_size / 2} ${lbr.y + pad_size / 2}l0 10l10 10l315 0l200 200l2000 0`,
		// A bus on the left side
		...l_all.map(
			(p, i) =>
				`M${p.x + pad_size / 2} ${p.y + pad_size / 2}l${-100 - i * pad_s * 0.3} 0l${(n_padspside - i - 0.5) * -pad_s} ${(n_padspside - i - 0.5) * pad_s}l0 100l${(i + 0.5) * -pad_s} ${(i + 0.5) * pad_s}l-1000 0`,
		),
	];
</script>

<div class="wrap" {style}>
	<svg
		style="overflow: visible;"
		viewBox="0 0 1000 400"
		aria-label="Glowing chip traces">
		<defs>
			<!-- Soft glow: blur -> color -> blend -->
			<filter id="glow" x="-50%" y="-50%" width="200%" height="200%">
				<feGaussianBlur stdDeviation="4" result="b" />
				<feColorMatrix
					in="b"
					type="matrix"
					values="
					0 0 0 0 0.22
                  	0 0 0 0 0.82
                  	0 0 0 0 1
                  	0 0 0 0.9 0
					"
					result="tint" />
				<feMerge>
					<feMergeNode in="b" />
					<feMergeNode in="SourceGraphic" />
				</feMerge>
			</filter>
		</defs>

		<g style="filter: #url(#glow)">
			{#each traces as t, i}
				<path
					class="trace"
					style="animation-delay: -{(i / traces.length) *
						4}s;animation-direction: {i % 3 === 0
						? 'reverse'
						: 'normal'}"
					d={t} />
				<path
					class="pulse"
					style="animation-delay: -{(i / traces.length) * 4}s;"
					d={t} />
			{/each}
		</g>

		{#each chips as c}
			<rect
				class="chip"
				x={c.x}
				y={c.y}
				width={c.w}
				height={c.h}
				rx="10" />
		{/each}
		<g>
			{#each pads as p}
				<rect
					class="pad"
					x={p.x}
					y={p.y}
					width={pad_size}
					height={pad_size}
					rx="2" />
			{/each}
		</g>
	</svg>
</div>

<style>
	.wrap {
		/* width: 100vw; */
		/* margin-block: -300px; */
		/* aspect-ratio: 1/1; */
		/* margin: auto; */
		position: relative;
	}

	/* subtle grid backdrop (optional) */
	/* .wrap::before {
		content: '';
		position: absolute;
		inset: 0;
		background:
			radial-gradient(circle at 50% 50%, #1a2330 0 1px, transparent 1px) 0
				0/24px 24px,
			radial-gradient(circle at 50% 50%, #0f141c 0 1px, transparent 1px)
				12px 12px/24px 24px;
		opacity: 0.25;
		filter: saturate(0.8) brightness(0.9);
		pointer-events: none;
	} */

	svg {
		width: 100%;
		height: 100%;
		display: block;
	}

	/* base styles */
	.chip {
		fill: var(--button-hover);
		stroke: var(--button-base);
		stroke-width: 2;
		opacity: 0.8;
	}

	.pad {
		fill: var(--button-base);
		opacity: 0.8;
	}

	.trace {
		fill: none;
		stroke: rgb(0, 94, 182);
		stroke-width: 2.2;
		stroke-linecap: round;
		vector-effect: non-scaling-stroke;
		/* dash pattern & animated offset create the traveling pulse */
		stroke-dasharray: 2 28; /* dot + gap */
		animation: dash 2.4s linear infinite;
		opacity: 1;
	}

	/* duplicate stroke via filter group gives a soft glow without heavy box-shadows */

	/* a brighter pulse riding on top */
	.pulse {
		fill: none; /* <- important */
		stroke: #00a3d479;
		stroke-width: 4.5;
		stroke-linecap: round;
		stroke-linejoin: round;
		/* vector-effect: non-scaling-stroke; */
		/* stroke-dasharray: 0 40; single packet */
		animation: flicker 4s ease-in-out infinite;
		/* animation: */
		/* dash var(--speed) linear infinite, */
		/* flicker calc(var(--speed) * 0.5) ease-in-out infinite; */
		/* animation-delay: var(--delay, 0s); */
		/* filter: url(#glowFlicker); */
		/* mix-blend-mode: screen; */
	}

	@media (prefers-color-scheme: dark) {
		.trace {
			stroke: #39d2ff;
		}
		.pulse {
			stroke: #39d1ff83;
		}
	}

	/* animate dash offset */
	@keyframes dash {
		to {
			stroke-dashoffset: -150;
		}
	}

	/* subtle pulse brightness */
	@keyframes flicker {
		0%,
		9%,
		70%,
		79% {
			opacity: 0.8;
		}
		3%,
		73% {
			opacity: 0.7;
		}
		5%,
		75% {
			opacity: 0.9;
		}
		73% {
			opacity: 0.6;
		}
		75% {
			opacity: 0.95;
		}
	}

	/* respect users who prefer reduced motion */
	@media (prefers-reduced-motion: reduce) {
		.trace,
		.pulse {
			animation: none;
			opacity: 0.7;
		}
	}
</style>
