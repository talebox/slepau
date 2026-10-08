<script>
	import { onDestroy } from "svelte";
	import { db } from "../store";
	import { passed_since_pretty } from "@utils/utils";
	import UserPhotos from "./UserPhotos.svelte";

	export let id;
	$: chunk$ = id ? db.subscribeTo(`chunks/${id}`) : undefined;
	$: chunk = chunk$ ? $chunk$ : undefined;
	// Edit.svelte subscribes to the same resource with `request_on: false`
	// (to avoid racing its own writes), so the sub never auto-requests.
	// Request it ourselves — the reply carries `resource` and sets the sub.
	$: if (id) db.maybe_request_update(`chunks/${id}`);

	$: modified = chunk?.modified;
	$: created = chunk?.created;

	let mstring;
	let cstring;
	let clear;
	function update(modified, created) {
		clearTimeout(clear);
		const m_d = passed_since_pretty(modified),
			m_c = passed_since_pretty(created);
		if (m_d && m_c) {
			const [v_d, delay_ms_d] = m_d;
			const [v_c, delay_ms_c] = m_c;
			mstring = v_d;
			cstring = v_c;
			const delay_ms = Math.min(delay_ms_d, delay_ms_c);
			clear = setTimeout(() => update(modified, created), delay_ms);
		}
	}
	$: update(modified, created);
	onDestroy(() => clearTimeout(clear));
</script>

{#if chunk}
<dl class="meta">
	<div><dt>owner</dt><dd>{chunk.owner}</dd></div>
	<div><dt>created</dt><dd>{cstring}</dd></div>
	<div><dt>modified</dt><dd>{mstring}</dd></div>
	{#if chunk.conflict_of}
		<div><dt>conflict of</dt><dd>{chunk.conflict_of}</dd></div>
	{/if}
	{#if chunk.staged}
		<div>
			<dt>staged</dt>
			<dd title="This box is holding the last write for the box that owns it, which it can't reach right now.">
				not home yet ⛺
			</dd>
		</div>
	{/if}
</dl>
<div class="stats">
	<span class="badge" title="Parents">↑ {chunk.parents}</span>
	<span class="badge" title="Children">↓ {chunk.children}</span>
</div>
<div class="photos">
	<UserPhotos {chunk} />
</div>
{/if}

<style>
	.meta {
		margin: 0;
		padding: 8px;
		font-size: 0.85em;
		line-height: 1.6;
	}
	.meta > div {
		display: flex;
		gap: 6px;
	}
	.meta dt {
		margin: 0;
		color: var(--text-muted);
		font-weight: normal;
		text-transform: lowercase;
	}
	.meta dd {
		margin: 0;
		flex: 1;
		text-align: right;
		overflow-wrap: anywhere;
	}
	.stats {
		display: flex;
		justify-content: center;
		gap: 8px;
		padding: 4px 8px 8px;
	}
	.badge {
		display: inline-flex;
		align-items: center;
		gap: 2px;
		padding: 1px 6px;
		border-radius: 99px;
		background: var(--background-alt);
		font-size: 0.8em;
	}
	.photos {
		display: flex;
		flex-flow: row wrap;
		justify-content: center;
		align-items: center;
		gap: 8px;
		padding: 4px 8px 10px;
	}
</style>
