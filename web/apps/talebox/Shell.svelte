<script>
	/**
	 * The shell chrome — the masthead that is the same everywhere
	 * (docs/ui/plan.md, "The shape — shell + islands").
	 *
	 * Owns the gear mark (**the way home**), the identity slot (who you are) and
	 * the honesty slot (connection / sync state). Islands mount below this, as
	 * their own Svelte roots.
	 *
	 * **The mark is a link home, not a switcher.** It used to open the machine
	 * as an overlay, and that overlay could not get you *home*: only the app
	 * gears are anchors, and talebox is the ring they mesh inside — so once you
	 * left the home island there was no way back to it but the URL bar. The
	 * launcher is the home island itself (`Home.svelte`: the machine, hero-sized
	 * and alive), which means one tap reaches it and a second reaches any
	 * island. One copy of the machine, in the one place it is the whole point of
	 * the screen (plan, rule 3).
	 *
	 * `HOME.prefix` rather than a literal, and rather than `app_href`: this
	 * component only ever mounts inside the shell, and the registry is what the
	 * router matches against — so the mark and `match_route` cannot disagree
	 * about where home is.
	 */
	import SyncStatus from "@comps/SyncStatus.svelte";
	import Identity from "@comps/Identity.svelte";
	import { HOME } from "@stores/registry";
</script>

<header class="chrome">
	<!-- An ordinary <a>, so the shell's click delegation carries it as
	     navigation and a middle-click still opens a tab. -->
	<a class="mark" href={HOME.prefix} title="Home" aria-label="Home">
		<!-- A single static gear as the chrome mark. The machine that turns
		     lives on the home island this points at, and on the guest door. -->
		<svg viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">
			<path
				d="M19.14 12.94c.04-.3.06-.61.06-.94 0-.32-.02-.64-.07-.94l2.03-1.58c.18-.14.23-.41.12-.61l-1.92-3.32c-.12-.22-.37-.29-.59-.22l-2.39.96c-.5-.38-1.03-.7-1.62-.94l-.36-2.54c-.05-.24-.24-.41-.48-.41h-3.84c-.24 0-.43.17-.47.41l-.36 2.54c-.59.24-1.13.56-1.62.94l-2.39-.96c-.22-.08-.47 0-.59.22L2.74 8.87c-.12.21-.08.47.12.61l2.03 1.58c-.05.3-.09.63-.09.94s.02.64.07.94l-2.03 1.58c-.18.14-.23.41-.12.61l1.92 3.32c.12.22.37.29.59.22l2.39-.96c.5.38 1.03.7 1.62.94l.36 2.54c.05.24.24.41.48.41h3.84c.24 0 .44-.17.47-.41l.36-2.54c.59-.24 1.13-.56 1.62-.94l2.39.96c.22.08.47 0 .59-.22l1.92-3.32c.12-.22.07-.47-.12-.61l-2.03-1.58zM12 15.6c-1.98 0-3.6-1.62-3.6-3.6s1.62-3.6 3.6-3.6 3.6 1.62 3.6 3.6-1.62 3.6-3.6 3.6z"
			/>
		</svg>
	</a>

	<div class="grow"></div>

	<div class="slot honesty">
		<SyncStatus watching_socket={false} />
	</div>

	<!-- Identity is one component for the whole system; the popover it opens is
	     positioned against this header, which is why the header is the
	     containing block. -->
	<div class="slot identity">
		<Identity variant="chrome" />
	</div>
</header>

<style>
	.chrome {
		display: flex;
		align-items: center;
		gap: 0.6em;
		padding: 0.4em 0.8em;
		position: sticky;
		top: 0;
		z-index: 10;
		background: var(--background);
		border-bottom: 1px solid var(--border);
	}
	.slot.identity {
		/* the identity popover hangs off this, not off the page */
		position: relative;
	}
	.grow {
		flex: 1;
	}
	.mark {
		display: flex;
		align-items: center;
		background: none;
		border: none;
		cursor: pointer;
		color: var(--text-main);
		text-decoration: none;
		padding: 0.2em;
		border-radius: 6px;
	}
	.mark:hover {
		background: var(--background-alt);
	}
	.mark svg {
		width: 2.4em;
		height: 2.4em;
		/* The gear leans a little on hover — enough to say "this does
		   something", not enough to be a thing that moves on its own. */
		transition: transform 0.2s ease;
	}
	.mark:hover svg {
		transform: rotate(20deg);
	}
	@media (prefers-reduced-motion: reduce) {
		.mark svg {
			transition: none;
		}
		.mark:hover svg {
			transform: none;
		}
	}
	.slot {
		display: flex;
		align-items: center;
	}
</style>
