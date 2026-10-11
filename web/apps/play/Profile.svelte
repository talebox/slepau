<script>
	/**
	 * One voice's profile — the row in hand, opened. It asks the server
	 * nothing: the list already carries everything `GET /v1/audio/voices/{id}`
	 * would answer, so this is the row's own record said properly (id, name,
	 * kind, source, seed, when it was made, its character and its description),
	 * and the `from` line says where it came from. The only profile that costs
	 * a request is the one the list omits — a tombstone — and that one is
	 * fetched by id in `Voices.svelte`.
	 */
	import { character_of, facts_of } from "./speech.js";

	export let profile;
	/** "from the list — no request", or "answered by id". */
	export let from = "";
	/** A sentence the profile owes: a tombstone's own, say. */
	export let note = "";

	/** A unix-seconds stamp as a short date. */
	const when = (secs) =>
		secs ? new Date(secs * 1000).toISOString().replace("T", " ").slice(0, 16) : "—";
</script>

<div class="profile" data-play="profile">
	<p class="head">
		<b>{profile.name || profile.id}</b>
		<code>{profile.id}</code>
		<span class="kind">{profile.kind}</span>
		{#if from}<span class="quiet">· {from}</span>{/if}
	</p>
	{#if character_of(profile)}<p class="quiet">{character_of(profile)}</p>{/if}
	<p class="quiet">
		{#if facts_of(profile)}{facts_of(profile)} · {/if}seed {profile.seed} · made {when(profile.created_at)}
		· <code>source: {profile.source}</code>
		· <code>deleted_at: {profile.deleted_at ?? "null"}</code>
	</p>
	{#if profile.description}<p class="prose">{profile.description}</p>{/if}
	{#if note}<p class="quiet">{note}</p>{/if}
</div>

<style>
	.profile {
		border-top: 1px solid var(--line, var(--border));
		margin-top: 0.6em;
		padding-top: 0.4em;
	}
	.profile p {
		margin: 0.2em 0;
	}
	.head {
		display: flex;
		align-items: baseline;
		gap: 0.4em;
		flex-wrap: wrap;
	}
	.head code {
		opacity: 0.75;
		font-size: var(--t-sm, 0.85em);
	}
	.kind {
		font-size: var(--t-xs, 0.75em);
		border: 1px solid currentColor;
		border-radius: 3px;
		padding: 0 0.3em;
		opacity: 0.8;
	}
	.prose {
		font-size: var(--t-sm, 0.85em);
		margin: 0.3em 0;
	}
	.quiet {
		opacity: 0.7;
	}
</style>
