<script>
	/**
	 * The second line: *did anything happen that shouldn't have?*
	 *
	 * Two canned lenses over the same endpoints everything else uses —
	 * derived, never configured (no alert rules, no thresholds UI): failures
	 * (`%_error` by key and by ip) and new faces (ips whose `first_time`
	 * falls inside the window). Ceremonies aren't a lens anymore — they were
	 * already in the ledger as `auth_*` rows, and saying them here too was
	 * the same fact twice.
	 *
	 * Quiet is exactly one line. A line that needs a human links out to the
	 * room with the lever — the button never lives here — and the lever
	 * rides the watchman's last loud line, never a line of its own.
	 */
	import { app_href } from "@stores/registry";
	import Chip from "./Chip.svelte";
	import { room$ } from "./store";

	$: w = $room$.data?.watch;

	// The failures line already names its sources and tags the never-seen
	// ones — the first-seen line repeating those ips would be the watchman
	// saying one fact twice. It keeps only the faces no other line spoke.
	$: named = new Set(
		w && w.failures.length === 1
			? w.failure_ips.slice(0, 2).map(([ip]) => ip)
			: [],
	);
	$: fresh = w ? w.new_faces.filter(([ip]) => !named.has(ip)) : [];

	// Two sources, each tagged "(never seen before)", is the same three words
	// twice in one breath. When every source it names is new, the line says
	// so once, at the end, where it covers all of them.
	$: sources = w ? w.failure_ips.slice(0, 2) : [];
	$: all_new =
		sources.length > 0 && sources.every(([ip]) => w.face_set.has(ip));

	// Where the lever rides: the fresh line when there is one, else the last
	// failure line. Quiet needs no human, so quiet gets no lever.
	$: lever_on = fresh.length ? "fresh" : w?.failures.length ? "fail" : null;
</script>

{#if w}
	{#if w.quiet}
		<p class="line quiet">
			<span class="mark" aria-hidden="true" />
			<span class="text">Nothing unusual {w.noun}.</span>
		</p>
	{:else}
		{#each w.failures as [key, g, phrase], i (key)}
			<p class="line watch">
				<span class="mark warn-mark" aria-hidden="true">⚠</span>
				<span class="text">
					{g.count}
					<Chip kind="key" value={key}>{phrase}</Chip>
					<!-- The sources are one list for every error key together, so they
					     only attach when there is exactly one kind to belong to. -->
					{#if w.failures.length === 1 && sources.length}
						from
						{#each sources as [ip], j (ip)}{#if j},
							{/if}<Chip kind="ip" value={ip} />{#if !all_new && w.face_set.has(ip)}{" "}<span
									class="muted">(never seen before)</span
								>{/if}{/each}{#if all_new}{" "}<span class="muted"
								>(never seen before)</span
							>{/if}{#if w.failure_ips.length > 2}
						<span class="muted">and {w.failure_ips.length - 2} more</span>
						{/if}
					{/if}
				</span>
				{#if lever_on === "fail" && i === w.failures.length - 1}
					<a class="detail lever" href={app_href("auth", "/app")}>front desk →</a>
				{/if}
			</p>
		{/each}

		{#if fresh.length}
			<p class="line watch">
				<span class="mark" aria-hidden="true" />
				<span class="text">
					first seen {w.noun}:
					{#each fresh.slice(0, 5) as [ip], j (ip)}{#if j}, {/if}<Chip
							kind="ip"
							value={ip}
						/>{/each}{#if fresh.length > 5}
						<span class="muted">and {fresh.length - 5} more</span>
					{/if}
				</span>
				{#if lever_on === "fresh"}
					<a class="detail lever" href={app_href("auth", "/app")}>front desk →</a>
				{/if}
			</p>
		{/if}
	{/if}
{/if}
