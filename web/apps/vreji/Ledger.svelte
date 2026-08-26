<script>
	/**
	 * The ledger — the raw records, read as a ledger rather than a packet dump
	 * (docs/ui/vreji.md, second pass).
	 *
	 * **Folded runs.** Forty `chunk_view`s by one person is one fact, so
	 * consecutive records sharing (key, user, ip) collapse to one line with ×N
	 * and the span — *bob · chunk_view ×41 · over 3 min* — and tapping unfolds
	 * the run. Folding is presentation only: the raw rows are what unfolds,
	 * and the `before=` cursor never sees it.
	 *
	 * **The hand is a heading, not columns** (`by_hand`, from the fold). Who
	 * and where printed as columns were blank on nearly every row — a table
	 * of holes — so a visit stands as a heading over its rows, and every row
	 * keeps only when, what and how much: three columns, all of them full.
	 *
	 * **The spine and the weights** (`by_day`, `weight_of`, from the fold):
	 * day headings with clock times under them, read churn dimmed, errors
	 * forward. The ledger is still complete — dimmed is not hidden — it just
	 * stops typesetting the session poller like a deletion.
	 *
	 * **×N unfolds only when the rows have something to say** (an id, bytes,
	 * a subject). Twenty-two raw timestamps with nothing beside them is an
	 * empty list wearing a button.
	 *
	 * The first page comes from the room's one gather; "load older" walks the
	 * cursor from here, because paging is this panel's business and not the
	 * room's. A view change drops the older pages — they answer the old
	 * question — but never blanks: the gather has already replaced the first
	 * page with the new one.
	 */
	import { bytes_to_pretty } from "@utils/utils";
	import Chip from "./Chip.svelte";
	import Error from "./Error.svelte";
	import { by_day, by_hand, fold, sig_of, span_pretty, weight_of } from "./fold";
	import {
		actions,
		day_pretty,
		record_params,
		room$,
		view$,
		LEDGER_PAGE,
	} from "./store";

	// The spine: day headings, clock times under them. Relative stamps
	// ("1 m / 8 m ago") made every row the same shape and anchored nothing;
	// the head already says how fresh the room is.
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

	/** Do the raw rows carry anything the folded line doesn't already say? */
	const detailed = (run) =>
		run.rows.some((r) => r.id || r.bytes != null || r.subject);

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
				<div class="day">{day_label(g.runs[0].to)}</div>
				{#each by_hand(g.runs) as h (h.runs[0].id)}
					<div class="hand">
						{#if h.user}<Chip kind="user" value={h.user} />{:else}someone{/if}
						<span class="at"><Chip kind="ip" value={h.ip} /></span>
					</div>
					{#each h.runs as run (run.id)}
						<div class="run {weight_of(run.key)}">
							<div class="row">
								<span class="when">{clock(run.to)}</span>
								<span class="what"><Chip kind="key" value={run.key} /></span>
								<span class="tail">
									{#if run.rows.length > 1}
										{#if detailed(run)}
											<button class="unfold" on:click={() => toggle(run.id)}>
												×{run.rows.length}
												<span class="muted"
													>· over {span_pretty(run.to - run.from)}</span
												>
											</button>
										{:else}
											×{run.rows.length}
											<span class="muted"
												>· over {span_pretty(run.to - run.from)}</span
											>
										{/if}
									{:else}
										{#if run.rows[0].id}<Chip
												kind="id"
												value={run.rows[0].id}
											/>{/if}
										{#if run.rows[0].bytes != null}<span class="muted"
												>{bytes_to_pretty(run.rows[0].bytes)}</span
											>{/if}
										{#if run.rows[0].subject}<Chip
												kind="user"
												value={run.rows[0].subject}
											/>{/if}
									{/if}
								</span>
							</div>

							{#if unfolded.has(run.id)}
								<!-- What unfolds is the raw rows, unchanged — the fold
								     was never anything but how they were shown. -->
								{#each run.rows as r (sig_of(r))}
									<div class="row raw">
										<span class="when">{clock(r.time)}</span>
										<span class="what" />
										<span class="tail">
											{#if r.id}<Chip kind="id" value={r.id} />{/if}
											{#if r.bytes != null}<span class="muted"
													>{bytes_to_pretty(r.bytes)}</span
												>{/if}
											{#if r.subject}<Chip kind="user" value={r.subject} />{/if}
										</span>
									</div>
								{/each}
							{/if}
						</div>
					{/each}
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
