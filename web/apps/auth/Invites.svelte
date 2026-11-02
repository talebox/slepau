<script>
	import { navigate } from "routing";
	import { BASE, at } from "./base";
	import Confirm from "@comps/Confirm.svelte";
	import PassedSince from "@comps/PassedSince.svelte";
	import { notifications } from "@stores/notifications";
	import { user_promise } from "@stores/user";
	import { is_super } from "@utils/standing";
	import { second_to_pretty } from "@utils/utils";
	import { is_offline } from "@utils/network";
	import Offline from "@comps/Offline.svelte";
	import { actions, INVITE_AGES } from "./store";
	import Duration from "./Duration.svelte";
	import InviteLink from "./InviteLink.svelte";
	import Claims from "./Claims.svelte";
	import { summary } from "./claims.js";
	import { bytes_to_pretty } from "@utils/utils";

	let slice;
	/** No box to list the links from — one line, no toast, and the mint form
	 * stays (a mint is a write, and the next one says what a write does). */
	let offline = false;
	/** The one mint whose secret we still have in memory. */
	let minted;
	let user = "";
	/**
	 * What this invite carries, as controls and not a comma-separated box
	 * (docs/auth_super.md, §11): a kid is invited *with* a 2 GB limit and no
	 * web search, from the first sign-in.
	 */
	let claims = {};
	let max_age = 86400;

	/** A service account is a user with grants; the grants are the toggles. */
	let service = { user: "", pass: "" };
	let service_claims = { caps: ["status:read"] };
	let show_service;
	let selected;

	/** The claims table, riding the answer this page already asks for. */
	$: shape = slice?.claims_shape ?? [];
	/**
	 * The household's defaults and the box's ceiling, off the same answer: an
	 * invite carries claims that start where the household left them, and a
	 * tool the box has off is not one of them.
	 */
	$: everyone = slice?.claims_everyone ?? {};
	$: ceiling = slice?.claims_ceiling ?? {};
	/** Just the grants, for the one dialog whose whole body is grants. */
	$: grants = shape.filter((c) => c.name === "caps");
	/**
	 * **Is the viewer the keeper?** A claim the table marks `who = "super"` is
	 * the keeper's alone — the door refuses an admin either way, on a person's
	 * record or on a link — so an invite draws it locked (`Claims.svelte`).
	 */
	let keeper = false;
	user_promise.then((u) => (keeper = is_super(u.claims))).catch(() => {});

	function refresh() {
		return actions
			.get_invites()
			.then((v) => v.json())
			.then((v) => {
				slice = v;
				offline = false;
			})
			.catch((e) => {
				if (is_offline(e)) offline = true;
				else notifications.addError(e);
			});
	}
	function create() {
		actions
			.new_invite({
				user: user.trim(),
				kind: "enroll",
				max_age: Number(max_age) || 0,
				claims,
			})
			.then((v) => v.json())
			.then((v) => {
				minted = v;
				user = "";
				claims = {};
				return refresh();
			})
			.then(() => notifications.add("Invite minted."))
			.catch(notifications.addError);
	}
	function on_delete_confirm(yes) {
		if (yes && selected) {
			actions
				.del_invite(selected.id)
				.then(refresh)
				.then(() => notifications.add("Invite revoked."))
				.catch(notifications.addError);
		}
		selected = undefined;
	}
	function create_service() {
		actions
			.new_service({
				user: service.user.trim(),
				pass: service.pass,
				caps: service_claims.caps ?? [],
			})
			.then(() => {
				notifications.add(`Service account ${service.user} created.`);
				show_service = false;
				service = { user: "", pass: "" };
				service_claims = { caps: ["status:read"] };
			})
			.catch(notifications.addError);
	}

	refresh();
</script>

<!-- Starts past the gear's corner — the notch discipline, docs/ui/chrome.md. -->
<h1 class="notch-clear">
	Invites
	<button
		class="icon"
		title="People"
		on:click={() => navigate(at(`/users`))}
	>
		<svg fill="currentColor" viewBox="0 0 16 16">
			<path
				d="M7 14s-1 0-1-1 1-4 5-4 5 3 5 4-1 1-1 1H7Zm4-6a3 3 0 1 0 0-6 3 3 0 0 0 0 6Zm-5.784 6A2.238 2.238 0 0 1 5 13c0-1.355.68-2.75 1.936-3.72A6.325 6.325 0 0 0 5 9c-4 0-5 3-5 4s1 1 1 1h4.216ZM4.5 8a2.5 2.5 0 1 0 0-5 2.5 2.5 0 0 0 0 5Z"
			/>
		</svg>
	</button>
</h1>

<div class="container">
	<p class="blurb">
		An invite is a link (and the same link as a QR) that works exactly
		once. Whoever opens it picks their own password and lands logged in —
		you never see it, and there is nothing to read back out later.
	</p>

	{#if offline}
		<Offline />
	{/if}

	<details class="slice" open>
		<summary><b>Mint one</b></summary>

		<div class="field">
			<label class="field-label" for="invite-user">Username</label>
			<input
				id="invite-user"
				class="border wide"
				bind:value={user}
				pattern={process.env.REGEX_USERNAME}
				placeholder="leave empty to let them pick"
			/>
		</div>

		<!-- Not a comma-separated box any more: every claim is a control, and
			 an invite carries the same ones a person's record does (§11). -->
		{#if shape.length}
			<div class="field">
				<span class="field-label">What they get</span>
				<p class="hint">
					Everything starts where the household left it. Turn one and
					they carry it from the first sign-in.
				</p>
				<Claims {shape} bind:claims defaults={everyone} {ceiling} {keeper} />
			</div>
		{/if}

		<div class="field">
			<span class="field-label">Good for</span>
			<Duration bind:value={max_age} presets={INVITE_AGES} />
		</div>

		<div class="field">
			<button class="good" on:click={create}>Mint invite</button>
		</div>
	</details>

	{#if minted}
		<div class="slice">
			<InviteLink invite={minted} />
			<div style="text-align:center">
				<button on:click={() => (minted = undefined)}>Done</button>
			</div>
		</div>
	{/if}

	<div class="slices">
		{#if slice}
			{#each slice.items as invite (invite.id)}
				<div class="slice row">
					<code>{invite.id}</code>
					<span>
						{invite.kind === "reset" ? "reset" : "enroll"}
						{#if invite.user}<code>{invite.user}</code>{/if}
					</span>
					<!-- What this link hands over, as a sentence — a minted
						 invite is read-only, so it says it and stops. -->
					{#if Object.keys(invite.claims ?? {}).length}
						<span class="hint"
							>{summary(shape, invite.claims, {
								bytes: bytes_to_pretty,
							})}</span
						>
					{/if}
					<div style="flex-grow:1" />
					<span class="hint">
						by <code>{invite.issuer}</code>,
						<PassedSince epoch_seconds={invite.created} /> ago, expires in
						{second_to_pretty(
							Math.max(invite.expires - Date.now() / 1000, 0),
						)}
					</span>
					<button class="bad" on:click={() => (selected = invite)}
						>Revoke</button
					>
				</div>
			{/each}
			{#if slice.items.length === 0}
				<div>No invites outstanding</div>
			{/if}
		{/if}
	</div>

	<details class="slice">
		<summary><b>Service account</b></summary>
		<p>
			A service account is just a user with capabilities: it signs in with
			a password like anyone else, and a human never types it. There is no
			second kind of user.
		</p>
		<p>
			The one this ships for is the safety screen's status reader, holding
			<code>status:read</code> and nothing else.
		</p>
		<button on:click={() => (show_service = true)}>Create one</button>
	</details>
</div>

{#if selected}
	<Confirm action={on_delete_confirm} inverted>
		<h2 style="text-align:center">Revoke invite {selected.id}?</h2>
		<p>The link stops working immediately.</p>
	</Confirm>
{/if}
{#if show_service}
	<Confirm
		action={(yes) => (yes ? create_service() : (show_service = false))}
	>
		<h2 style="text-align:center">New service account</h2>
		<label>
			Username
			<input bind:value={service.user} />
		</label>
		<label>
			Password
			<input type="password" autocomplete="off" bind:value={service.pass} />
		</label>
		<!-- The same grants toggles, and only those: a service account's whole
			 point is one door and nothing else. -->
		<div style="max-width:24em">
			<Claims
				shape={grants}
				bind:claims={service_claims}
				defaults={everyone}
				{ceiling}
				{keeper}
			/>
		</div>
	</Confirm>
{/if}

<style>
	.container {
		display: flex;
		flex-flow: column;
		gap: 1em;
	}
	.blurb {
		max-width: 40em;
	}
	.hint {
		font-size: 0.85em;
		opacity: 0.75;
	}
	/* A change of subject, not a rule. No <hr>. */
	.field {
		padding-block: 1em;
		border-top: 1px solid color-mix(in oklch, var(--text-main) 8%, transparent);
	}
	.field:first-of-type {
		border-top: none;
	}
	.field > p:last-child {
		margin-bottom: 0;
	}
	.field-label {
		display: block;
		font-weight: bold;
		opacity: 0.8;
		margin-bottom: 0.5em;
	}
	input.wide {
		width: 100%;
		max-width: 22em;
		margin: 0;
	}
	.row {
		display: flex;
		align-items: center;
		gap: 0.8em;
		flex-wrap: wrap;
	}
	label {
		display: block;
		margin-block: 0.5em;
	}
	button.icon {
		width: 1.6em;
		height: 1.6em;
		padding: 0.2em;
		background: transparent;
		border-radius: 8px;
		float: right;
	}
	button.icon:hover {
		background: #08f8;
	}
</style>
