<script>
	/**
	 * **Where peers dial this box** — a card of its own on the settings page.
	 *
	 * Deliberately **not a knob**: that page's doctrine is that nothing on it
	 * knows a knob by name, and the address is not a local preference — it is
	 * a line in the root-signed family record (`docs/family_directory.md`).
	 * Every change is a signature, so the card says what that means before the
	 * click; the words live in `./address.js` so a test can pin them.
	 *
	 * Nothing is computed here. The record in force is `GET /fed` (this box's
	 * own node row); the addresses the box would keep and every refusal come
	 * from the server's `dry_run`, exactly as the flip's and the pins' do, so
	 * the sentence on the button and the thing behind it cannot drift.
	 */
	import Confirm from "@comps/Confirm.svelte";
	import { notifications } from "/common/stores/notifications";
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
	load().catch((e) => notifications.addError(refusal(e)));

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

<h2>Where peers dial this box</h2>
<p class="not-a-knob">{NOT_A_KNOB}</p>

{#if mine}
	<p>
		Now: <code>{mine.addrs.join(", ") || "no address"}</code>
	</p>
{/if}

<label>
	Address
	<textarea
		class="border"
		bind:value={typed}
		rows="2"
		placeholder="https://north.example, 192.168.1.5:4000"
	></textarea>
</label>
<p class="hint">
	One or a few, comma-separated. A bare <code>host:port</code> is fine — the
	box adds the scheme — and anything that still isn't dialable is refused by
	name.
</p>

<p class="consequence">{CONSEQUENCE}</p>
<p class="hint">{ENV_VS_RECORD}</p>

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

<style>
	.not-a-knob {
		opacity: 0.8;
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
	textarea {
		display: block;
		width: 100%;
		font-family: inherit;
	}
	button:disabled {
		opacity: 0.4;
		cursor: not-allowed;
	}
</style>
