<script>
	/**
	 * The ledger — the raw records as one full-width aligned grid.
	 *
	 * Four columns, the same on every row: when | what | who | tail. The
	 * data layer stays the fold's (`fold.js`): consecutive records sharing
	 * (key, user, ip) collapse to one line — forty `chunk_view`s by one
	 * person is one fact — and the tail says ×N and the span. A single
	 * record's tail carries its id (and subject, for the rare custody row),
	 * so every filter the room knows stays one tap away. No ip and bytes
	 * columns: side by side they read as noise, and the visitors panel
	 * already ranks the ips.
	 *
	 * **Who is one cell, not two columns.** The user when the record has
	 * one, the ip otherwise — every row names exactly one actor, and none
	 * is blank.
	 *
	 * **×N unfolds only when the rows have something to say** (an id, a
	 * subject). What unfolds is the raw rows, unchanged — folding is
	 * presentation only, and the `before=` cursor never sees it.
	 *
	 * Days are thin rules across the grid, so the clock column stays
	 * anchored without every row repeating the date. Read churn dims
	 * (`weight_of`), errors come forward.
	 *
	 * The first page comes from the room's one gather; "load older" walks
	 * the cursor from here, because paging is this panel's business and not
	 * the room's. A view change drops the older pages — they answer the old
	 * question — but never blanks: the gather has already replaced the
	 * first page with the new one.
	 */
	import Chip from "./Chip.svelte";
	import Error from "./Error.svelte";
	import { by_day, fold, sig_of, span_pretty, weight_of } from "./fold";
	import {
		actions,
		day_pretty,
		record_params,
		room$,
		view$,
		LEDGER_PAGE,
	} from "./store";

	const day_of = (t) => new Date(t * 1000).toDateString();
	const clock = (t) =>
		new Date(t * 1000).toLocaleTimeString([], {
			hour: "2-digit",
			minute: "2-digit",
		});
	const day_label = (t) => {
		const now = Date.now();
		if (day_of(t) === new Date(now).toDateString()) return "today";
		if (day_of(t) === new Date(now - 864e5).toDateString()) return "yesterday";
		return day_pretty(t);
	};

	let older = [];
	let done = false;
	let loading = false;
	let err = "";
	let unfolded = new Set();
	let sig = "";

	// Called, not inlined as a reactive `if`: this both reads and writes
	// `sig`, and a statement that depends on what it assigns is a statement
	// that runs twice for no reason.
	$: view_changed($view$);
	function view_changed(view) {
		const next = JSON.stringify(view);
		if (next === sig) return;
		sig = next;
		older = [];
		done = false;
		err = "";
		unfolded = new Set();
	}

	$: first = $room$.data?.records ?? [];
	$: rows = (() => {
		const seen = new Set(first.map(sig_of));
		return [...first, ...older.filter((r) => !seen.has(sig_of(r)))].sort(
			(a, b) => b.time - a.time,
		);
	})();
	$: runs = fold(rows);
	$: groups = by_day(runs, day_of);

	const toggle = (id) => {
		unfolded.has(id) ? unfolded.delete(id) : unfolded.add(id);
		unfolded = unfolded;
	};

	/** Do the raw rows say anything the folded line doesn't? Ids and
	    subjects unfold; bare timestamps don't earn a button. */
	const detailed = (run) => run.rows.some((r) => r.id || r.subject);

	async function load_older() {
		if (!rows.length || loading) return;
		loading = true;
		const mine = sig;
		try {
			const page = await actions.records({
				...record_params($view$),
				limit: LEDGER_PAGE,
				before: rows[rows.length - 1].time,
			});
			if (mine !== sig) return;
			const seen = new Set(rows.map(sig_of));
			older = [...older, ...page.filter((r) => !seen.has(sig_of(r)))];
			done = page.length < LEDGER_PAGE;
			err = "";
		} catch (e) {
			err = e;
		}
		loading = false;
	}
</script>

<div class="panel ledger-panel">
	<h3>ledger</h3>

	{#if err}
		<Error {err}>Couldn't load older records: </Error>
	{/if}

	{#if runs.length}
		<div class="ledger">
			{#each groups as g (g.day)}
				<div class="day"><span>{day_label(g.runs[0].to)}</span></div>
				{#each g.runs as run (run.id)}
					<div class="run {weight_of(run.key)}">
						<span class="when">{clock(run.to)}</span>
						<span class="what"><Chip kind="key" value={run.key} /></span>
						<span class="who">
							{#if run.user}<Chip kind="user" value={run.user} />
							{:else if run.ip}<Chip kind="ip" value={run.ip} />{/if}
						</span>
						<span class="tail">
							{#if run.rows.length > 1}
								{#if detailed(run)}
									<button class="unfold" on:click={() => toggle(run.id)}>
										×{run.rows.length}
										<span class="muted"
											>· {span_pretty(run.to - run.from)}</span
										>
									</button>
								{:else}
									×{run.rows.length}
									<span class="muted">· {span_pretty(run.to - run.from)}</span>
								{/if}
							{:else}
								{#if run.rows[0].subject}<Chip
										kind="user"
										value={run.rows[0].subject}
									/>{/if}
								{#if run.rows[0].id}<Chip kind="id" value={run.rows[0].id} />{/if}
							{/if}
						</span>
					</div>

					{#if unfolded.has(run.id)}
						<!-- What unfolds is the raw rows, unchanged — the fold was
						     never anything but how they were shown. -->
						{#each run.rows as r (sig_of(r))}
							<div class="run raw">
								<span class="when">{clock(r.time)}</span>
								<span class="what" />
								<span class="who" />
								<span class="tail">
									{#if r.subject}<Chip kind="user" value={r.subject} />{/if}
									{#if r.id}<Chip kind="id" value={r.id} />{/if}
								</span>
							</div>
						{/each}
					{/if}
				{/each}
			{/each}
		</div>
		{#if !done}
			<button class="load-older" disabled={loading} on:click={load_older}>
				{loading ? "Asking the log…" : "Load older"}
			</button>
		{/if}
	{:else}
		<p class="muted">No matching records.</p>
	{/if}
</div>
