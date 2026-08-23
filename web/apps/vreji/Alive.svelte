<script>
	/**
	 * Alive — the story and the canvas (docs/ui/vreji.md). The story sentence
	 * is the headline; every number in it is window-honest out of `/query`.
	 * Panels: activity (stacked by service), people, visitors, services
	 * (small multiples), and the feed. Every name is a chip-adder; the chips
	 * and the window repaint everything.
	 */
	import Chart from "@comps/Chart.svelte";
	import PassedSince from "@comps/PassedSince.svelte";
	import Chip from "./Chip.svelte";
	import Chips from "./Chips.svelte";
	import Feed from "./Feed.svelte";
	import Sparkline from "./Sparkline.svelte";
	import Error from "./Error.svelte";
	import {
		actions,
		refresh$,
		view$,
		window_params,
		bucket_labels,
		WINDOWS,
	} from "./store";

	const by_count_desc = (a, b) => b[1].count - a[1].count;
	/** Group entries without the server's "other" roll-up. */
	const real = (groups) =>
		Object.entries(groups ?? {}).filter(([n]) => n !== "other");

	let data;
	let err = "";

	$: load($view$, $refresh$);
	async function load(view) {
		try {
			data = await gather(view);
			err = "";
		} catch (e) {
			err = e;
		}
	}

	async function gather(view) {
		const base = { ...view.chips, ...window_params(view.window) };
		// Four questions, one window: visits (+ sparkline), services (also the
		// activity chart and the small multiples), people, visitors.
		const [visits, services, people, visitors] = await Promise.all([
			actions.query({ ...base, group: "none" }),
			actions.query({ ...base, group: "service", top: 8 }),
			actions.query({ ...base, group: "user", top: 8 }),
			actions.query({ ...base, group: "ip", top: 8 }),
		]);

		const all = visits.groups.all ?? { count: 0 };
		const svc = real(services.groups).sort(by_count_desc);
		const ppl = real(people.groups).sort(by_count_desc);
		const ips = real(visitors.groups).sort(by_count_desc);

		// "9+"-style honesty: an "other" group means the list goes on.
		const people_count = people.groups.other
			? `${ppl.length + 1}+`
			: `${ppl.length}`;
		const people_word =
			!people.groups.other && ppl.length === 1 ? "person" : "people";

		// busy/quiet is a per-day rate over the window the server anchored.
		const days = Math.max((visits.to - visits.from) / 86400, 1);
		const busy = all.count / days >= 20;

		const def = WINDOWS[view.window];
		let story = null;
		let story_zero = null;
		if (!all.count) {
			story_zero =
				view.window === "all"
					? "Nobody's been by yet."
					: `Nobody's been by ${def.noun}.`;
		} else {
			story = {
				pre:
					view.window === "all"
						? "Your box so far — "
						: `Your box had ${busy ? "a busy" : "a quiet"} ${def.stretch} — `,
				people: `${people_count} ${people_word}`,
				visits: `${all.count} visits`,
				top_app: svc[0]?.[0],
				top_user: ppl.length > 1 ? ppl[0][0] : null,
			};
		}

		const svc_groups = Object.entries(services.groups);
		const bucket_count = Math.max(
			0,
			...svc_groups.map(([, g]) => g.buckets?.length ?? 0),
		);

		return {
			story,
			story_zero,
			spark: all.buckets,
			activity: bucket_count
				? {
						labels: bucket_labels(services.from, services.period, bucket_count),
						datasets: svc_groups.map(([name, g]) => ({
							name,
							values: g.buckets ?? [],
						})),
				  }
				: null,
			services: svc,
			people: ppl,
			people_other: people.groups.other,
			visitors: ips,
			visitors_other: visitors.groups.other,
			noun: def.noun,
		};
	}
</script>

<section class="band">
	<h2>Alive</h2>

	{#if err}
		<Error {err}>Couldn't load the story: </Error>
	{/if}
	{#if data}
		{#if data.story}
			<p class="story">
				{data.story.pre}{data.story.people}, {data.story.visits}{#if data.story.top_app}, mostly
					<Chip kind="key" value="{data.story.top_app}_%">{data.story.top_app}</Chip
					>{/if}{#if data.story.top_user}
					; <Chip kind="user" value={data.story.top_user} /> was busiest{/if}.
				{#if data.spark?.length > 1}
					<Sparkline buckets={data.spark} width={160} height={24} />
				{/if}
			</p>
		{:else}
			<p class="story">{data.story_zero}</p>
		{/if}
	{:else if !err}
		<p class="loading">Asking the log…</p>
	{/if}

	<Chips />

	{#if data?.activity}
		<div class="panels">
			<div class="panel">
				<h3>activity</h3>
				<Chart
					data={data.activity}
					options={{ type: "bar", barOptions: { stacked: true }, height: 260 }}
				/>
			</div>

			<div class="panel">
				<h3>people</h3>
				{#each data.people as [name, g] (name)}
					<div class="rowline">
						<span class="name"><Chip kind="user" value={name} /></span>
						<span class="count">{g.count}</span>
						<Sparkline buckets={g.buckets ?? []} />
						<span class="when"><PassedSince epoch_seconds={g.last_time} /></span>
					</div>
				{:else}
					<p class="loading">No signed-in visits {data.noun}.</p>
				{/each}
				{#if data.people_other}
					<div class="rowline">
						<span class="name muted">everyone else</span>
						<span class="count">{data.people_other.count}</span>
					</div>
				{/if}
			</div>

			<div class="panel">
				<h3>visitors</h3>
				{#each data.visitors as [name, g] (name)}
					<div class="rowline">
						<span class="name"><Chip kind="ip" value={name} /></span>
						<span class="count">{g.count}</span>
						<Sparkline buckets={g.buckets ?? []} />
						<span class="when"><PassedSince epoch_seconds={g.last_time} /></span>
					</div>
				{:else}
					<p class="loading">Nobody {data.noun}.</p>
				{/each}
				{#if data.visitors_other}
					<div class="rowline">
						<span class="name muted">everyone else</span>
						<span class="count">{data.visitors_other.count}</span>
					</div>
				{/if}
			</div>

			<div class="panel">
				<h3>services</h3>
				{#each data.services as [name, g] (name)}
					<div class="rowline">
						<span class="name"
							><Chip kind="key" value="{name}_%">{name}</Chip></span
						>
						<span class="count">{g.count}</span>
						<Sparkline buckets={g.buckets ?? []} />
					</div>
				{/each}
			</div>
		</div>
	{/if}

	<div class="panel feed-panel">
		<h3>feed</h3>
		<Feed />
	</div>
</section>
