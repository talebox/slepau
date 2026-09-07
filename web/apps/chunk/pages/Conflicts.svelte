<script>
	/**
	 * Conflicts inbox.
	 *
	 * A conflict copy is a real chunk carrying `conflict_of: <original>`. This
	 * page lists them and opens each one beside its original. Resolving is
	 * human: edit the original, delete the copy. Nothing merges itself, ever.
	 */
	import { slide } from "svelte/transition";
	import { actions, conflicts$, db, editing_id$ } from "../store";
	import PassedSince from "@comps/PassedSince.svelte";
	import Confirm from "@comps/Confirm.svelte";
	import Receipts from "../comps/Receipts.svelte";
	import notifications from "@stores/notifications";
	import { REGEX_TITLE } from "@utils/utils";

	/** Which copy is open beside its original */
	let open_id = undefined;
	/** Which copy the user is about to delete */
	let deleting_id = undefined;

	$: conflicts = Array.isArray($conflicts$) ? $conflicts$ : [];
	$: open = conflicts.find((v) => v.id === open_id);
	// The server lifts the marker out of `props` too, so even the
	// prop-less Notes view can mark a copy in place
	$: original_id = open?.conflict_of ?? open?.props?.conflict_of;

	let copy_value$, original_value$;
	$: copy_value$ = open ? db.subscribeTo(`chunks/${open.id}/value`) : undefined;
	$: original_value$ = original_id
		? db.subscribeTo(`chunks/${original_id}/value`)
		: undefined;

	$: copy_value = copy_value$ ? $copy_value$ : undefined;
	$: original_value = original_value$ ? $original_value$ : undefined;

	const title = (v) => v?.props?.title ?? "Untitled";
	/** The original arrives as a value, not a view, so read its heading */
	const title_of = (value) => value?.match(REGEX_TITLE)?.[1]?.trim();

	function toggle(id) {
		open_id = open_id === id ? undefined : id;
	}
	function delete_copy(id) {
		actions.chunks.del([id]).then(() => {
			if (open_id === id) open_id = undefined;
			db.maybe_request_views();
		});
	}
	function copy_text(v) {
		navigator.clipboard.writeText(v ?? "").then(
			() => notifications.add("The copy's text is in your clipboard."),
			() => notifications.addError("Couldn't copy, select it by hand."),
		);
	}
</script>

<!-- The page pads the serration and says how far in it stands; the heading is
     the one line that would hit the corner (docs/ui/chrome.md). -->
<div class="conflicts page serration-pad">
	<h2 class="notch-clear">Conflicts {conflicts.length ? `(${conflicts.length})` : ""}</h2>
	<!-- A deleted copy's receipt: Undo brings the copy back, like any note -->
	<Receipts bare />

	{#if !$conflicts$}
		<p class="detail">Asking the server…</p>
	{:else if !conflicts.length}
		<div class="tip fc">
			<span>Nothing to resolve 🎉</span>
			<span class="detail">
				A copy shows up here when an edit made offline met a newer note at
				home.
			</span>
		</div>
	{:else}
		<p class="detail">
			Two edits met. Nothing was merged — you decide what stays.
		</p>

		{#each conflicts as c (c.id)}
			<div class="entry" transition:slide>
				<button class="head fr fac" on:click={() => toggle(c.id)}>
					<span style="flex-grow:1;text-align:left">{title(c)}</span>
					<span class="detail">copy of {c.conflict_of ?? c.props?.conflict_of ?? "?"}</span>
					{#if c.modified}
						<span class="detail"><PassedSince epoch_seconds={c.modified} /></span>
					{/if}
				</button>

				{#if c.id === open_id}
					<div class="pair" transition:slide>
						<div class="side">
							<h4>
								Original
								<span class="detail">
									{title_of(original_value) ?? original_id ?? ""}
								</span>
							</h4>
							<pre>{original_value ?? "…"}</pre>
							<div class="actions fr">
								<button on:click={() => ($editing_id$ = original_id)}>
									Edit the original
								</button>
							</div>
						</div>

						<div class="side">
							<h4>
								Copy <span class="detail">{title(c)}</span>
							</h4>
							<pre>{copy_value ?? "…"}</pre>
							<div class="actions fr">
								<button on:click={() => copy_text(copy_value)}>
									Copy its text
								</button>
								<button class="bad" on:click={() => (deleting_id = c.id)}>
									Delete the copy
								</button>
							</div>
						</div>
					</div>
				{/if}
			</div>
		{/each}
	{/if}
</div>

{#if deleting_id}
	<Confirm
		inverted
		action={(yes) => {
			if (yes) delete_copy(deleting_id);
			deleting_id = undefined;
		}}
	>
		Delete this conflict copy? The original stays exactly as it is.
	</Confirm>
{/if}

<slot />

<style>
	.conflicts {
		/* Not the `padding` shorthand: it would out-specify .serration-pad's
		   padding-top. The two vars are this box's half of the discipline — its
		   own gap under the serration, and how far in it already stands. */
		padding-inline: 1em;
		padding-bottom: 40vh;
		--serration-gap: 1em;
		--notch-inset: 1em;
	}
	.detail {
		opacity: 0.7;
		font-size: 0.85em;
		font-weight: normal;
	}
	.entry {
		border: 1px solid var(--border);
		border-radius: 10px;
		margin-block: 0.7em;
		overflow: hidden;
	}
	.head {
		width: 100%;
		margin: 0;
		gap: 0.7em;
		border-radius: 0;
		background: var(--background-alt);
	}
	.pair {
		display: grid;
		grid-template-columns: 1fr;
		gap: 1em;
		padding: 1em;
	}
	@media (min-width: 56rem) {
		.pair {
			grid-template-columns: 1fr 1fr;
		}
	}
	.side h4 {
		margin: 0 0 0.4em 0;
	}
	.side pre {
		max-height: 40vh;
		overflow: auto;
		white-space: pre-wrap;
		overflow-wrap: anywhere;
		margin: 0;
	}
	.actions {
		flex-wrap: wrap;
		gap: 0.5em;
		margin-top: 0.5em;
	}
	.actions button {
		margin: 0;
	}
	.bad {
		color: #b93737;
	}
</style>
