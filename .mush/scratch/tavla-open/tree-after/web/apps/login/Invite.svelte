<script>
	import { notifications } from "@stores/notifications";
	import { fetchE, fetchJson } from "@utils/network";

	/** Where to land once we're in, already sanitized by Login.svelte. */
	export let path = "/";

	const params = new URLSearchParams(window.location.search);
	const id = params.get("i");
	const secret = params.get("s");

	let invite;
	let error;
	let user = "";
	let pass = "";
	let again = "";
	let again_el;
	let busy = false;

	// Reactive so editing *either* field revalidates, not just `again`.
	$: again_el?.setCustomValidity(again && again !== pass ? "Doesn't match" : "");

	if (id && secret) {
		fetchE(`/auth/invite`, { query: { i: id, s: secret } })
			.then((v) => v.json())
			.then((v) => {
				invite = v;
				user = v.user || "";
			})
			.catch(
				() =>
					(error =
						"This link doesn't work anymore. It may have been used already, or it expired. Ask for a new one."),
			);
	} else {
		error = "This link is missing its invite. Ask for a new one.";
	}

	function accept() {
		busy = true;
		fetchJson(`/auth/invite`, {
			body: { id, secret, user: user.trim(), pass },
		}).then(
			() => {
				// Same cookie /login writes, so the same landing rule applies.
				// `replace` keeps /invite out of history (see Login.svelte).
				location.replace(path);
			},
			(err) => {
				busy = false;
				notifications.addError(err);
			},
		);
	}
</script>

<div class="fc invite">
	{#if error}
		<h2>Hm.</h2>
		<p>{error}</p>
	{:else if invite}
		{#if invite.kind === "reset"}
			<h2>New password</h2>
			<p>
				Pick one for <code>{invite.user}</code>. Nobody else sees it, not
				even the admin who sent this.
			</p>
		{:else}
			<h2>Welcome{invite.user ? `, ${invite.user}` : ""} 👋</h2>
			<p>Pick a password and you're in. That's the whole thing.</p>
		{/if}

		{#if invite.kind !== "reset" && !invite.user}
			<input
				bind:value={user}
				pattern={process.env.REGEX_USERNAME}
				aria-label="Username"
				autocomplete="username"
				placeholder="Pick a username 🙂"
			/>
			<span class="error-hint">{process.env.REGEX_USERNAME_HUMAN}</span>
		{/if}

		<input
			type="password"
			bind:value={pass}
			pattern={process.env.REGEX_PASSWORD}
			aria-label="Password"
			autocomplete="new-password"
			placeholder="Password 🔑"
		/>
		<span class="error-hint">{process.env.REGEX_PASSWORD_HUMAN}</span>
		<input
			type="password"
			bind:value={again}
			bind:this={again_el}
			aria-label="Password again"
			autocomplete="new-password"
			placeholder="Password again 🔐"
		/>
		<span class="error-hint">Doesn't match</span>

		<button
			type="submit"
			disabled={busy || !pass || pass !== again}
			on:click|preventDefault={accept}
		>
			{invite.kind === "reset" ? "Set password" : "Join"}
		</button>
	{:else}
		<p>Checking the link…</p>
	{/if}
</div>

<style>
	.invite {
		gap: 1em;
	}
	.invite > * {
		margin: 0;
	}
	h2 {
		text-align: center;
	}
</style>
