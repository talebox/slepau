<script>
	/**
	 * **Hand over the root key** — the fourth ceremony (docs/ui/federation.md).
	 *
	 * The one whose whole point is the half it cannot do. Signing writes *"that
	 * box may sign"*; the thing that lets it sign has to be carried there by
	 * hand. Root came out of the invite picker for exactly this reason, so this
	 * page is where the in-person carry finally gets a screen instead of a
	 * footnote in the "still owed" list.
	 *
	 * Same shape as `Flip.svelte`, and deliberately: a preview from the server
	 * (`dry_run`), a map that morphs into it, and the dangerous path behind a
	 * typed attestation. Two boxes that can both sign epoch+1 are two
	 * constitutions with valid signatures on them — the same failure as a
	 * split brain, so it gets the same treatment.
	 */
	import { Link } from "routing";
	import { at } from "./base";
	import Confirm from "@comps/Confirm.svelte";
	import FedMap from "@comps/FedMap.svelte";
	import { notifications } from "@stores/notifications";
	import { with_tier } from "@utils/fed_map";
	import { actions, refusal } from "./store";

	let doc;
	let to = "";
	/** Keep signing here too — the second-signer path. */
	let keep_signing = false;
	/** What the server says this would do — never computed here. */
	let plan;
	let blocked;
	/** The split-brain attestation: the taker's name, typed out. */
	let attest = "";
	let confirming;
	/** The map's morph. Off until asked, then it settles and stays. */
	let showing = false;

	$: signers = (doc?.nodes || []).filter((n) => n.tier === "root");
	/**
	 * Root implies member — a blind holder has no family key, so promoting one
	 * writes a signer that can't read what it signs about. Same shape as
	 * Flip's taker list, which hides blind holders for the same reason.
	 */
	$: takers = (doc?.nodes || []).filter((n) => n.serves && n.tier !== "root");
	$: blind = (doc?.nodes || []).filter((n) => !n.serves);
	$: attested = plan && attest.trim() === plan.to;
	$: ready = plan && (!plan.split || attested);
	/**
	 * The after, from the plan the server answered with. A tier change moves
	 * no box, so the morph is one mark gaining a pen — which is exactly what
	 * happens, and all that happens.
	 */
	$: next = plan && doc ? with_tier(doc, plan.to, "root") : null;
	$: focus = plan
		? { nodes: [plan.to, ...plan.signers_before].filter(Boolean), households: [] }
		: null;

	function refresh() {
		return actions
			.get_fed()
			.then((v) => v.json())
			.then((v) => (doc = v))
			.catch((e) => notifications.addError(refusal(e)));
	}

	/** Asks the server what this would do, without doing it. */
	function preview() {
		plan = undefined;
		blocked = undefined;
		attest = "";
		showing = false;
		if (!to) return;
		actions
			.handover({ to, keep_signing, dry_run: true })
			.then((v) => v.json())
			.then((v) => {
				plan = v;
				// One transition, on a real change, and it settles.
				setTimeout(() => (showing = true), 60);
			})
			.catch((e) => (blocked = refusal(e)));
	}

	function commit(yes) {
		confirming = false;
		if (!yes || !plan) return;
		actions
			.handover({ to: plan.to, keep_signing: plan.split, dry_run: false })
			.then((v) => v.json())
			.then((v) => {
				notifications.add(
					`${v.to} may sign the document from epoch ${v.epoch} on. Now walk the key over.`,
				);
				plan = undefined;
				attest = "";
				to = "";
				showing = false;
				return refresh();
			})
			.catch((e) => notifications.addError(refusal(e)));
	}

	$: {
		to;
		keep_signing;
		preview();
	}

	refresh();
</script>

<!-- Starts past the gear's corner — the notch discipline, docs/ui/chrome.md. -->
<h1 class="notch-clear">Hand over the root key</h1>

<div class="container">
	<div class="slice">
		<p>
			<b>This signs a document saying that box may sign. It sends nothing.</b>
			The root secret never travels — you carry it yourself, in person, from
			the recovery kit. Until you do, the document names a signer that
			cannot sign.
		</p>
		<p class="hint">
			Nobody hands the root key to a box that joined five minutes ago. You
			retire a machine that has run for years and promote one that has been
			a member for one. <Link to={at("/fed/how")}>How this family works</Link> has the rest.
		</p>
	</div>

	{#if doc && !doc.federated}
		<div class="slice">
			<h2>Your box is on its own.</h2>
			<p>{doc.why}</p>
			<p class="hint">
				The root key is already where it belongs — there is nobody to
				hand it to yet.
				<Link to={at("/fed/invites")}>Inviting your first node</Link> is
				what starts a family.
			</p>
		</div>
	{:else if doc}
		{#if !doc.holds_root}
			<div class="slice warn">
				<b>The root key isn't on this box.</b>
				<p>
					There is nothing here to hand over. Do this on the box that holds
					it — {signers.map((n) => n.name).join(", ") || "and this document names none"}.
				</p>
			</div>
		{/if}

		<div class="slice">
			<p>
				Signing today: {#each signers as n}<code>{n.name}</code>{/each}{#if !signers.length}<span
						class="hint">nobody in this document</span
					>{/if}
			</p>
			<label>
				Hand it to
				<select bind:value={to}>
					<option value="">…</option>
					{#each takers as n}
						<option value={n.name}>{n.name} — {n.household}</option>
					{/each}
				</select>
			</label>
			{#if blind.length}
				<p class="hint">
					Not listed: {blind.map((n) => n.name).join(", ")} — blind holders.
					They hold ciphertext and no key to open it, so a signer they became
					couldn't read what it signs about.
				</p>
			{/if}
			<label class="choice">
				<input type="checkbox" bind:checked={keep_signing} />
				<span>
					<b>Keep signing here too</b>
					<br />
					<span class="hint"
						>Two signers, not a hand-over. Leave this off unless you know why
						you want it.</span
					>
				</span>
			</label>
		</div>

		{#if blocked}
			<div class="slice warn">{blocked}</div>
		{/if}

		{#if plan && doc}
			<div class="slice" class:danger={plan.split}>
				<h2>What this would do</h2>
				<FedMap {doc} {next} {showing} {focus} tone={plan.split ? "bad" : ""}>
					{#if plan.stepping_down}
						Signing moves from <code>{plan.from}</code> to
						<code>{plan.to}</code>, at epoch {plan.epoch + 1}.
					{:else}
						<code>{plan.to}</code> may sign too, from epoch {plan.epoch + 1}
						on.
					{/if}
				</FedMap>
				<p>
					From that signature on, {plan.signers_after.length === 1
						? "the family has one signer"
						: `the family has ${plan.signers_after.length} signers`}:
					{#each plan.signers_after as s}<code>{s}</code>{/each}
				</p>

				<h3>What this does not do</h3>
				<p>
					<code>{plan.owed.key}</code> — {plan.owed.what}.
					<br />
					<span class="hint">{plan.owed.how}.</span>
				</p>

				{#if plan.split}
					<div class="attestation">
						<p>
							<b>This is the dangerous one.</b> Two boxes that can both sign
							the next epoch are two constitutions, each with a valid
							signature on it. Whichever the others read first wins, and
							the other one's family is fenced out of its own data.
						</p>
						<p>
							The safe shape is a hand-over: one signer before, one after.
							Only continue if you know why you want two. Type
							<code>{plan.to}</code> to say so:
						</p>
						<input
							class="border"
							bind:value={attest}
							placeholder={plan.to}
							autocomplete="off"
						/>
					</div>
				{/if}

				<button
					class:good={!plan.split}
					class:bad={plan.split}
					disabled={!ready}
					on:click={() => (confirming = true)}
				>
					{plan.split
						? `Sign — ${plan.signers_after.length} boxes may sign`
						: `Hand it over to ${plan.to}`}
				</button>
			</div>
		{/if}
	{/if}

	<div class="ceremonies">
		<Link to={at("/fed")}>← Back to the family</Link>
	</div>
</div>

{#if confirming && plan}
	<Confirm action={commit} inverted={plan.split}>
		<h2 style="text-align:center">
			Sign <code>{plan.to}</code> in as a signer?
		</h2>
		<div class="about">
			<p>
				Epoch {plan.epoch + 1}, signed with the family root key.
				{#if plan.stepping_down}
					<code>{plan.from}</code> stops signing the moment it reads it.
				{/if}
			</p>
			<p>
				<b>Then walk the key over.</b> Take
				<code>root.k</code> out of the recovery kit and put it on
				<code>{plan.to}</code> yourself. Until you do, that box is a signer
				that cannot sign, and this page will keep saying so.
			</p>
			{#if plan.split}
				<p class="bad-text">
					You have said you want two signers. Two documents at the same
					epoch, both valid, is a family that has to be repaired by hand.
				</p>
			{/if}
		</div>
	</Confirm>
{/if}

<style>
	.container {
		display: flex;
		flex-flow: column;
		gap: 1em;
		max-width: 46em;
	}
	.hint {
		font-size: 0.85em;
		opacity: 0.75;
	}
	.about {
		max-width: 32em;
	}
	.warn {
		border-left: 4px solid var(--tone-warn);
	}
	.danger {
		border-left: 4px solid var(--tone-bad);
	}
	.attestation {
		background: color-mix(in oklab, var(--tone-bad) 10%, transparent);
		border-radius: 8px;
		padding: 0.8em;
		margin-block: 1em;
	}
	.bad-text {
		color: var(--tone-bad);
	}
	label {
		display: block;
		margin-block: 0.5em;
	}
	label.choice {
		display: grid;
		grid-template-columns: auto 1fr;
		gap: 0.6em;
		align-items: start;
		margin-block: 0.8em;
	}
	label.choice input {
		margin: 0.25em 0 0 0;
	}
	code + code {
		margin-left: 0.4em;
	}
	button:disabled {
		opacity: 0.4;
		cursor: not-allowed;
	}
	.ceremonies {
		display: flex;
		gap: 1em;
		flex-wrap: wrap;
	}
</style>
