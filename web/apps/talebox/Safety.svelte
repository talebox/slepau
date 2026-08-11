<script>
	/**
	 * The safety screen: the front door's one question, *is the family's
	 * data safe?*
	 *
	 * Everything it shows comes from `GET /vreji/safety`, which is gated on
	 * the `status:read` capability. A guest (and anyone without the cap)
	 * gets a 401/403 and this component renders **nothing at all** — the
	 * guest door stays byte-for-byte what it was.
	 */
	import { onMount } from "svelte";
	import { fetchE } from "@utils/network";
	import { bytes_to_pretty } from "@utils/utils";
	import PassedSince from "@comps/PassedSince.svelte";

	let safety = undefined;

	onMount(() =>
		fetchE("/vreji/safety")
			.then((r) => r.json())
			.then((v) => (safety = v))
			// No capability, no node, no screen. Silent on purpose.
			.catch(() => (safety = undefined))
	);

	const tone = { green: "", amber: "warn", red: "bad" };

	/** A row's value, or the honest "not yet" */
	const or_unknown = (v) => (v === undefined || v === null ? "—" : v);
</script>

{#if safety}
	<hr class="section" />
	<div class="safety">
		<h2 class="fr fac">
			<div class="dot {tone[safety.state]}" />
			{safety.headline}
		</h2>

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
				{or_unknown(safety.conflicts.copies)} copy(ies)
				{#if safety.conflicts.last_at}
					<small
						>last <PassedSince epoch_seconds={safety.conflicts.last_at} /> ago</small
					>
				{/if}
			</dd>
		</dl>

		<!-- Chapter 3's columns (K-health, replica currency, build skew)
		     are absent because there is nothing to put in them on a pool of
		     one. Named, so their absence reads as a decision. -->
		<p class="deferred">
			<small>{safety.deferred.why} ({safety.deferred.columns.join(", ")}).</small>
		</p>
	</div>
{/if}

<style>
	.safety {
		max-width: 40em;
		margin-inline: auto;
		text-align: left;
	}
	h2 {
		gap: 0.5em;
		justify-content: center;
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
	.reason {
		margin-block: 0.6em;
	}
	dl {
		display: grid;
		grid-template-columns: 1fr;
		gap: 0 1em;
		margin-block: 1.5em;
	}
	@media (min-width: 600px) {
		dl {
			grid-template-columns: auto 1fr;
		}
	}
	dt {
		opacity: 0.7;
	}
	dd {
		margin-inline-start: 0;
		margin-block-end: 0.6em;
	}
	dd small {
		opacity: 0.7;
	}
	.deferred {
		opacity: 0.6;
	}
</style>
