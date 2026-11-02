<script>
	import { IN_SHELL } from "@utils/base";
	import Takeover from "./Takeover.svelte";
	import Identity from "./Identity.svelte";

	export let open = false;
</script>

<button
	class="toggle icon fixed"
	title="Toggle Drawer"
	on:click={() => (open = !open)}
>
	<svg fill="currentColor" viewBox="0 0 16 16">
		<path
			fill-rule="evenodd"
			d="M4.646 1.646a.5.5 0 0 1 .708 0l6 6a.5.5 0 0 1 0 .708l-6 6a.5.5 0 0 1-.708-.708L10.293 8 4.646 2.354a.5.5 0 0 1 0-.708z"
		/>
	</svg>
</button>

{#if open}
	<!-- Open, this is the screen: a panel down the side the gear parks on, and a
	     backdrop over everything else. So the machine leaves the corner for a
	     berth while it is up (docs/ui/chrome.md) — a gear painted on the panel's
	     head would be the one thing here you can see and not touch.

	     The house default sits on the left border, which is this panel's; when
	     somebody looks at a drawer with the pose in, `edge="right"` is the
	     obvious move — the far border is bare by construction. -->
	<Takeover />
	<div class="back" on:click={() => (open = false)} />
	<div class="container fc">
		<!-- Who you are is the chrome's, and Settings and Sign out go with it:
		     they are the same in every island, and a drawer is no place to keep
		     a second answer to them. Inside the shell the launcher carries the
		     card (Shell.svelte); behind an app's own door there is no chrome, so
		     the very same card mounts here instead — once, for every drawer, so
		     no island has to carry its own copy of this block. -->
		{#if !IN_SHELL}
			<div class="who">
				<Identity />
			</div>
		{/if}
		<slot />
		<div style="flex-grow: 1;" />

		<div class="fr">
			<button style="flex-grow:1" on:click={() => (open = false)}>Close</button>
			<slot name="drawer_actions"/>
		</div>
	</div>
{/if}

<style>
	.back,
	.container {
		position: fixed;
		top: 0;
		left: 0;
		/* The ladder's sheet level (`--z-sheet`, `water.css`): a panel that
		   covers part of the island and holds surfaces of its own. */
		z-index: var(--z-sheet);
		font-size: 1.3em;

		overscroll-behavior: contain;
	}
	.container > * {
		margin: 0;
	}
	.who {
		font-size: 1rem;
	}
	.container {
		padding: 10px;
		width: 300px;
		/* height: 100vh;
    height: 100dvh; */
		height: 100%;
		/* padding-bottom: calc(100lvh -); */

		background: var(--background);

		justify-content: center;
		/* align-items: center; */

		gap: 16px;
	}

	.back {
		/* 100% of whatever this is fixed *to*, not of the viewport. Behind an
		   app's own door those are the same thing; inside the shell the island
		   is the containing block (see shell.scss), and a viewport-sized
		   backdrop would hang below it by the height of the chrome. */
		width: 100%;
		height: 100%;
		background: var(--background-transparent);
		/* z-index: 0; */
	}
	/* To disable blurring on slow mobile devices */
	@media (hover: hover) and (pointer: fine) {
		@supports (backdrop-filter: blur(5px)) {
			.container {
				background: var(--background-transparent);
			}
			.back {
				backdrop-filter: blur(8px);
			}
		}
	}

	.toggle {
		/* The ladder's furniture (`--z-furniture`, `water.css`): the door stands
		   over the page it opens, under the drawer it opens. */
		z-index: var(--z-furniture);

		bottom: 0;
		left: 0;
		border-radius: 0;
		border-top-right-radius: 20px;
	}
</style>
