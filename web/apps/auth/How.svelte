<script>
	/**
	 * **How this family works** — the long form (docs/ui/federation.md, C).
	 *
	 * Every concept in the ceremonies used to be explained at the moment you
	 * were about to change it. That is the right instinct, and it left three
	 * holes: household, copies and spread only mean anything together; none of
	 * it was visible until you were already federated; and the safety line
	 * quoted numbers whose meaning was unreachable.
	 *
	 * So this page owns the narrative, the vocabulary and the teaching loop —
	 * and it **pays for itself by shortening the ceremonies**. The custody
	 * theory came out of `NodeInvites`, the split-brain theory out of `Flip`;
	 * each kept one line and a link here.
	 *
	 * Every picture on it is the real renderer with a fictional doc in it, so
	 * the teaching picture cannot drift from the truth.
	 */
	import { Link } from "routing";
	import { at } from "./base";
	import FedMap from "@comps/FedMap.svelte";
	import { onMount, onDestroy } from "svelte";
	import { EXAMPLE, EXAMPLE_MOBILE, TEACH } from "@utils/fed_map";
	import { TIERS } from "./store";

	// ── the teaching loop ──
	// One scripted animation, and it is the same morph mechanism driven by
	// fictional docs — not a special case. It plays when scrolled to, once,
	// with a replay control. Never on a loop: a thing that moves when nothing
	// changed teaches the eye to ignore it, and then it can't report the
	// thing that did.
	const BEAT = 2200;
	let step = 0;
	let played = false;
	let timer;
	let stage;

	function play() {
		clearInterval(timer);
		step = 0;
		played = true;
		timer = setInterval(() => {
			if (step >= TEACH.length - 1) clearInterval(timer);
			else step += 1;
		}, BEAT);
	}

	onMount(() => {
		if (!globalThis.IntersectionObserver || !stage) return;
		const io = new IntersectionObserver(([e]) => {
			if (e.isIntersecting && !played) play();
		});
		io.observe(stage);
		return () => io.disconnect();
	});
	onDestroy(() => clearInterval(timer));

	$: frame = TEACH[step];
	$: focus = { nodes: Object.keys(frame.holds), households: [] };
</script>

<!-- Starts past the gear's corner — the notch discipline, docs/ui/chrome.md. -->
<h1 class="notch-clear">How this family works</h1>

<div class="container">
	<div class="slice">
		<FedMap doc={EXAMPLE}>
			A family of three boxes, in three households.
		</FedMap>
		<p>
			A <b>box</b> is a machine that holds some of your things. A
			<b>household</b> is the place it sits in — a house, a flat, the shed.
			The distinction is the whole point: two copies in one house are one
			fire.
		</p>
		<p>
			Each box is a circle, and how it is filled says which keys it ended up
			holding. The soft region behind a group of boxes is the household they
			share. That is the map, and it is the same picture on every screen
			below — the real one, drawn from the document in force.
		</p>
	</div>

	<div class="slice">
		<h2>Copies, and spread</h2>
		<div bind:this={stage}>
			<FedMap
				doc={EXAMPLE}
				holds={frame.holds}
				{focus}
				tone={frame.tone}
				title="One photo, and where its copies are."
			>
				{frame.say}
			</FedMap>
		</div>
		<div class="row">
			<button on:click={play}>Show me again</button>
			<span class="hint">
				{step + 1} of {TEACH.length}
			</span>
		</div>
		<p>
			<b>Copies</b> is how many boxes hold a thing. <b>Spread</b> is how
			many <i>households</i> those boxes are in. Three copies in one house
			is three copies and one fire; two copies in two houses survives the
			fire. That is why the front door's safety line says both, and why the
			second number is the one that matters.
		</p>
		<p class="hint">
			Nothing here is a setting you tune per photo. You say how many copies
			and how far apart, once, and the pool places every new thing to match
			— and tells you when it can't.
		</p>
	</div>

	<div class="slice">
		<h2>What a tier is</h2>
		<p>
			<b>A tier is not a permission level.</b> It is which keys that box ends
			up holding, and a key you have handed over is handed over. There is no
			permission table anywhere in this system, and nothing on this page
			implies one.
		</p>
		<dl>
			{#each TIERS as t}
				<dt><span class="tier {t.tier}">{t.tier}</span> {t.name}</dt>
				<dd>
					{t.means}
					<br />
					<span class="hint">{t.gets}</span>
					{#if !t.by_link}
						<br />
						<span class="hint">
							Not something a link can hand over — see below.
						</span>
					{/if}
				</dd>
			{/each}
		</dl>
		<p>
			<b
				>If you wouldn't hand them the family albums, invite their node as a
				blind holder.</b
			>
			A blind holder is genuinely useful: it keeps a full, verified copy of
			everything and can read none of it. That is the right answer for a
			cousin with a spare disk — and it is the best thing this system does.
			Your photos live on your boxes. Your cousin's box can hold a copy it
			cannot read.
		</p>
	</div>

	<div class="slice">
		<h2>The document, and the epoch</h2>
		<p>
			One signed file decides who is in this family, who holds which pen,
			and where copies go. Every ceremony rewrites it and signs the next
			<b>epoch</b> — and signing epoch+1 fences every box still on the old
			one. That fence is how anything is ever taken back.
		</p>
		<p>
			The box holding the pen for that document is <b>root</b>. Its public
			half is the family's trust anchor: every joining box pins that
			fingerprint from its invite and refuses any document not signed by
			it. That string is the entire root of trust, which is why
			<Link to={at("/fed/invites")}>the invite screen</Link> says to read
			it out loud if you read an invite over the phone.
		</p>
		<p>
			<b>The secret never travels.</b> A second box gets it from the recovery
			kit, in person, or it does not get it — which is why root is not
			offered in the invite form, and has
			<Link to={at("/fed/root")}>its own ceremony</Link>.
		</p>
	</div>

	<div class="slice">
		<h2>Who holds which pen</h2>
		<p>
			A dataset belongs to the box that mints it. Moving it is a
			<b>checkout</b>: you decide, ahead of time, that another box holds the
			pen for a while. Moving it back is a <b>return</b>, and leaves no
			trace in the document.
		</p>
		<p>
			<b>This is never automatic.</b> Nothing here takes a pen because a box
			looks down — a machine that guesses wrong writes two histories of the
			same thing.
		</p>
		<h3>Why a flip can be refused</h3>
		<p>
			A box stops writing when it <i>reads</i> the new document, not when
			we sign it. So a flip the old owner never reads is two boxes taking
			writes for the same dataset, and the two histories only meet later —
			as conflicts, if you're lucky. That is a <b>split brain</b>, and the
			server refuses to sign one outright.
		</p>
		<p>
			Flipping away from a box that is genuinely <b>dead</b> can't split a
			brain that isn't there. Flipping away from one that is merely
			<b>asleep</b> — unplugged, rebooting, on the wrong side of a dropped
			link — can, and will. Partition and death look the same from here;
			only you can tell them apart, which is why
			<Link to={at("/fed/flip")}>the flip screen</Link> makes you type the name.
		</p>
	</div>

	<div class="slice">
		<h2>Boxes that travel</h2>
		<FedMap doc={EXAMPLE_MOBILE} focus={{ nodes: ["gutuk"], households: [] }}>
			A Pi in a rucksack: it holds copies, and none of them count.
		</FedMap>
		<p>
			A <b>mobile</b> box sits outside its household on the map because that
			is what it does. <Link to={at("/fed/pins")}>Pins</Link> on it hold
			copies, and none of them count toward safety — otherwise the pool
			believes your photos are safe and then they drive away.
		</p>
		<p>
			A box's size on the map is its <b>share of new data</b>: a box with
			twice the disk takes twice a normal share. A box set to zero is
			<b>draining</b> — it keeps everything it has and takes nothing new,
			which is how you retire a machine without losing what is on it. It is
			drawn as a dashed outline.
		</p>
	</div>

	<div class="ceremonies">
		<Link to={at("/fed")}>← Back to the family</Link>
	</div>
</div>

<style>
	.container {
		display: flex;
		flex-flow: column;
		gap: 1em;
		max-width: 46em;
	}
	.hint {
		font-size: 0.85em;
		opacity: 0.75;
	}
	.row {
		display: flex;
		align-items: center;
		gap: 0.8em;
		flex-wrap: wrap;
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
	.ceremonies {
		display: flex;
		gap: 1em;
		flex-wrap: wrap;
	}
</style>
