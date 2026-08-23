<script>
	/**
	 * The raw feed: `/records`, newest first, every cell a chip-adder. "Load
	 * older" walks the `before` cursor; the 30s poll re-asks for the first
	 * page and merges it with what's loaded — two fetches of one record are
	 * two objects, so the merge dedupes on the record itself.
	 */
	import { bytes_to_pretty } from "@utils/utils";
	import PassedSince from "@comps/PassedSince.svelte";
	import Chip from "./Chip.svelte";
	import Error from "./Error.svelte";
	import { actions, refresh$, view$, window_params } from "./store";

	const LIMIT = 200;

	/** The feed is a panel too: the window's edge applies to it. */
	const from_of = (view) => {
		const { from } = window_params(view.window);
		return from ? { from } : {};
	};

	let records = [];
	let err = "";
	let loaded = false;
	let done = false;
	let loading_older = false;
	let sig = "";
	let token = 0;

	$: view_changed($view$, $refresh$);

	function view_changed(view) {
		const s = JSON.stringify(view);
		if (s !== sig) {
			// Chips or window moved: this is a different feed.
			sig = s;
			records = [];
			done = false;
			err = "";
		}
		load(view);
	}

	const sig_of = (r) =>
		[r.key, r.time, r.ip, r.user, r.id, r.bytes, r.subject].join("|");

	async function load(view) {
		const mine = ++token;
		try {
			const fresh = await actions.records({
				...view.chips,
				...from_of(view),
				limit: LIMIT,
			});
			if (mine !== token) return;
			const seen = new Set(fresh.map(sig_of));
			records = [...fresh, ...records.filter((r) => !seen.has(sig_of(r)))].sort(
				(a, b) => b.time - a.time,
			);
			done = fresh.length < LIMIT;
			loaded = true;
			err = "";
		} catch (e) {
			if (mine !== token) return;
			err = e;
			loaded = true;
		}
	}

	async function load_older() {
		if (!records.length || loading_older) return;
		loading_older = true;
		const mine = token;
		try {
			const older = await actions.records({
				...$view$.chips,
				...from_of($view$),
				limit: LIMIT,
				before: records[records.length - 1].time,
			});
			if (mine !== token) return;
			const seen = new Set(records.map(sig_of));
			records = [...records, ...older.filter((r) => !seen.has(sig_of(r)))];
			done = older.length < LIMIT;
		} catch (e) {
			err = e;
		}
		loading_older = false;
	}

	$: has_bytes = records.some((r) => r.bytes != null);
	$: has_subject = records.some((r) => r.subject != null);
</script>

{#if err}
	<Error {err}>Couldn't load the feed: </Error>
{/if}
{#if records.length}
	<table class="feed">
		<thead>
			<tr>
				<th>When</th>
				<th>Action</th>
				<th>IP</th>
				<th>User</th>
				<th>Id</th>
				{#if has_bytes}<th>Bytes</th>{/if}
				{#if has_subject}<th>Subject</th>{/if}
			</tr>
		</thead>
		<tbody>
			{#each records as r (r)}
				<tr>
					<td><PassedSince epoch_seconds={r.time} /></td>
					<td><Chip kind="key" value={r.key} /></td>
					<td><Chip kind="ip" value={r.ip} /></td>
					<td>{#if r.user}<Chip kind="user" value={r.user} />{/if}</td>
					<td>{#if r.id}<Chip kind="id" value={r.id} />{/if}</td>
					{#if has_bytes}
						<td class="num">
							{#if r.bytes != null}{bytes_to_pretty(r.bytes)}{/if}
						</td>
					{/if}
					{#if has_subject}
						<td>
							{#if r.subject}<Chip kind="user" value={r.subject} />{/if}
						</td>
					{/if}
				</tr>
			{/each}
		</tbody>
	</table>
	{#if !done}
		<button class="load-older" disabled={loading_older} on:click={load_older}>
			{loading_older ? "Asking the log…" : "Load older"}
		</button>
	{/if}
{:else if loaded && !err}
	<p class="loading">No matching records.</p>
{:else if !err}
	<p class="loading">Asking the log…</p>
{/if}
