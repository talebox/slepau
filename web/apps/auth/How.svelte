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
	 * So this page owns the narrative and the vocabulary — and it **pays for
	 * itself by shortening the ceremonies**. The custody theory came out of
	 * `NodeInvites`, the split-brain theory out of `Flip`; each kept one line
	 * and a link here.
	 *
	 * Everything it shows is written from the same fictional docs the tests
	 * hold to the real shape, so the teaching cannot drift from the truth.
	 */
	import { Link } from "routing";
	import { at } from "./base";
	import { EXAMPLE, EXAMPLE_MOBILE, TEACH } from "@utils/fed_map";
	import { TIERS } from "./store";

	// Household then name — the same ordering rule the family page uses, so
	// the same doc always reads the same way.
	function by_household(nodes) {
		const m = new Map();
		for (const n of [...nodes].sort(
			(a, b) =>
				a.household.localeCompare(b.household) || a.name.localeCompare(b.name),
		))
			m.set(n.household, [...(m.get(n.household) ?? []), n]);
		return [...m.entries()];
	}
</script>

<!-- Starts past the gear's corner — the notch discipline, docs/ui/chrome.md. -->
<h1 class="notch-clear">How this family works</h1>

<div class="container">
	<div class="slice">
		<p>
			A <b>box</b> is a machine holding some of your things. A
			<b>household</b> is where it sits — a house, a flat, the shed. The
			difference matters: two copies in one house are one fire.
		</p>
		<p><b>A family of three could look like this:</b></p>
		<dl class="map">
			{#each by_household(EXAMPLE.nodes) as [household, nodes] (household)}
				<dt>{household}</dt>
				<dd>
					{#each nodes as node (node.name)}
						<span class="box">
							<code>{node.name}</code>
							<span class="tier {node.tier}">{node.tier}</span>
						</span>
					{/each}
				</dd>
			{/each}
		</dl>
	</div>

	<div class="slice">
		<h2>Copies, and spread</h2>
		<p>
			<b>Copies</b> is how many boxes hold a thing. <b>Spread</b> is how
			many <i>households</i> those boxes are in — and spread is the one
			that matters. Three copies in one house is still one fire.
		</p>
		<p><b>One photo, three moments:</b></p>
		<ol class="beats">
			{#each TEACH as beat}
				<li class:bad={beat.tone === "bad"}>
					{beat.say}
					<span class="houses">
						{#each EXAMPLE.nodes as n (n.name)}
							<span class="house" class:holds={beat.holds[n.name]}>
								{n.household}
							</span>
						{/each}
					</span>
				</li>
			{/each}
		</ol>
		<p class="hint">Filled means a copy lives in that house.</p>
		<p class="hint">
			You set both once, not per photo. Every new thing lands to match,
			and you're told when it can't.
		</p>
	</div>

	<div class="slice">
		<h2>What a tier is</h2>
		<p>
			<b>A tier is not a permission level.</b> It's which keys that box
			holds — and a key you've handed over is handed over.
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
			It keeps a full, verified copy of everything and can read none of it
			— perfect for a cousin with a spare disk.
		</p>
	</div>

	<div class="slice">
		<h2>The document, and the epoch</h2>
		<p>
			One signed file says who's in, who holds which pen, and where copies
			go. Every ceremony rewrites it and signs the next <b>epoch</b>,
			which fences out every box still on the old one — that fence is how
			anything is ever taken back.
		</p>
		<p>
			The box signing it is <b>root</b>. Every joining box learns root's
			fingerprint from its invite and refuses anything not signed by it —
			so if you read an invite over the phone, read that part out loud too.
		</p>
		<p>
			<b>The root secret never travels.</b> A second box gets it from the
			recovery kit, in person, or not at all — that's its own ceremony,
			on the family page.
		</p>
	</div>

	<div class="slice">
		<h2>Who holds which pen</h2>
		<p>
			A dataset belongs to the box that made it. Moving the pen is a
			<b>checkout</b>, decided ahead of time; moving it back is a
			<b>return</b>.
		</p>
		<p>
			<b>Never automatic.</b> A machine that grabs a pen on a guess writes
			two histories of the same thing.
		</p>
		<h3>Why a flip can be refused</h3>
		<p>
			A box stops writing when it <i>hears</i> about the move — so a flip
			it never hears means two boxes writing the same dataset. That's a
			<b>split brain</b>, and it's refused outright.
		</p>
		<p>
			A <b>dead</b> box can't split anything. An <b>asleep</b> one —
			unplugged, rebooting, bad wifi — can, and will. Only you can tell
			the two apart, which is why the flip ceremony makes you type the
			name.
		</p>
	</div>

	<div class="slice">
		<h2>Boxes that travel</h2>
		<p>
			A <b>mobile</b> box travels, so its pins never count toward safety
			— otherwise your photos are "safe" right up until they drive away.
		</p>
		<dl class="map">
			{#each by_household(EXAMPLE_MOBILE.nodes) as [household, nodes] (household)}
				<dt>{household}</dt>
				<dd>
					{#each nodes as node (node.name)}
						<span class="box">
							<code>{node.name}</code>
							<span class="tier {node.tier}">{node.tier}</span>
							{#if node.mobile}<span class="hint">mobile</span>{/if}
						</span>
					{/each}
				</dd>
			{/each}
		</dl>
		<p class="hint">
			<code>gutuk</code> is a Pi in a rucksack: it holds copies, and none
			of them count.
		</p>
		<p>
			A box's <b>share of new data</b> scales with its disk — twice the
			disk, twice the share. Zero means <b>draining</b>: it keeps what it
			has and takes nothing new, which is how you retire a machine gently.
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
	/* The map, in writing — same grammar as the family page. */
	.map dt {
		font-weight: normal;
		font-style: italic;
	}
	.map dd {
		display: flex;
		gap: 0.4em 1.4em;
		flex-wrap: wrap;
	}
	.box {
		display: inline-flex;
		align-items: baseline;
		gap: 0.45em;
	}
	/* Three moments of one photo. A chip per household; filled = a copy
	   lives there, warn-toned when the beat is the unsafe one. */
	.beats {
		display: flex;
		flex-flow: column;
		gap: 0.8em;
		margin: 0.5em 0;
	}
	.houses {
		display: flex;
		gap: 0.5em;
		flex-wrap: wrap;
		margin-top: 0.3em;
	}
	.house {
		border-radius: 6px;
		padding: 0.1em 0.5em;
		font-size: 0.8em;
		border: 1px solid color-mix(in oklab, var(--text-main) 30%, transparent);
		opacity: 0.5;
	}
	.house.holds {
		opacity: 1;
		border-color: transparent;
		background: color-mix(in oklab, var(--links) 40%, transparent);
	}
	.beats li.bad .house.holds {
		background: color-mix(in oklab, var(--tone-warn) 40%, transparent);
	}
	.ceremonies {
		display: flex;
		gap: 1em;
		flex-wrap: wrap;
	}
</style>
