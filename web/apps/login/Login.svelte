<script>
	import { Router, Route, Link, navigate } from "routing";
	import * as s from "./Login.module.scss";
	import Notifications from "@comps/Notifications.svelte";
	import { notifications } from "/common/stores/notifications";
	import { fetchJson } from "@utils/network";
	import cnfc from "@utils/classname";
	import Invite from "./Invite.svelte";
	const c = cnfc(s);
	const path = new URLSearchParams(window.location.search).get(
		"path",
	);
	// An invitee arrives here from a link, not from a nav tab — the
	// login/register/reset tabs would only be noise for them.
	const is_invite = window.location.pathname.replace(/\/$/, "").endsWith("/invite");

	/** Only allow internal paths — no protocol, no `//` */
	function safe_path(p) {
		if (!p || !p.startsWith("/") || p.startsWith("//")) return "/";
		return p;
	}

	let form;

	function getValues() {
		if (!form) return;
		let data = Object.fromEntries(new FormData(form).entries());
		// console.log(data);
		return data;
	}

	function onLogin() {
		fetchJson(`/auth/login`, {
			body: getValues(),
		}).then(() => {
			// `?path=` is the complete redirect target — the referring app
			// passes its own `location.pathname`, prefix and all. Never
			// prepend anything to it.
			// `replace` so login leaves no history entry — back button
			// skips it and goes to wherever the user was before.
			location.replace(safe_path(path));
		}, notifications.addError);
	}
	function onReset() {
		fetchJson(`/auth/reset`, { body: getValues() }).then(() => {
			navigate("/login");
			notifications.add("Password changed — sign in with the new one.");
		}, notifications.addError);
	}

	const linkProps = ({ isCurrent }) => ({
		class: c("a", isCurrent && "current"),
	});
</script>

<Notifications />
<Router basepath="/login">
	<form class="container fc" bind:this={form}>
		{#if !is_invite}
			<nav class="frw grow-c" style="margin-block: 20px;">
				<Link to="./" replace getProps={linkProps}>Login</Link>
				<Link to="reset" replace getProps={linkProps}>Reset</Link>
			</nav>
		{/if}
		<Route path="invite">
			<Invite path={safe_path(path)} />
		</Route>
		<Route>
			<input name="user" placeholder="Username 🙂" />
			<input type="password" name="pass" placeholder="Password 🔑" />
			<button type="submit" on:click|preventDefault={onLogin}
				>Login</button
			>
			<!-- No self-service reset: the household's recovery path is a
			     person. Becoming a member is an invite link too — there is no
			     Register tab. -->
			<p class="hint">
				Forgot your password? Ask your admin for a reset link.
			</p>
		</Route>
		<Route path="reset">
			<input name="user" placeholder="Username 🙂" />
			<input
				type="password"
				name="old_pass"
				placeholder="Old Password 🗝️"
			/>
			<input type="password" name="pass" placeholder="New Password 🔑" />
			<button type="submit" on:click|preventDefault={onReset}
				>Reset Password</button
			>
			<p class="hint">
				Forgot the old one? Ask your admin for a reset link.
			</p>
		</Route>
	</form>
</Router>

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
</style>
