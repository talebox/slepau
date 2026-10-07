<script>
	/**
	 * The admin panel — auth's gated routes, split out of `Index.svelte` so the
	 * account page (`Account.svelte`) can sit beside it without inheriting the
	 * admin gate.
	 *
	 * `Index.svelte` is now a thin outer router: `account` → Account (every
	 * member), everything else → here. The gate (`user_assert_admin`) wraps this
	 * whole component, so a member landing on `/app/auth/` is told which room
	 * this is and pointed at the one that's theirs — never silently redirected.
	 *
	 * **Two rooms, one panel** (docs/auth_super.md, §13). Admins run the
	 * people: the desk, People, Invites. The family page and the box settings
	 * are the keeper's, so they carry a second `Gate` of their own — a whole
	 * page each, never half of one. An admin who follows a stray link to
	 * `/fed` is told which room it is, the same way a member is told at the
	 * panel's own door.
	 *
	 * The panel's own door is the **front desk** (`Desk.svelte`): the landing
	 * owes you the queue, and the inventory is a room you walk into
	 * (docs/ui/auth.md). People and Invites are top-level — the box is one
	 * household with one list of people (docs/auth_roles.md). Every ceremony
	 * has a route here — including `fed/root`, which for a while had a
	 * complete page and no way to reach it.
	 *
	 * The panel's shared furniture (the slices, the way back up, the two verdict
	 * buttons) lives in this component's style block scoped to `.panel`, global
	 * because the markup wearing those classes belongs to the pages below.
	 */
	import { Router, Route } from "routing";
	import { BASE } from "./base";
	import Gate from "@comps/Gate.svelte";
	import { user_assert_admin, user_assert_super } from "@stores/user";
	import Desk from "./Desk.svelte";
	import Users from "./Users.svelte";
	import Invites from "./Invites.svelte";
	import Settings from "./Settings.svelte";
	import Federation from "./Federation.svelte";
	import How from "./How.svelte";

	/** One sentence for both of the keeper's rooms, so they refuse alike. */
	const SUPERS_ROOM = "This is the super's room \u2014 the box, its boxes and its settings.";
</script>

<Gate assert={user_assert_admin} what="This is the admins' desk.">
	<div class="panel">
		<Router basepath={BASE}>
			<!-- The landing is the queue, not the inventory: People is a room,
			     not the door (docs/ui/auth.md, "The desk"). -->
			<Route component={Desk} />
			<Route path="users" component={Users} />
			<Route path="invites" component={Invites} />
			<!-- The keeper's two rooms. Both halves of the settings are
			     box-wide defaults, and every ceremony on the family page
			     enrols or places a *box* — neither is about who is in the
			     house (docs/auth_super.md, Decisions 3 and 5). -->
			<Route path="settings">
				<Gate assert={user_assert_super} what={SUPERS_ROOM}>
					<Settings />
				</Gate>
			</Route>
			<!-- The family page holds every ceremony; the tutorial is the one
			     other federation room — see web/apps/auth/Federation.svelte. -->
			<Route path="fed">
				<Gate assert={user_assert_super} what={SUPERS_ROOM}>
					<Federation />
				</Gate>
			</Route>
			<Route path="fed/how">
				<Gate assert={user_assert_super} what={SUPERS_ROOM}>
					<How />
				</Gate>
			</Route>
		</Router>
	</div>
</Gate>

<style>
	.panel :global(.slices) {
		display: flex;
		flex-flow: column;
		gap: 1em;
		align-items: center;
		width: 100%;
		justify-content: stretch;
	}

	.panel :global(.slice) {
		margin: 0;
		width: 100%;
		padding: 0.5em 1em;
		border-radius: 6px;
		outline: 1px solid grey;
	}

	/* A box means "you can act here". Plain slices are the reading kind —
	   same width and padding so the text lines up, no outline. */
	.panel :global(.slice.plain) {
		outline: none;
	}

	.panel :global(.slice > summary) {
		width: 100%;
		display: flex;
		flex-flow: row;
		gap: 0.5em;
		align-items: center;
		padding: 0;
		margin: 0;
		background: initial;
	}

	.panel :global(details) {
		margin: 0;
	}

	.panel :global(details[open].slice > summary) {
		margin-bottom: 1em;
	}

	/* A text glyph, not an emoji: it follows the theme's text color. */
	.panel :global(details.slice > summary::before) {
		content: "▸";
		opacity: 0.6;
	}

	.panel :global(details[open].slice > summary::before) {
		transform: rotate(90deg);
	}

	.panel :global(.new) {
		background: initial;
	}

	.panel :global(.bad) {
		outline: 1px solid color-mix(in oklch, var(--tone-bad) 55%, transparent);
	}

	.panel :global(.good) {
		outline: 1px solid color-mix(in oklch, var(--tone-ok) 55%, transparent);
	}

	/* **A record's own row of acts** — a grid that fills the card, so the buttons
	   share the width instead of each being its own size in a centred, ragged
	   wrap. The columns are `auto-fit` over a floor one label fits in, so the
	   card decides: two acts per line on a phone, all four on a desk, four equal
	   buttons either way. (It used to be the page's own
	   `margin:auto;width:max-content`, which cannot fit a phone at all — the row
	   ran off the card with nothing to scroll and the last button was
	   unreachable.) **The buttons' own `margin`** (water.css: `6px` right and
	   bottom) **is spent as this grid's `gap`**, or the two would add up on every
	   line and the row would read as four loose pills. */
	.panel :global(.acts) {
		display: grid;
		grid-template-columns: repeat(auto-fit, minmax(8.5rem, 1fr));
		gap: 0.35rem;
	}

	.panel :global(.acts > button) {
		margin: 0;
	}
</style>
