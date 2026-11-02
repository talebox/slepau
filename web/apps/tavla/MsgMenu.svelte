<script>
	/**
	 * **A message's acts, deliberately opened** — the surface the human's
	 * ruling allows its words: "the opened menu may show icon **and** label"
	 * (WhatsApp's own chat list says nothing; its context menu names things).
	 *
	 * It is opened by the gutter `⋯`, by a right-click on the message, or by
	 * the state mark that needs sending again — never by standing in the flow.
	 * Each item is a mark with its name beside it; a refusal that happened
	 * *here* is said here, in red, in the same surface where the act was
	 * (`docs/ui/plan.md` §The chat's own silence — a failure is never silent).
	 */
	import ActIcon from "./ActIcon.svelte"
	import RefusalMark from "./RefusalMark.svelte"

	/** `lib/acts.js::acts_of(msg, …)`. */
	export let items = []
	/** `{x, y}` in viewport pixels — already clamped by `App.svelte`. */
	export let where = { x: 8, y: 8 }
	/** Which message this menu is about (`lib/acts.js::stamp_said`). */
	export let say = "Message actions"
	/** The refusal the last act got, said where the act was. */
	export let said = null
	export let on_run = () => {}
</script>

<div class="msg-menu" role="menu" aria-label={say} style="left: {where.x}px; top: {where.y}px">
	{#each items as act (act.id)}
		<button
			class="menu-item"
			role="menuitem"
			disabled={act.off}
			title={act.off && act.why ? act.why : act.said}
			on:click={() => on_run(act)}
		>
			<ActIcon id={act.id} />
			<span class="word">{act.word}</span>
		</button>
	{/each}
	{#if said}
		<RefusalMark {said} />
	{/if}
</div>

<style>
	/* Its level is the ladder's (`--z-menu`, `water.css`): above the log's
	   furniture and the drop veil, under the chat's own stage — a menu that
	   outlived the picture it was opened on must not be painted on it. It
	   used to say `40` here, which was above *everything* in the pane,
	   including a room and a modal; the one number it needed was never its
	   own to pick (docs/ui/chrome.md §The ladder). It is also mounted by
	   `App.svelte` inside `.chat-area`, so it is compared in the same plane
	   the stage is. */
	.msg-menu {
		position: fixed;
		z-index: var(--z-menu);
		display: flex;
		flex-direction: column;
		min-width: 10rem;
		max-width: 16rem;
		padding: 0.25rem;
		border: 1px solid var(--border, #526980);
		border-radius: 0.4rem;
		background: var(--background, #0f1620);
		box-shadow: 0 0.4rem 1.2rem rgba(0, 0, 0, 0.35);
	}

	.menu-item {
		display: flex;
		align-items: center;
		gap: 0.5rem;
		margin: 0;
		padding: 0.45rem 0.55rem;
		min-height: 2rem;
		border: none;
		border-radius: 0.3rem;
		background: none;
		color: inherit;
		font-size: 0.9rem;
		line-height: 1;
		text-align: left;
		white-space: nowrap;
		cursor: pointer;
	}

	.menu-item:hover:not(:disabled),
	.menu-item:focus-visible {
		background: var(--background-alt, #1a242f);
	}

	.menu-item:disabled {
		opacity: 0.4;
		cursor: default;
	}
</style>
