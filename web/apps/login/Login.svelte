<script>
	import Notifications from "@comps/Notifications.svelte";
	import { notifications } from "/common/stores/notifications";
	import { fetchJson } from "@utils/network";
	import Invite from "./Invite.svelte";
	import { params_of, view_of } from "./view.js";

	// The URL decides the form — `view.js` is the map, and it's tested.
	// Three views, one page: sign in, forgot, or an invite link's own room.
	let view = view_of(location.pathname);
	// `?path=` is the complete redirect target — the referring app passes
	// its own `location.pathname`, prefix and all. Never prepend to it.
	const { path } = params_of(location.search);

	/**
	 * Switch forms without leaving a history entry: login never does (the
	 * back button skips it), and the forgot state is part of the same
	 * page. The query rides along so a reload keeps the landing.
	 */
	function go(href) {
		history.replaceState(null, "", href + location.search);
		view = view_of(href);
	}

	let form;

	function getValues() {
		if (!form) return;
		return Object.fromEntries(new FormData(form).entries());
	}

	function onLogin() {
		fetchJson(`/auth/login`, {
			body: getValues(),
		}).then(() => {
			// `replace` so login leaves no history entry — back goes to
			// wherever the user was before.
			location.replace(path);
		}, notifications.addError);
	}
	function onChange() {
		fetchJson(`/auth/reset`, { body: getValues() }).then(() => {
			go("/login");
			notifications.add("Password changed — sign in with the new one.");
		}, notifications.addError);
	}
</script>

<svelte:window on:popstate={() => (view = view_of(location.pathname))} />

<Notifications />
<form class="container fc" bind:this={form}>
	{#if view === "invite"}
		<!-- An invitee arrives from a link, not from the form — enrollment,
		     or a reset link's new-password-only room. Invite.svelte switches
		     on the kind. -->
		<Invite {path} />
	{:else if view === "forgot"}
		<!-- No self-service reset: the household's recovery path is a
		     person. The admin mints a one-use link (Users → Reset link) and
		     it opens on this page, at /login/invite, asking for a new
		     password only. -->
		<h2>Forgot your password?</h2>
		<p>Ask an admin for a reset link. It opens here — no old password needed.</p>
		<p class="hint">Still know the old one? Change it here.</p>
		<input
			name="user"
			aria-label="Username"
			autocomplete="username"
			placeholder="Username 🙂"
		/>
		<input
			type="password"
			name="old_pass"
			aria-label="Old password"
			autocomplete="current-password"
			placeholder="Old password 🗝️"
		/>
		<input
			type="password"
			name="pass"
			aria-label="New password"
			autocomplete="new-password"
			placeholder="New password 🔑"
		/>
		<button type="submit" on:click|preventDefault={onChange}
			>Change password</button
		>
		<a class="hint" href="/login" on:click|preventDefault={() => go("/login")}
			>← Back</a
		>
	{:else}
		<input
			name="user"
			aria-label="Username"
			autocomplete="username"
			placeholder="Username 🙂"
		/>
		<div class="pass">
			<input
				type="password"
				name="pass"
				aria-label="Password"
				autocomplete="current-password"
				placeholder="Password 🔑"
			/>
			<a
				class="hint"
				href="/login/reset"
				on:click|preventDefault={() => go("/login/reset")}>Forgot?</a
			>
		</div>
		<button type="submit" on:click|preventDefault={onLogin}>Login</button>
	{/if}
</form>

<style>
	/* :global so these also reach Invite.svelte's inputs — scoped rules
	   don't cross into child components. */
	.container :global(input:invalid) {
		background: #f008;
	}
	.hint {
		font-size: 0.85em;
		opacity: 0.75;
		text-align: center;
	}
	.container :global(.error-hint) {
		color: #f00c;
		display: none;
	}
	.container :global(input:invalid + .error-hint) {
		display: initial;
	}
	.container :global(input) {
		width: 100%;
		margin: 0;
	}
	.container {
		max-width: 300px;
		padding: 1em;
		margin: auto;
		gap: 1em;
	}
	.container > * {
		margin: 0;
	}
	.container > button {
		margin-top: 1em;
	}
	h2 {
		text-align: center;
	}
	/* The password field and its quiet way out, on one line. */
	.pass {
		display: flex;
		align-items: center;
		gap: 0.75em;
	}
	.pass input {
		min-width: 0;
		flex: 1;
	}
	.pass a {
		white-space: nowrap;
	}
</style>
