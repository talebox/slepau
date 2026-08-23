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
	 * The first page comes from the room's one gather; "load older" walks the
	 * cursor from here, because paging is this panel's business and not the
	 * room's. A view change drops the older pages — they answer the old
	 * question — but never blanks: the gather has already replaced the first
	 * page with the new one.
	 */
	import { bytes_to_pretty } from "@utils/utils";
	import PassedSince from "@comps/PassedSince.svelte";
	import Chip from "./Chip.svelte";
	import Error from "./Error.svelte";
	import { fold, sig_of, span_pretty } from "./fold";
	import { actions, record_params, room$, view$, LEDGER_PAGE } from "./store";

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

	const toggle = (id) => {
		unfolded.has(id) ? unfolded.delete(id) : unfolded.add(id);
		unfolded = unfolded;
	};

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
			{#each runs as run (run.id)}
				<div class="run">
					<div class="row">
						<span class="when"><PassedSince epoch_seconds={run.to} /></span>
						<span class="what"><Chip kind="key" value={run.key} /></span>
						<span class="who"
							>{#if run.user}<Chip kind="user" value={run.user} />{/if}</span
						>
						<span class="where"><Chip kind="ip" value={run.ip} /></span>
						<span class="tail">
							{#if run.rows.length > 1}
								<button class="unfold" on:click={() => toggle(run.id)}>
									×{run.rows.length}
									<span class="muted"
										>· over {span_pretty(run.to - run.from)}</span
									>
								</button>
							{:else}
								{#if run.rows[0].id}<Chip kind="id" value={run.rows[0].id} />{/if}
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
						<!-- What unfolds is the raw rows, unchanged — the fold was
						     never anything but how they were shown. -->
						{#each run.rows as r (sig_of(r))}
							<div class="row raw">
								<span class="when"><PassedSince epoch_seconds={r.time} /></span>
								<span class="what" />
								<span class="who" />
								<span class="where" />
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
