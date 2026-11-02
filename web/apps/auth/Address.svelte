<script>
	/**
	 * **Where peers dial this box** — one `<details class="slice">` row on the
	 * settings page, the row the knob bands wear (`Settings.svelte`): a bold
	 * title, one dim line about itself, the work folded under the marker.
	 *
	 * Deliberately **not a knob**: that page's doctrine is that nothing on it
	 * knows a knob by name, and the address is not a local preference — it is
	 * a line in the root-signed family record (`docs/family_directory.md`).
	 * Every change is a signature, so the row says what that means before the
	 * click; the words live in `./address.js` so a test can pin them.
	 *
	 * Nothing is computed here. The record in force is `GET /fed` (this box's
	 * own node row), which is the dim line in the summary and the line the
	 * input starts from; the addresses the box would keep and every refusal
	 * come from the server's `dry_run`, exactly as the flip's and the pins' do,
	 * so the sentence on the button and the thing behind it cannot drift.
	 */
	import Confirm from "@comps/Confirm.svelte";
	import { notifications } from "/common/stores/notifications";
	import { is_offline } from "@utils/network";
	import { actions, refusal } from "./store";
	import { NOT_A_KNOB, CONSEQUENCE, ENV_VS_RECORD, SIGN } from "./address.js";

	/** This box's entry in the record, until `GET /fed` answers. */
	let mine;
	/** What the keeper has typed — one line, or a comma-separated few. */
	let typed = "";
	/** The server's dry run: the addresses it would keep, and `changed`. */
	let plan;
	/** The server's refusal, verbatim — never re-worded here. */
	let blocked;
	let confirming = false;
	let busy = false;

	function load() {
		return actions
			.get_fed()
			.then((v) => v.json())
			.then((doc) => {
				mine = (doc.nodes ?? []).find((n) => n.is_me);
				// Start from the record's own line, so an edit is an edit.
				if (!typed) typed = (mine?.addrs ?? []).join(", ");
			});
	}
	load().catch((e) => {
		// The settings page says "no box" once (`Offline.svelte`); a second
		// red card from this row would be the same fact twice.
		if (!is_offline(e)) notifications.addError(refusal(e));
	});

	/** Ask the server what this would do — the same reader, the same refusals. */
	function preview() {
		plan = undefined;
		blocked = undefined;
		if (!typed.trim()) return;
		busy = true;
		actions
			.address({ at: typed, dry_run: true })
			.then((v) => v.json())
			.then((v) => (plan = v))
			.catch((e) => (blocked = refusal(e)))
			.finally(() => (busy = false));
	}

	function commit(yes) {
		confirming = false;
		if (!yes || !plan) return;
		actions
			.address({ at: typed })
			.then((v) => v.json())
			.then((v) => {
				notifications.add(
					`${v.node} answers at ${v.after.join(", ") || "no address"} — record epoch ${v.epoch}.`
				);
				plan = undefined;
				typed = "";
				return load();
			})
			.catch((e) => notifications.addError(refusal(e)));
	}
</script>

<details class="slice">
	<!-- A band's tooltip, not a paragraph on the page: the reason this row is
	     not a knob is what a keeper wonders about, and it fits on hover. -->
	<summary title={NOT_A_KNOB}>
		<span class="stripe">
			<b>Where peers dial this box</b>
			<span class="said">
				{mine ? mine.addrs.join(", ") || "no address" : "…"}
			</span>
		</span>
	</summary>

	<label>
		Address
		<input
			class="border"
			bind:value={typed}
			title={ENV_VS_RECORD}
			placeholder="https://north.example, 192.168.1.5:4000"
		/>
	</label>
	<p class="hint">
		One or a few, comma-separated. A bare <code>host:port</code> is fine — the
		box adds the scheme — and anything that still isn't dialable is refused by
		name.
	</p>

	<p class="consequence">{CONSEQUENCE}</p>
	<button class="good" disabled={!typed.trim() || busy} on:click={preview}
		>{SIGN}</button
	>

	{#if blocked}
		<div class="plan warn">{blocked}</div>
	{/if}

	{#if plan}
		<div class="plan">
			<h3>What signing does</h3>
			<p>
				<b>epoch {plan.epoch + 1}</b>, signed with the family root key.
				<code>{plan.node}</code> answers at
				<code>{plan.after.join(", ") || "no address"}</code>.
			</p>
			{#if plan.changed}
				<button class="good" on:click={() => (confirming = true)}>
					Sign it — epoch {plan.epoch + 1}
				</button>
			{:else}
				<p>
					Nothing to sign: the record already lists that address, so no new
					epoch and nothing for every peer to re-fetch.
				</p>
			{/if}
		</div>
	{/if}

	{#if confirming && plan}
		<Confirm action={commit}>
			<h2 style="text-align:center">Sign this box's address?</h2>
			<div class="about">
				<p>{CONSEQUENCE}</p>
				<p>
					<code>{plan.node}</code> answers at
					<code>{plan.after.join(", ") || "no address"}</code>, from epoch
					{plan.epoch + 1}.
				</p>
				<p class="hint">{ENV_VS_RECORD}</p>
			</div>
		</Confirm>
	{/if}
</details>

<style>
	/* The bands' own row, borrowed: `.stripe`/`.said` are scoped to
	   `Settings.svelte`'s style, so this card's one row carries its own copy of
	   the same two rules and reads as the same kind of row. */
	.stripe {
		display: flex;
		flex-flow: row;
		gap: 0.5em;
		align-items: baseline;
	}
	.said {
		opacity: 0.7;
		font-size: 0.9em;
		flex: 1;
		min-width: 0;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	/* The sentence the whole card exists for: set apart, never a footnote. */
	.consequence {
		margin-block: 0.8em;
		padding-left: 0.8em;
		border-left: 4px solid var(--tone-warn);
	}
	.hint {
		font-size: 0.85em;
		opacity: 0.75;
	}
	.about {
		max-width: 32em;
	}
	/* A change of subject, not a rule — the same seam the flip uses. */
	.plan {
		margin-top: 1em;
		padding-top: 0.8em;
		border-top: 1px solid color-mix(in oklch, var(--text-main) 8%, transparent);
	}
	.plan.warn {
		border-left: 4px solid var(--tone-warn);
		padding-left: 0.8em;
	}
	label {
		display: block;
		margin-block: 0.5em;
	}
	input {
		display: block;
		width: 100%;
		font-family: inherit;
	}
	button:disabled {
		opacity: 0.4;
		cursor: not-allowed;
	}
</style>
