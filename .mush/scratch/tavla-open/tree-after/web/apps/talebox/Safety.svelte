<script>
	/**
	 * The safety strip: the home island's one question, *is the family's
	 * data safe?*
	 *
	 * **It is one line, always** (`docs/ui/plan.md`, rule 4): a dot, the
	 * headline, and when the last backup was. Nothing expands here anymore —
	 * the verdict table moved to vreji's Safe band (docs/ui/vreji.md, "Home
	 * demotes, vreji absorbs"), and for a super the strip *is* the way there:
	 * a plain `<a>` through `app_href` (the cross-island rule — never
	 * `navigate()`). For everyone else it is inert. One truth, one place:
	 * headline on the porch, table in the observatory.
	 *
	 * The payload comes from `GET /vreji/safety` and is fetched **once, by the
	 * island** — the conflicts badge beside this reads the same response, and
	 * one screen asking twice for one truth is two truths waiting to disagree.
	 * `undefined` (no capability, refused) renders nothing at all: silence over
	 * ceremony, rule 2. `down` is the other case and not the same one — the log
	 * this reads isn't answering, so the honest thing is one line saying we
	 * can't tell. An absent strip would read as a safe one.
	 *
	 * The line's shape is this component's; its words and dot rule are
	 * `@utils/verdict`'s — the same module vreji's Safe band renders, so the
	 * two can't drift.
	 */
	import PassedSince from "@comps/PassedSince.svelte";
	import { app_href } from "@stores/registry";
	import { user_promise } from "@stores/user";
	import { is_super as super_of } from "@utils/standing";
	import { UNKNOWN, dot_of } from "@utils/verdict";

	/** The `/vreji/safety` payload, or undefined — see above. */
	export let safety = undefined;
	/** The log isn't answering. One line, inert — there is no room to link to. */
	export let down = false;

	// Only a super may enter the observatory (docs/ui/vreji.md, "Who gets
	// in"), so only a super's strip is the link. `user_claims` is a plain
	// object with no moment to subscribe at; the promise is the answer.
	let is_super = false;
	user_promise.then((u) => (is_super = super_of(u.claims))).catch(() => {});
</script>

{#if down}
	<div class="unknown">
		<div class="dot {UNKNOWN.dot}" />
		<span class="headline">{UNKNOWN.headline}</span>
		<div class="grow" />
		<span class="since">{UNKNOWN.detail}</span>
	</div>
{:else if safety}
	<!-- one line: dot, headline, the backup's age. A door for the super,
	     inert for everyone else. -->
	<svelte:element
		this={is_super ? "a" : "div"}
		class="strip-line"
		href={is_super ? app_href("vreji", "/app") : undefined}
	>
		<div class="dot {dot_of(safety.state)}" />
		<span class="headline">{safety.headline}</span>
		<div class="grow" />
		{#if safety.seal}
			<span class="since">
				backed up <PassedSince epoch_seconds={safety.seal.at} /> ago
			</span>
		{:else}
			<span class="since">never backed up</span>
		{/if}
	</svelte:element>
{/if}

<style>
	/* The same row as every other strip on the home island: dot, what it
	   says, then the quiet tail pushed right. One line, always — the table
	   is vreji's now. */
	.strip-line,
	.unknown {
		display: flex;
		align-items: center;
		gap: 0.6em;
	}
	a.strip-line {
		color: inherit;
		text-decoration: none;
	}
	a.strip-line:hover .headline {
		text-decoration: underline;
	}
	.grow {
		flex: 1;
	}
	.headline {
		min-width: 0;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
		font-weight: bold;
	}
	/* Not a tone: unknown is not a state of your data, it's a state of our
	   knowledge. A hollow ring says that without claiming amber — `dot_of`
	   decides when, the ring is this room's. */
	.dot.hollow {
		background: none;
		border: 2px solid var(--text-muted, #888);
		box-sizing: border-box;
	}
	/* Matches `.go` on the neighbouring strips, down to the numbers. */
	.since {
		font-size: 0.85em;
		opacity: 0.7;
		white-space: nowrap;
	}
	.dot {
		width: 0.7em;
		height: 0.7em;
		border-radius: 99px;
		background: var(--tone-ok, green);
		flex-shrink: 0;
	}
	.dot.warn {
		background: var(--tone-warn, #d2b42d);
	}
	.dot.bad {
		background: var(--tone-bad, red);
	}
</style>
