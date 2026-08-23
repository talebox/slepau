<script>
	/**
	 * Safe — the verdict and its history (docs/ui/vreji.md). The headline and
	 * dot come from `/vreji/safety`; the verdict table moved here from
	 * `talebox/Safety.svelte` ("Home demotes, vreji absorbs"). Then what the
	 * snapshot never showed: peer up/down lanes (beacon counts painted as
	 * presence, never height), the growth curve, the disk trend, and the
	 * marks. Every history piece renders only when its data exists — a box
	 * that never federated or never sealed shows no empty frames, and the
	 * whole band degrades to just the verdict table.
	 */
	import { bytes_to_pretty } from "@utils/utils";
	import PassedSince from "@comps/PassedSince.svelte";
	import Chart from "@comps/Chart.svelte";
	import Sparkline from "./Sparkline.svelte";
	import Error from "./Error.svelte";
	import {
		actions,
		refresh$,
		now_s,
		bucket_labels,
		mark_time,
	} from "./store";

	const tone = { green: "", amber: "warn", red: "bad" };
	const DAY = 86400;

	/** A row's value, or the honest "not yet" */
	const or_unknown = (v) => (v === undefined || v === null ? "—" : v);

	let safety;
	let safety_err = "";
	let hist = {};

	$: load($refresh$);
	async function load() {
		try {
			safety = await actions.safety();
			safety_err = "";
		} catch (e) {
			safety_err = e;
		}
		// After the verdict, so the growth sentence can quote the pool's real
		// size out of it. One failing series must not cost the rest.
		hist = await gather_history().catch(() => hist);
	}

	/** The bucket times a count-series actually saw something. */
	const times_of = (resp) => {
		const g = resp?.groups?.all;
		if (!g) return [];
		return g.buckets.flatMap((v, i) =>
			v > 0 ? [resp.from + i * resp.period] : [],
		);
	};

	async function gather_history() {
		const now = now_s();
		// Each piece is independent: one failing series must not cost the rest.
		const s = (params) => actions.series(params).catch(() => null);
		const [
			beacons,
			seals,
			seal_marks,
			disk,
			scrubs,
			scrub_corrupt,
			gcs,
			updates,
			rollbacks,
			boots,
		] = await Promise.all([
			s({ key: "fed_beacon", group: "col0", period: 3600, agg: "count", from: now - 7 * DAY }),
			s({ key: "pool_seal", agg: "sum", col: 3, period: DAY, from: now - 90 * DAY }),
			s({ key: "pool_seal", agg: "count", period: 3600, from: now - 30 * DAY }),
			s({ key: "node_disk", agg: "last", col: 0, period: 21600, from: now - 30 * DAY }),
			s({ key: "pool_scrub", agg: "count", period: 3600, from: now - 30 * DAY }),
			s({ key: "pool_scrub", agg: "max", col: 2, period: 3600, from: now - 30 * DAY }),
			s({ key: "pool_gc", agg: "count", period: 3600, from: now - 30 * DAY }),
			s({ key: "release_update", agg: "count", period: 3600, from: now - 30 * DAY }),
			s({ key: "release_rollback", agg: "count", period: 3600, from: now - 30 * DAY }),
			s({ key: "%_boot", agg: "count", period: 3600, from: now - 30 * DAY }),
		]);

		// Peer up/down lanes: one lane per peer, painted where count > 0.
		const lanes =
			beacons && Object.keys(beacons.groups).length
				? {
						from: beacons.from,
						period: beacons.period,
						peers: Object.entries(beacons.groups),
				  }
				: undefined;

		// Growth: sealed bytes summed over 90d, rendered cumulative. The
		// sentence's total is the pool itself (the verdict's disk row), never
		// the curve's sum — 90 days of new bytes is not the tale's size.
		const sealed = seals?.groups?.all?.buckets ?? [];
		const total = sealed.reduce((a, b) => a + b, 0);
		const growth = total
			? (() => {
					const cumulative = [];
					sealed.reduce((a, b, i) => (cumulative[i] = a + b), 0);
					const delta = sealed.slice(-30).reduce((a, b) => a + b, 0);
					const pool = safety?.disk?.pool_bytes;
					const sentence =
						pool != null
							? `Your tale is ${bytes_to_pretty(pool)}${
									delta > 0 ? `, +${bytes_to_pretty(delta)} this month` : ""
							  }.`
							: `+${bytes_to_pretty(delta)} this month.`;
					return {
						sentence,
						chart: {
							labels: bucket_labels(seals.from, seals.period, sealed.length),
							datasets: [{ name: "sealed", values: cumulative }],
						},
					};
			  })()
			: undefined;

		// Disk: free bytes over 30d. Nulls are gaps — never painted as zero.
		const free = disk?.groups?.all?.buckets ?? [];
		const pts = free
			.map((v, i) => (v == null ? null : [i, v]))
			.filter(Boolean);
		const disk_trend = pts.length
			? (() => {
					const [first_i, first_v] = pts[0];
					const [last_i, last_v] = pts[pts.length - 1];
					const months =
						((last_i - first_i) * disk.period) / (30 * DAY);
					const per_month = months >= 0.25 ? (last_v - first_v) / months : 0;
					const trend =
						Math.abs(per_month) < 512 * 1024 * 1024
							? pts.length > 1
								? ", holding steady"
								: ""
							: per_month < 0
							? `, shrinking ~${bytes_to_pretty(-per_month)}/month`
							: `, growing ~${bytes_to_pretty(per_month)}/month`;
					return {
						sentence: `${bytes_to_pretty(last_v)} free${trend}.`,
						buckets: free,
					};
			  })()
			: undefined;

		// Marks: one line per thing that happened, newest first.
		const corrupt_at = new Set(times_of(scrub_corrupt));
		const marks = [
			...times_of(seal_marks).map((t) => ({
				time: t,
				text: "sealed a backup",
			})),
			...times_of(scrubs).map((t) => ({
				time: t,
				text: corrupt_at.has(t) ? "a scrub found damage" : "scrubbed clean",
				red: corrupt_at.has(t),
			})),
			...times_of(gcs).map((t) => ({
				time: t,
				text: "cleaned up old backups",
			})),
			...times_of(updates).map((t) => ({
				time: t,
				text: "the box updated itself",
			})),
			...times_of(rollbacks).map((t) => ({
				time: t,
				text: "the box rolled an update back",
				red: true,
			})),
			...times_of(boots).map((t) => ({
				time: t,
				text: "restarted",
			})),
		]
			.sort((a, b) => b.time - a.time)
			.slice(0, 12);

		return { lanes, growth, disk: disk_trend, marks };
	}
</script>

<section class="band">
	<h2>Safe</h2>

	{#if safety_err}
		<div class="safe-row">
			<div class="dot hollow" />
			<span class="headline">Can't tell whether your data is safe.</span>
			<span class="muted">The log isn't answering.</span>
		</div>
	{:else if safety}
		<details class="safe-detail">
			<summary class="safe-row">
				<div class="dot {tone[safety.state]}" />
				<span class="headline">{safety.headline}</span>
				{#if safety.seal}
					<span class="muted">
						backed up <PassedSince epoch_seconds={safety.seal.at} /> ago
					</span>
				{:else}
					<span class="muted">never backed up</span>
				{/if}
			</summary>

			{#each safety.reasons as reason}
				<p class="reason">{reason}</p>
			{/each}

			<!-- The verdict table, moved here from talebox/Safety.svelte
			     ("Home demotes, vreji absorbs") — markup kept faithful. -->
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

			{#if hist.lanes}
				<div class="hist-piece">
					<h4>peers, this week</h4>
					{#each hist.lanes.peers as [peer, g] (peer)}
						<div class="lane-row">
							<code class="lane-name">{peer}</code>
							<div class="lane">
								{#each g.buckets as b, i}
									<i
										class:up={b > 0}
										title="{mark_time(
											hist.lanes.from + i * hist.lanes.period
										)} — {b > 0 ? 'up' : 'quiet'}"
									/>
								{/each}
							</div>
						</div>
					{/each}
				</div>
			{/if}

			{#if hist.growth}
				<div class="hist-piece">
					<h4>growth</h4>
					<p class="sentence">{hist.growth.sentence}</p>
					<Chart data={hist.growth.chart} options={{ height: 180 }} />
				</div>
			{/if}

			{#if hist.disk}
				<div class="hist-piece">
					<h4>disk</h4>
					<p class="sentence">{hist.disk.sentence}</p>
					<Sparkline
						buckets={hist.disk.buckets}
						width={600}
						height={56}
						tone="ok"
						class="wide"
					/>
				</div>
			{/if}

			{#if hist.marks?.length}
				<div class="hist-piece">
					<h4>marks, this month</h4>
					{#each hist.marks as m (m)}
						<!-- No chip on a mark: these are machine records, and the feed
						     is the human half — a key chip here would repaint every
						     panel onto nothing. The mark is the detail. -->
						<div class="mark" class:red={m.red}>
							<span>{m.text}</span>
							<span class="muted">{mark_time(m.time)}</span>
						</div>
					{/each}
				</div>
			{/if}
		</details>
	{:else}
		<p class="loading">Asking about safety…</p>
	{/if}
</section>
