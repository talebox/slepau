<script>
	/**
	 * Your account — the self-service door every member reaches from the
	 * identity card's "Settings", regardless of which island they're in.
	 *
	 * What lives here is who you are to the *system*, not to any one island:
	 * your profile photo and your birthdate. Both are auth-owned claims (they
	 * ride the token, so they follow you across devices), and both are PATCHed
	 * through `/auth/user` via the `ClaimPatch` whitelist.
	 *
	 * Not behind the admin gate: this is yours, not the panel's. The panel
	 * (`AdminPanel.svelte`) is the admin-only sibling; this is the one every
	 * logged-in member may open — **and only a member**, which it now says for
	 * itself. Deliberately open to everyone with a session, accidentally open
	 * to ghosts, until `Gate` (docs/ui/auth.md, the access matrix).
	 *
	 * It is also the non-admin's front desk. Until now only an admin could see
	 * or refuse a member's outstanding tokens, which left everybody else with
	 * no answer at all to "my phone is gone" — so **your sessions** and one
	 * *Sign out everywhere* live here, self-scoped: no name in the request, so
	 * it can only ever be about you.
	 *
	 * What used to be chunk's `Settings.svelte` broke into three fates
	 * (docs/ui/plan.md, "Cross-cutting chores"): photo + birthday moved here
	 * (auth-owned); the device-local view knobs (zoom, preview, details) stayed
	 * in chunk's `local_settings$`, toggled in-situ; experimental_features,
	 * lojban and the location setting were removed.
	 */
	import { user_claims, user_promise, user_assert_logged_in } from "@stores/user";
	import { notifications } from "/common/stores/notifications";
	import { fetchE, fetchJson } from "@utils/network";
	import Confirm from "@comps/Confirm.svelte";
	import Gate from "@comps/Gate.svelte";
	import PassedSince from "@comps/PassedSince.svelte";
	import UserImg from "@comps/UserImg.svelte";
	import { login, second_to_pretty } from "@utils/utils";
	import { actions, refusal } from "./store";
	import { parseDate } from "chrono-node";

	let photoInput;
	// `user_claims` is filled in by the `/auth/user` fetch, which lands *after*
	// this script runs — reading the object here catches it empty on a fresh
	// load. The promise is the moment it has an answer, and reassigning is
	// what Svelte can see.
	let claims = user_claims;
	let birthday = user_claims.birthday ?? "";
	user_promise.then((v) => {
		claims = { ...v.claims };
		birthday = claims.birthday ?? birthday;
	});
	/** Your own outstanding tokens, and when you last refused them all. */
	let mine;
	let signing_out;

	function sessions() {
		actions
			.get_sessions()
			.then((v) => v.json())
			.then((v) => (mine = v))
			// Quiet: a member who can't read this can still change their photo,
			// and a red banner about a strip that isn't there teaches nothing.
			.catch(() => (mine = undefined));
	}

	function sign_out_everywhere(yes) {
		signing_out = false;
		if (!yes) return;
		actions
			.revoke_self()
			.then(() => {
				notifications.add("Signed out everywhere. Sign in again to come back.");
				// The cookie in this browser is one of the ones just refused, so
				// there is nothing left to render here. Go to the threshold.
				login();
			})
			.catch((e) => notifications.addError(refusal(e)));
	}

	sessions();

	function photoUpload() {
		if (!photoInput.files.length) return;
		const file = photoInput.files[0];
		fetchE("/media/media", { method: "POST", body: file })
			.then((r) => r.json())
			.then((media) =>
				fetchJson("/auth/user", {
					method: "PATCH",
					body: { photo: media.id },
				})
			)
			.then(() => notifications.add("Profile photo updated — visible on re-login."));
	}

	function saveBirthday() {
		fetchJson("/auth/user", {
			method: "PATCH",
			body: { birthday },
		}).then(() =>
			notifications.add("Birthdate saved — visible on re-login.")
		);
	}
</script>

<Gate assert={user_assert_logged_in} what="This is a member's room.">
	<div class="page">
		<!-- No `.notch-clear` here: this page centers its heading in a column
		     narrower than the gear will ever reach, and a left margin on a
		     centered flex item only half-moves it (docs/ui/chrome.md). -->
		<h1>Yourself</h1>

		<!-- Same strips as the home island (Home.svelte's `.strip`): each
		     concern gets its own panel and its own air, and every value+action
		     pair is one left/right row — the sessions' rhythm, everywhere. -->
		<section class="strip fc">
			<div class="photo-row">
				<!-- The photo is the control. No photo says so by itself: the mark's
				     dashed rim (UserImg) and a small + — no caption. -->
				<button
					class="photo-btn"
					on:click={() => photoInput?.click()}
					title={claims.photo ? "Change photo" : "Add a photo"}
				>
					<UserImg size={96} />
					{#if !claims.photo}<span class="add">+</span>{/if}
				</button>
				<div class="who">
					<code class="name">{claims.user}</code>
					{#if claims.admin}<span class="tag">admin</span>{/if}
					<input
						bind:this={photoInput}
						on:change={photoUpload}
						type="file"
						accept="image/*"
						style="display:none;"
					/>
					<button on:click={() => photoInput?.click()}>Change photo</button>
				</div>
			</div>
		</section>

		<section class="strip fc">
			<h2>Your birthtime</h2>
			<!-- The placeholder shows the format, the Parsed row answers live —
			     the caption only says why it's here. -->
			<p class="hint">If you wannna set it</p>
			<input
				class="fw border"
				placeholder="june 20th of 1995 at 2am"
				bind:value={birthday}
			/>
			<div class="row">
				{#if !!parseDate(birthday)}
				<span class="parsed">Parsed: {parseDate(birthday)}</span>
				{/if}
				<button on:click={saveBirthday}>Save birthtime</button>
			</div>
		</section>

		<!-- Your own front desk. Silent when the box won't answer — the strip
		     isn't there, and nothing anywhere says "sign in to see more". -->
		{#if mine}
			<section class="strip fc">
				<h2>Your sessions</h2>
				<p
					class="hint"
					title="Not a device list: a signed-out browser still shows until its sign-in runs out on its own."
				>
					Sign-ins that would still work.
				</p>
				<div class="sessions">
					{#each mine.sessions as session}
						<div class="session">
							<code>{session.ip}</code>
							<span>
								<PassedSince epoch_seconds={session.at} /> ago, runs out in
								{second_to_pretty(
									Math.max(session.exp - Date.now() / 1000, 0),
								)}
							</span>
						</div>
					{:else}
						<div class="hint">Only this one.</div>
					{/each}
				</div>
				<div class="row">
					<span class="parsed">
						{#if mine.revoked_at}
							You signed out everywhere
							<PassedSince epoch_seconds={mine.revoked_at} /> ago.
						{/if}
					</span>
					<button class="bad" on:click={() => (signing_out = true)}>
						Sign out everywhere
					</button>
				</div>
			</section>
		{/if}
	</div>
</Gate>

{#if signing_out}
	<Confirm action={sign_out_everywhere} inverted>
		<h2 style="text-align:center">Sign out everywhere?</h2>
		<p style="max-width:24em">
			Every device signed in as you stops working — <b>this one included</b>.
			Sign in again on the ones you keep; your phones enrol themselves the
			moment you do.
		</p>
		<p style="max-width:24em" class="hint">
			This is the button for the phone you left on a train. Signing out
			here only drops the cookie in this browser.
		</p>
	</Confirm>
{/if}

<style>
	.page {
		display: flex;
		flex-direction: column;
		gap: 1em;
		align-items: center;
		padding: 1em 1em 2em;
	}
	h1 {
		margin: 0.3em 0;
	}
	/* The home island's strip, worn by a form: one panel per concern. */
	section {
		gap: 0.8em;
		width: min(30em, 100%);
		box-sizing: border-box;
		background: var(--background);
		border: 1px solid var(--border);
		border-radius: 8px;
		padding: 1em 1.2em 1.2em;
	}
	section h2 {
		margin: 0;
		font-size: 1.1em;
	}
	/* Value left, action right — the sessions' rhythm, for every pair. */
	.row {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 0.5em 1em;
		flex-wrap: wrap;
	}
	.row button,
	.who button,
	section input {
		/* water.css hands forms 6px right/bottom margins; the rows and the
		   strip's own gap do the spacing here. */
		margin: 0;
	}
	.photo-row {
		display: flex;
		align-items: center;
		gap: 1.2em;
	}
	.photo-btn {
		position: relative;
		display: flex;
		background: none;
		border: none;
		padding: 0;
		margin: 0;
		cursor: pointer;
		border-radius: 999px;
		font: inherit;
	}
	.photo-btn .add {
		position: absolute;
		right: -0.15em;
		bottom: -0.15em;
		width: 1.7em;
		height: 1.7em;
		display: flex;
		align-items: center;
		justify-content: center;
		border-radius: 999px;
		background: var(--button-base);
		border: 1px solid var(--border);
		color: var(--text-main);
		line-height: 1;
	}
	.photo-btn:hover .add {
		background: var(--button-hover);
	}
	.who {
		display: flex;
		flex-direction: column;
		align-items: flex-start;
		gap: 0.4em;
	}
	.name {
		font-size: 1.05em;
		/* Undress water.css's <code> chip so the name, tag and button share
		   a left edge (same move as Identity.svelte). */
		padding: 0;
		background: none;
	}
	.tag {
		font-size: 0.75em;
		color: var(--text-muted);
	}
	.hint {
		font-size: 0.85em;
		color: var(--text-muted);
		margin: 0;
	}
	.parsed {
		font-size: 0.85em;
		opacity: 0.6;
		margin: 0;
	}
	.sessions {
		display: flex;
		flex-direction: column;
	}
	.session {
		display: flex;
		gap: 0.3em 1em;
		align-items: baseline;
		flex-wrap: wrap;
		justify-content: space-between;
		font-size: 0.9em;
		padding: 0.3em 0;
	}
	.session + .session {
		border-top: 1px solid var(--border);
	}
	.session span {
		color: var(--text-muted);
	}
</style>
