<script>
	/**
	 * **The pulse** — a list not yet answered, drawn once.
	 *
	 * The drawer's unanswered list, a refused search and the log's not-yet-
	 * arrived transcript are the same drawing: three bars breathing, and the
	 * words a hover or a screen reader hears in the title. Motion says *coming*;
	 * stopped and amber says *won't come* (`docs/ui/plan.md` §The chat's own
	 * silence — the screen itself shows a pulse, not a sentence).
	 */
	import { socket_status$ } from "@stores/socket"

	/** The sentence a hover gets; left out, the socket's own two ("Looking…" /
	 *  "Can't reach the box just now."). */
	export let said = ""
	/** Stopped and amber (*won't come*) instead of moving (*coming*); left out,
	 *  the socket says which it is. */
	export let off = null

	$: unanswered = said || ($socket_status$ ? "Can't reach the box just now." : "Looking…")
	$: stopped = off ?? $socket_status$
</script>

<div
	class="conv-wait"
	class:off={stopped}
	title={unanswered}
	role="status"
	aria-label={unanswered}
>
	<span /><span /><span />
</div>

<style>
	/* A list not yet answered is a pulse, not a sentence (`docs/ui/plan.md`
	   §The chat's own silence): motion says *coming*; stopped and amber says
	   *won't come*, and the words wait in the title. */
	:global(main.tavla) .conv-wait {
		display: flex;
		flex-direction: column;
		gap: 0.45rem;
		margin: 0.8rem 0.5rem;
	}

	:global(main.tavla) .conv-wait span {
		display: block;
		width: 100%;
		height: 0.5rem;
		border-radius: 0.25rem;
		background: var(--background-body, #202b38);
		animation: conv-pulse 1.4s ease-in-out infinite;
	}

	:global(main.tavla) .conv-wait span:nth-child(2) {
		width: 78%;
		animation-delay: 0.15s;
	}

	:global(main.tavla) .conv-wait span:nth-child(3) {
		width: 52%;
		animation-delay: 0.3s;
	}

	:global(main.tavla) .conv-wait.off span {
		animation: none;
		background: #d0a34c;
	}

	/* In the log the pulse stands where the invitation did: centred, and wide
	   enough to read as a list rather than a line. */
	:global(main.tavla .empty) .conv-wait {
		width: min(16rem, 60%);
		margin: 0;
	}
</style>
