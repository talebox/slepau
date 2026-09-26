<script>
	/**
	 * **How this family works** — the long form (docs/ui/plan.md, C).
	 *
	 * Every concept in the ceremonies used to be explained at the moment you
	 * were about to change it. That is the right instinct, and it left three
	 * holes: household, copies and spread only mean anything together; none of
	 * it was visible until you were already federated; and the safety line
	 * quoted numbers whose meaning was unreachable.
	 *
	 * So this page owns the narrative and the vocabulary — and it **pays for
	 * itself by shortening the ceremonies**. The prose lives here once: the
	 * draft doc it was proofread in (`docs/ui/plan.md` §The vocabulary) is gone, never
	 * having been in this tree, so this file is the one copy.
	 *
	 * Everything it shows is drawn by the one renderer (`FedMap`) from the
	 * same fictional docs the tests hold to the real shape, so the teaching
	 * cannot drift from the truth.
	 */
	import { onMount } from "svelte";
	import { Link } from "routing";
	import { at } from "./base";
	import FedMap from "@comps/FedMap.svelte";
	import { EXAMPLE, EXAMPLE_MOBILE, TEACH } from "@utils/fed_map";
	import { TIERS } from "./store";

	// Three more fictional truths for the same renderer. The "before": one
	// box, alone — no doc yet, so no pen, but it is still you (the ring).
	const ALONE = {
		...EXAMPLE,
		federated: false,
		nodes: [{ ...EXAMPLE.nodes[0], tier: "member" }],
	};
	// The middle beat: the desktop has joined, the cousin hasn't yet.
	const TWO = {
		...EXAMPLE,
		nodes: EXAMPLE.nodes.filter((n) => n.name !== "tuvok"),
	};
	// And the study's desktop retiring: weight 0 is drawn dashed.
	const DRAIN = {
		...EXAMPLE,
		nodes: EXAMPLE.nodes.map((n) =>
			n.name === "damuh" ? { ...n, weight: 0 } : n,
		),
	};

	// ── the teaching loop ───────────────────────────────────────────────
	// The same morph mechanism every ceremony uses, driven by the fictional
	// beats: the doc never changes, only where the copies are. It plays when
	// scrolled to, once — never on a loop — and settles on a replay control.
	const STEP = 2000; // three beats, six seconds

	let beat = 0;
	let played = false;
	let timer = null;
	let stage;

	function play() {
		clearInterval(timer);
		beat = 0;
		timer = setInterval(() => {
			if (beat + 1 < TEACH.length) beat += 1;
			else {
				clearInterval(timer);
				timer = null;
				played = true;
			}
		}, STEP);
	}

	// A reader stepping by hand has taken the wheel: stop driving.
	function jump(i) {
		clearInterval(timer);
		timer = null;
		played = true;
		beat = i;
	}

	onMount(() => {
		const io = new IntersectionObserver(
			(entries) => {
				if (played || timer || !entries.some((e) => e.isIntersecting)) return;
				io.disconnect();
				play();
			},
			{ threshold: 0.5 },
		);
		io.observe(stage);
		return () => {
			io.disconnect();
			clearInterval(timer);
		};
	});
</script>

<!-- Starts past the gear's corner — the notch discipline, docs/ui/chrome.md. -->
<h1 class="notch-clear">How this family works</h1>

<div class="container">
	<!-- All plain: a box means "you can act here", and this page is the
	     reading room — nothing on it acts. Told as one tale, in order:
	     boxes join one by one (one, the study's, the cousin's), then life
	     with them — a photo landing, who takes how much, the box that
	     travels — then trust (tiers), then the law (the document), then
	     writing (the pen, datasets). Short beats, one picture per idea,
	     the punchline in the caption. Each section hands into the next;
	     don't reorder one without moving its hinges. -->
	<div class="slice plain">
		<h2>One box</h2>
		<p>You start with one <b>box</b> — a machine holding some of your things.</p>
		<p>It sits in one <b>household</b>: one roof and everything under it.</p>
		<FedMap doc={ALONE} max="9rem" title="One box, alone in one household.">
			This is you. Cozy. One fire away from nothing.
		</FedMap>
	</div>

	<div class="slice plain">
		<h2>A second box</h2>
		<p>
			You create an <b>invite</b> 🎟, spawn talebox on the old desktop in
			the study, then come back and approve it 🤝. This approval is
			called a <b>ceremony</b>, but let's not get ahead of ourselves
			yet... 🤭
		</p>
		<FedMap doc={TWO} max="14rem" title="Two boxes, one household: home.">
			Two boxes, one roof.
		</FedMap>
	</div>

	<div class="slice plain">
		<h2>Where new things land</h2>
		<p>
			From now on, every new thing lands in more than one place. How
			many, and how far, is one rule — the family's, written down once:
		</p>
		<p class="pair">
			<span><b>Copies</b> how many boxes hold it.</span>
			<span class="and">And</span>
			<span><b>Spread</b> how many <i>households</i> it spreads to 🪳.</span>
		</p>
		<p>
			And spread is the one that matters. Your two boxes share a roof —
			two copies in one house is still one fire 🔥 away from destruction
			💥.
		</p>
	</div>

	<div class="slice plain">
		<h2>A third box — the cousin's</h2>
		<p>
			So you need another roof, and you only have the one. Your cousin
			has a spare disk and a different roof — perfect. The family albums,
			though, are none of their business 🙈.
		</p>
		<p>Their box can join anyway. Hold that thought.</p>
		<FedMap
			doc={EXAMPLE}
			max="22rem"
			title="Three boxes in two households: home, and the cousin's."
		>
			Home, and the cousin's.
		</FedMap>
	</div>

	<div class="slice plain">
		<h2>Watch one photo</h2>
		<!-- The one scripted animation: the map, walked through the beats.
		     The doc never changes across them — a box going dark is its dot
		     becoming a socket, plus the tone, plus one sentence. -->
		<div class="loop" bind:this={stage}>
			<FedMap
				doc={EXAMPLE}
				holds={TEACH[beat].holds}
				tone={TEACH[beat].tone}
				max="22rem"
				title="One photo's copies, moving between the two households."
			/>
			<ol class="beats">
				{#each TEACH as b, i}
					<li class:on={i === beat}>
						<button
							on:click={() => jump(i)}
							aria-current={i === beat ? "step" : undefined}
						>
							{b.say}
						</button>
					</li>
				{/each}
			</ol>
			{#if played}
				<button class="replay" on:click={play}>Show me again</button>
			{/if}
		</div>
		<p class="hint">
			A filled dot is a copy; a dashed socket is one that should be there
			and isn't.
		</p>
	</div>

	<div class="slice plain">
		<h2>Big disks, little disks</h2>
		<p>Which boxes take the new thing? The bigger ones, more often.</p>
		<p>
			Each box carries a <b>weight</b> — its share of what's new, decided
			on its invite 🎟. Twice the disk, twice the share.
		</p>
		<FedMap
			doc={DRAIN}
			max="22rem"
			title="The same family, with the study's box drawn dashed — it is draining."
		>
			The desktop in the study has seen some winters, so its weight is
			down to zero — <b>draining</b>: it keeps every copy it holds, takes
			nothing new, and we suck all the data out of it <i>gently</i> 🍂.
		</FedMap>
	</div>

	<div class="slice plain">
		<h2>Boxes that travel</h2>
		<p>
			A <b>mobile</b> box travels 🚗. Its copies never count toward
			safety — otherwise your photos are "safe" right up until they drive
			away 💨.
		</p>
		<FedMap
			doc={EXAMPLE_MOBILE}
			max="24rem"
			title="The same family, with a mobile box hovering above home's plot on a dashed tether."
		>
			<code>gutuk</code> is a box in a rucksack 🎒: it holds copies, and
			none of them count.
		</FedMap>
	</div>

	<div class="slice plain">
		<h2>What a tier is</h2>
		<p>
			Now, the held thought: the cousin's box keeps your photo and cannot
			open it.
		</p>
		<p>
			That's its <b>tier</b>: which keys 🔑 a box holds. A key you've
			handed over is handed over — a tier is not a setting you can flip
			back.
		</p>
		<FedMap
			doc={EXAMPLE}
			max="22rem"
			title="The three boxes again — two windows lit, the cousin's dark."
		>
			The windows say it: lit means the box can read what it keeps.
			<code>tuvok</code>'s is dark.
		</FedMap>
		<dl>
			{#each TIERS as t}
				<dt><span class="tier {t.tier}">{t.tier}</span></dt>
				<dd>
					{#if t.by_link}
						{t.means}
					{:else}
						Holds the pen — we're getting there.
					{/if}
				</dd>
			{/each}
		</dl>
	</div>

	<div class="slice plain">
		<h2>The document and its ceremonies</h2>
		<p>
			Who's in, which tier each box holds, where copies go — somebody has
			to write all that down.
		</p>
		<p>
			<b>The document</b> 📜 is a signed file only one box may modify.
			Every ceremony rewrites it, and every rewrite is a new
			<b>epoch</b> — a box still on an old one is cast out 🫸.
		</p>
	</div>

	<div class="slice plain">
		<h2>The pen</h2>
		<p>
			That "only one box" is the house rule: every pile of things here is
			written by one <b>pen</b> ✏️ at a time — the right to write that
			pile.
		</p>
		<p>
			The document is a pile like any other. The box holding <i>its</i>
			pen is <b>root</b>.
		</p>
		<FedMap
			doc={EXAMPLE}
			focus={{ nodes: ["lusab"] }}
			max="18rem"
			title="The family, with root's box in focus — the little pen at its shoulder."
		>
			The box that signs is root — the little pen at its shoulder.
		</FedMap>
		<p>
			Every joining box learns root's fingerprint from its invite, and
			from then on refuses any document not signed by it.
		</p>
	</div>

	<div class="slice plain">
		<h2>Datasets</h2>
		<p>
			A <b>dataset</b> is one box's pile of things — its photos, its
			notes. Its pen starts with the box that made it.
		</p>
		<p>
			A dataset can also carry its own copies and spread — the family's
			rule is just the default.
		</p>
	</div>

	<div class="slice plain">
		<h2>The whole tale</h2>
		<p>
			Boxes in households 🏘️. Copies with spread. One signed document,
			and one pen per pile, moved on purpose. Have fun :)
		</p>
		<div class="ceremonies">
			<Link to={at("/fed")}>← Back to the family</Link>
		</div>
	</div>
</div>

<style>
	/* A chapter, not a control panel: prose line-height, sections spaced
	   wider than the paragraphs inside them, and every map given air —
	   the pictures are the lulls between the beats. */
	.container {
		display: flex;
		flex-flow: column;
		gap: 3em;
		max-width: 46em;
		line-height: 1.6;
	}
	.container :global(figure.fed-map) {
		margin: 1em auto;
	}
	.hint {
		font-size: 0.85em;
		opacity: 0.75;
	}
	/* The rule, said as a pair — two halves around a quiet "And". */
	.pair {
		display: flex;
		flex-flow: column;
		align-items: center;
		gap: 0.2em;
		text-align: center;
		margin: 1em 0;
	}
	.pair .and {
		font-size: 0.85em;
		opacity: 0.6;
	}
	dl {
		display: grid;
		grid-template-columns: max-content 1fr;
		gap: 0.6em 1em;
		margin: 0.5em 0 1em;
	}
	dt {
		font-weight: bold;
		opacity: 0.85;
	}
	dd {
		margin: 0;
	}
	.tier {
		border-radius: 6px;
		padding: 0.1em 0.5em;
		font-size: 0.8em;
		background: #8884;
	}
	.tier.member {
		background: color-mix(in oklab, var(--links) 40%, transparent);
	}
	.tier.root {
		background: color-mix(in oklab, var(--tone-warn) 40%, transparent);
	}
	/* Three moments of one photo: the map plus its sentences. The active
	   one is simply the one at full strength — the tone lives in the map. */
	.loop {
		display: flex;
		flex-flow: column;
		gap: 0.6em;
		margin: 0.5em 0;
	}
	.beats {
		display: flex;
		flex-flow: column;
		gap: 0.5em;
		margin: 0;
	}
	.beats button {
		background: none;
		border: none;
		margin: 0;
		padding: 0;
		font: inherit;
		color: inherit;
		text-align: left;
		cursor: pointer;
		opacity: 0.5;
		transition: opacity 0.35s ease;
	}
	.beats .on button {
		opacity: 1;
	}
	.replay {
		align-self: start;
		font-size: 0.85em;
	}
	.ceremonies {
		display: flex;
		gap: 1em;
		flex-wrap: wrap;
	}
</style>
