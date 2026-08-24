<script>
	import Confirm from "@comps/Confirm.svelte";
	import Gate from "@comps/Gate.svelte";
	import PassedSince from "@comps/PassedSince.svelte";
	import { user_assert_super } from "@stores/user";
	import { debounce } from "@utils/timeout";
	import { second_to_pretty } from "@utils/utils";
	import CodeList from "../../common/comps/CodeList.svelte";
	import { actions } from "./store";
	import { notifications } from "/common/stores/notifications";

	let filter;
	let slice;
	let selected;
	// Showing delete confirm
	let show_delete, show_new;

	function refresh() {
		// Quiet for anyone the gate below is already refusing: an error toast
		// over an honest refusal teaches nothing.
		return user_assert_super().then(
			() =>
				actions
					.get_admins({ any: filter })
					.then((v) => v.json())
					.then((v) => {
						slice = v;
					}, notifications.addError),
			() => {},
		);
	}
	function reset() {
		refresh().then(() => notifications.add("Changes reset."));
	}
	function on_new_confirm(yes) {
		let username = selected[0];
		if (yes && selected) {
			actions
				.new_admin(selected)
				.then(() => {
					notifications.add(`${username} created.`);
					show_new = false;
					selected = undefined;
				})
				.then(refresh)
				.catch(notifications.addError);
		} else {
			show_new = false;
			selected = undefined;
		}
	}
	function on_delete_confirm(yes) {
		let username = selected.user;
		if (yes && selected) {
			actions
				.del_admin(selected.user)
				.then(() => notifications.add(`${username} deleted.`))
				.then(refresh)
				.catch(notifications.addError);
		}
		show_delete = false;
		selected = undefined;
	}
	function revoke(username) {
		actions
			.revoke_admin(username)
			.then(refresh)
			.then(() => notifications.add(`${username}'s tokens refused.`))
			.catch(notifications.addError);
	}
	function on_save(user) {
		actions
			.mod_admin(user.user, user)
			.then(
				() => notifications.add(`${user.user} saved.`)
			)
			.then(refresh)
			.catch(notifications.addError);
	}

	refresh(filter)
	$: {
		debounce(() => refresh(filter), 1000);
	}
	function on_want_new() {
		selected = ["", ""];
		show_new = true;
	}
</script>

<!-- Starts past the gear's corner — the notch discipline, docs/ui/chrome.md. -->
<!-- The supers' room (docs/ui/auth.md, the map): a different record from a
     site's members, and a different door. The desk only shows this door to a
     super; the gate is for whoever arrives by the address. -->
<Gate assert={user_assert_super} what="This room is the super admins'.">
	<h1 class="notch-clear">Admins</h1>
	<div class="container">
		<div style="display:flex;align-items:center;" class="fw">
			<input
				class="search"
				style="background:var(--background);border-radius:6px;padding:8px;padding-inline:12px;margin:0;flex-grow:3"
				placeholder="🔍 Search admin names..."
				bind:value={filter}
			/>
			<div style="flex-grow:1;text-align:right">
				<code>{Math.min(slice?.total || 0, 10)} / {slice?.total || 0}</code>
			</div>
		</div>

		<div class="slices">
			{#if slice}
				{#each slice.items as admin (admin.user)}
					<details class="slice">
						<summary>
							<code>{admin.user}</code>
							<div style="flex-grow:1" />

							<code>{admin.sites.length} sites</code>
							<svg
								style:fill={admin.active
									? "var(--tone-ok)"
									: "var(--tone-bad)"}
								viewBox="0 0 100 100"
							>
								<circle cx="50%" cy="50%" r="50" />
							</svg>
							<button
								class="icon delete"
								title="Delete admin"
								on:click={() => {
									selected = admin;
									show_delete = true;
								}}
							>
								<svg fill="currentColor" viewBox="0 0 16 16">
									<path
										d="M2.037 3.225A.703.703 0 0 1 2 3c0-1.105 2.686-2 6-2s6 .895 6 2a.702.702 0 0 1-.037.225l-1.684 10.104A2 2 0 0 1 10.305 15H5.694a2 2 0 0 1-1.973-1.671L2.037 3.225zm9.89-.69C10.966 2.214 9.578 2 8 2c-1.58 0-2.968.215-3.926.534-.477.16-.795.327-.975.466.18.14.498.307.975.466C5.032 3.786 6.42 4 8 4s2.967-.215 3.926-.534c.477-.16.795-.327.975-.466-.18-.14-.498-.307-.975-.466z"
									/>
								</svg>
							</button>
						</summary>
						<details>
							<summary
								>Active:
								{#if admin.active}
									<b style="color:var(--tone-ok)">yes</b>
								{:else}
									<b style="color:var(--tone-bad)">no</b>
								{/if}
							</summary>

							<p>
								This admin <b>{admin.active ? "can" : "can't"}</b> sign in.
							</p>

							<p>
								Disabling stops <b>new</b> sign-ins. Tokens already handed out
								keep working until they expire, unless you revoke them below.
							</p>
							<button
								style:color={admin.active
									? "var(--tone-bad)"
									: "var(--tone-ok)"}
								on:click={() => (admin.active = !admin.active)}
								>{admin.active ? "Disable" : "Enable"}</button
							>
							<p class="hint">Takes effect when you Save below.</p>
						</details>

						<details>
							<summary
								>Sessions: <code>{admin.sessions?.length ?? 0}</code></summary
							>
							<p>
								Tokens auth handed out that <b>would still verify</b>. Not a
								device list: a browser that threw its cookie away still shows
								here until the token expires. Admin tokens last
								<code>1 day</code>.
							</p>
							{#each admin.sessions || [] as session}
								<div style="display:flex;gap:1em;align-items:center">
									<code>{session.ip}</code>
									<span style="font-size:.9em">
										signed in <PassedSince epoch_seconds={session.at} /> ago,
										expires in
										{second_to_pretty(
											Math.max(session.exp - Date.now() / 1000, 0),
										)}
									</span>
								</div>
							{:else}
								<div>No outstanding tokens.</div>
							{/each}
							<p>
								Revoking marks <b>now</b> as the watermark for the name
								<code>{admin.user}</code>: every token issued up to this second
								is refused the next time it's presented, <b>everywhere</b>.
								Because a token only carries the name, this also covers that
								name as a member of any site.
							</p>
							<button class="bad" on:click={() => revoke(admin.user)}
								>Revoke sessions</button
							>
						</details>

						<details>
							<summary
								>Claims: <code>{Object.entries(admin.claims).length}</code
								></summary
							>
							<p>
								The claims this admin carries. Values are parsed as JSON, so
								lists and objects work:
								<code>groups: ["expert", "founder"]</code>.
								<code>user</code>, <code>admin</code> and <code>super</code>
								are ours and get overwritten.
							</p>
							{#each Object.entries(admin.claims) as [k, v], i}
								<div style="display:flex;gap:1em;align-items:center">
									<span
										><code style="width: 10em;display:inline-block">{k}</code
										>:</span
									>
									<input
										class="border"
										bind:value={admin.claims[k]}
										placeholder="value"
									/>
									<button
										class="icon delete"
										on:click={() => {
											delete admin.claims[k];
											admin.claims = admin.claims;
										}}
									>
										<svg fill="currentColor" viewBox="0 0 16 16">
											<path
												d="M2.037 3.225A.703.703 0 0 1 2 3c0-1.105 2.686-2 6-2s6 .895 6 2a.702.702 0 0 1-.037.225l-1.684 10.104A2 2 0 0 1 10.305 15H5.694a2 2 0 0 1-1.973-1.671L2.037 3.225zm9.89-.69C10.966 2.214 9.578 2 8 2c-1.58 0-2.968.215-3.926.534-.477.16-.795.327-.975.466.18.14.498.307.975.466C5.032 3.786 6.42 4 8 4s2.967-.215 3.926-.534c.477-.16.795-.327.975-.466-.18-.14-.498-.307-.975-.466z"
											/>
										</svg>
									</button>
								</div>
							{/each}
							<input
								style="border: 1px dashed grey;margin-top:.5em"
								on:blur={(e) => {
									if (!e.target.value) return;
									if (typeof admin.claims[e.target.value] !== "undefined") return;
									admin.claims[e.target.value] = "";
									admin.claims = admin.claims;
									e.target.value = "";
								}}
								placeholder="key"
							/>
						</details>

						<details>
							<summary
								>Super:
								{#if admin.super}
									<b style="color:var(--tone-ok)">yes</b>
								{:else}
									<b style="color:var(--tone-bad)">no</b>
								{/if}
							</summary>
							<p>
								This <b>{admin.super ? "is" : "isn't"}</b> a super admin.
							</p>
							<p>
								Supers have <b>complete control over everything here</b>,
								including removing others' super status. They can't remove
								their own — there is always at least one.
							</p>
							<button
								style:color={admin.super
									? "var(--tone-bad)"
									: "var(--tone-ok)"}
								on:click={() => (admin.super = !admin.super)}
								>{admin.super ? "Remove super" : "Make super"}</button
							>
							<p class="hint">Takes effect when you Save below.</p>
						</details>
						<details>
							<summary
								>Sites:
								<CodeList list={admin.sites} />
							</summary>
							<p>What sites does this admin have access to?</p>
							<p>
								Example: Admin <code>john</code> might manage site
								<code>balab_losab</code>.
							</p>
							{#each admin.sites as site, i}
								<input
									class="border"
									bind:value={admin.sites[i]}
									on:blur={() => (admin.sites = admin.sites.filter((v) => !!v))}
								/>
							{/each}
							<input
								style="border: 1px dashed grey"
								on:blur={(e) => {
									if (!e.target.value) return;
									admin.sites = [...admin.sites, e.target.value];
									e.target.value = "";
								}}
								placeholder="balab_losab"
							/>
						</details>

						<div style="margin:auto;width:max-content">
							<button class="bad" on:click={reset}>Reset changes</button>
							<button class="good" on:click={() => on_save(admin)}>Save</button>
						</div>
					</details>
				{/each}
			{/if}
			{#if slice?.items.length === 0}
				<div>No admins yet.</div>
			{/if}
		</div>
		<button
			class="new icon"
			style:outline={slice?.items.length === 0
				? "2px dashed #888F"
				: "2px dashed #888A"}
			on:click={on_want_new}
			><svg fill="currentColor" viewBox="0 0 16 16">
				<path
					fill-rule="evenodd"
					d="M8 2a.5.5 0 0 1 .5.5v5h5a.5.5 0 0 1 0 1h-5v5a.5.5 0 0 1-1 0v-5h-5a.5.5 0 0 1 0-1h5v-5A.5.5 0 0 1 8 2Z"
				/>
			</svg></button
		>
	</div>

	{#if show_delete}
		<Confirm action={on_delete_confirm} inverted>
			<h2 style="text-align: center;">
				Delete admin "{selected.user}"?
			</h2>
		</Confirm>
	{/if}
	{#if show_new}
		<Confirm action={on_new_confirm}>
			<h2 style="text-align: center;">New admin</h2>
			<label>
				Username:
				<input bind:value={selected[0]} />
			</label>
			<label>
				Password:
				<input type="password" bind:value={selected[1]} />
			</label>
		</Confirm>
	{/if}
</Gate>

<style>
	.hint {
		font-size: 0.85em;
		opacity: 0.75;
	}
	button.icon {
		width: 2.4em;
		height: 2.4em;
		padding: 0.5em 0.5em;
		background: transparent;
		border-radius: 12px;
		margin: 0;
		/* outline: 2px dashed #8888; */
	}
	button.icon.new {
		width: 2.8em;
		height: 2.8em;
	}
	button.icon.new:hover {
		background: color-mix(in oklch, var(--tone-ok) 45%, transparent);
	}
	button.icon.delete:hover {
		background: color-mix(in oklch, var(--tone-bad) 45%, transparent);
	}
	.container {
		display: flex;
		flex-flow: column;
		gap: 1em;
		align-items: center;
	}
</style>
