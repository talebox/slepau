<script>
	/**
	 * The safety strip: the home island's one question, *is the family's
	 * data safe?*
	 *
	 * **It is one line, always** (`docs/ui/plan.md`, rule 4): a dot, the
	 * headline, and when the last backup was. The table is a tap away, in a
	 * `<details>`, and amber and red are one line too — their headline *is* the
	 * reason in short ("One household.", "A file is down to its last copy."),
	 * and the sentences behind it are the first thing inside.
	 *
	 * The plan has amber and red arriving pre-expanded. They don't, because a
	 * box that hasn't sealed yet is amber for its whole first day, and a home
	 * screen that opens with a wall of paragraphs every single visit teaches
	 * the eye to scroll past the strip — which costs more than the open table
	 * bought. The dot and the headline carry the state; the tap carries the
	 * detail.
	 *
	 * The payload comes from `GET /vreji/safety` and is fetched **once, by the
	 * island** — the conflicts badge beside this reads the same response, and
	 * one screen asking twice for one truth is two truths waiting to disagree.
	 * `undefined` (no capability, refused) renders nothing at all: silence over
	 * ceremony, rule 2. `down` is the other case and not the same one — the log
	 * this reads isn't answering, so the honest thing is one line saying we
	 * can't tell. An absent strip would read as a safe one.
	 */
	import { bytes_to_pretty } from "@utils/utils";
	import PassedSince from "@comps/PassedSince.svelte";

	/** The `/vreji/safety` payload, or undefined — see above. */
	export let safety = undefined;
	/** The log isn't answering. One line, no table — there is nothing to put in it. */
	export let down = false;

	const tone = { green: "", amber: "warn", red: "bad" };

	/** A row's value, or the honest "not yet" */
	const or_unknown = (v) => (v === undefined || v === null ? "—" : v);
</script>

{#if down}
	<div class="unknown">
		<div class="dot" />
		<span class="headline">Can't tell whether your data is safe.</span>
		<div class="grow" />
		<span class="since">The log isn't answering.</span>
	</div>
{:else if safety}
	<details class="safety">
		<summary>
			<div class="dot {tone[safety.state]}" />
			<span class="headline">{safety.headline}</span>
			<div class="grow" />
			{#if safety.seal}
				<span class="since">
					backed up <PassedSince epoch_seconds={safety.seal.at} /> ago
				</span>
			{:else}
				<span class="since">never backed up</span>
			{/if}
		</summary>

		{#each safety.reasons as reason}
			<p class="reason">{reason}</p>
		{/each}

		<dl>
			<dt>Last backup sealed</dt>
			<dd>
				{#if safety.seal}
					<PassedSince epoch_seconds={safety.seal.at} /> ago
					<small
						>snapshot #{safety.seal.seq}, {safety.seal.chunks} pieces</small
					>
				{:else}
					never
				{/if}
			</dd>

			<dt>Last check for damage</dt>
			<dd>
				{#if safety.scrub}
					<PassedSince epoch_seconds={safety.scrub.at} /> ago
					<small
						>{safety.scrub.checked} file(s), {safety.scrub.corrupt} damaged</small
					>
				{:else}
					never
				{/if}
			</dd>

			<dt>Disk</dt>
			<dd>
				{#if safety.disk}
					{bytes_to_pretty(safety.disk.free_bytes)} free of {bytes_to_pretty(
						safety.disk.total_bytes
					)}
					{#if safety.disk.pool_bytes != null}
						<small
							>backups take {bytes_to_pretty(safety.disk.pool_bytes) ??
								"0 B"}</small
						>
					{/if}
				{:else}
					—
				{/if}
			</dd>

			<dt>Old backups cleaned up</dt>
			<dd>
				{#if safety.gc}
					{safety.gc.heads_kept} kept, {safety.gc.heads_dropped} dropped
					<small
						>{safety.gc.swept} piece(s) freed {bytes_to_pretty(
							safety.gc.bytes_freed
						) ?? "0 B"}</small
					>
				{:else}
					not yet
				{/if}
			</dd>

			<dt>Copies</dt>
			<dd>
				{#if safety.shortfall}
					{safety.shortfall.have} of {safety.shortfall.wanted}, in {safety
						.shortfall.households} household
				{:else}
					as many as asked for
				{/if}
			</dd>

			<dt>Conflicting edits</dt>
			<dd>
				{or_unknown(safety.conflicts?.copies)} copy(ies)
				{#if safety.conflicts?.last_at}
					<small
						>last <PassedSince epoch_seconds={safety.conflicts.last_at} /> ago</small
					>
				{/if}
			</dd>

			<!-- The three columns that used to be a `deferred` apology. They are
			     real now, and each one stays absent on a pool of one rather than
			     inventing a green: a row that isn't there is a question this box
			     can't be asked yet. -->
			{#if safety.k_health}
				<dt>Copies across the family</dt>
				<dd>
					{#if safety.k_health.short}
						{safety.k_health.short} of {safety.k_health.checked} short
						{#if safety.k_health.worst_copies}
							<small
								>one is down to {safety.k_health.worst_copies} of {safety
									.k_health.wanted}</small
							>
						{/if}
					{:else}
						all {safety.k_health.checked} where the policy asks
					{/if}
					<small
						>{safety.k_health.households} household(s) to spread across</small
					>
				</dd>
			{/if}

			{#if safety.replicas?.length}
				<dt>The other boxes</dt>
				<dd>
					{#each safety.replicas as peer (peer.node)}
						<div>
							<code>{peer.node}</code>
							{#if peer.down}
								not answering
							{:else if peer.current}
								up to date
							{:else}
								behind
							{/if}
							<small
								>last heard <PassedSince epoch_seconds={peer.at} /> ago</small
							>
						</div>
					{/each}
				</dd>
			{/if}

			{#if safety.builds}
				<dt>Builds</dt>
				<dd>
					{#if safety.builds.behind.length || safety.builds.local_behind}
						newest is {safety.builds.newest}
						<small>this box runs {safety.builds.local}</small>
					{:else}
						everybody on {safety.builds.newest}
					{/if}
				</dd>
			{/if}
		</dl>
	</details>
{/if}

<style>
	/* water.css dresses `details` as a card in its own right: `margin: 1em 0`,
	   10px of padding, its own background and radius — and `summary` gets a
	   `-10px` margin, another background, and 10px more below it when open.
	   Sensible for an FAQ in a document; here it is a second frame inside the
	   strip's frame, which is where all the height was coming from. Undressed,
	   completely, so the row is exactly as tall as its contents.
	
	   Not `all: unset` — `display: block` matters, and so does keeping this
	   readable next to what it's overriding. */
	.safety {
		display: block;
		background: none;
		padding: 0;
		margin: 0;
		border-radius: 0;
		overflow: visible;
	}
	.safety[open] {
		padding: 0;
	}
	.safety[open] > summary {
		margin-bottom: 0;
	}

	/* The same row as every other strip on the home island: dot, what it
	   says, then the quiet tail pushed right. One line, and it stays one line
	   — a summary that wrapped was another reason this strip stood taller
	   than its neighbours. */
	summary,
	.unknown {
		display: flex;
		align-items: center;
		gap: 0.6em;
	}
	summary {
		cursor: pointer;
		/* water's summary carries its own background and a negative margin to
		   punch out of the card above. Both go with the card. */
		background: none;
		padding: 0;
		margin: 0;
		outline: none;
		/* No disclosure triangle: the strip is the affordance, the way the
		   neighbouring strips' whole row is. */
		list-style: none;
	}
	summary::marker,
	summary::-webkit-details-marker {
		display: none;
		content: "";
	}
	.grow {
		flex: 1;
	}
	.headline {
		min-width: 0;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	/* Not a tone: unknown is not a state of your data, it's a state of our
	   knowledge. A hollow ring says that without claiming amber. */
	.unknown .dot {
		background: none;
		border: 2px solid var(--text-muted, #888);
		box-sizing: border-box;
	}
	.headline {
		font-weight: bold;
	}
	/* Matches `.go` on the neighbouring strips, down to the numbers. */
	.since {
		font-size: 0.85em;
		opacity: 0.7;
		white-space: nowrap;
	}
	.dot {
		width: 0.7em;
		height: 0.7em;
		border-radius: 99px;
		background: var(--tone-ok, green);
		flex-shrink: 0;
	}
	.dot.warn {
		background: var(--tone-warn, #d2b42d);
	}
	.dot.bad {
		background: var(--tone-bad, red);
	}
	/* This is a strip, not a page. water.css gives `p`, `dl` and `dd` the
	   margins of a document — every one of them is zeroed here and the row
	   rhythm comes from the grid's gap alone, so the table can't grow dead
	   space between rows or trailing space under the last one. */
	.reason {
		margin: 0.3em 0;
	}
	dl {
		display: grid;
		grid-template-columns: 1fr;
		gap: 0.1em 1em;
		margin: 0.5em 0 0;
	}
	@media (min-width: 600px) {
		dl {
			grid-template-columns: auto 1fr;
			align-items: baseline;
		}
	}
	dt {
		opacity: 0.7;
		margin: 0;
	}
	/* Every row after the first gets its air above; the first sits against
	   the summary, and nothing hangs below the last. */
	@media (max-width: 599px) {
		dt:not(:first-of-type) {
			margin-top: 0.5em;
		}
	}
	dd {
		margin: 0;
	}
	dd small {
		opacity: 0.7;
	}
	dd code {
		font-size: 0.9em;
	}
</style>
