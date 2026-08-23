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
	// load. The promise is the moment it has an answer.
	let birthday = user_claims.birthday ?? "";
	user_promise.then(({ claims }) => (birthday = claims.birthday ?? birthday));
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
		<h1>Your account</h1>

		<section class="fc facs">
			<h2>Profile photo</h2>
			<div class="photo-row">
				<UserImg size={96} />
				<input
					bind:this={photoInput}
					on:change={photoUpload}
					type="file"
					accept="image/*"
					style="display:none;"
				/>
				<button on:click={() => photoInput?.click()}>Change photo</button>
			</div>
		</section>

		<section class="fc facs">
			<h2>Birthdate</h2>
			<p class="hint">
				Used by the clock. Natural language works:
				<code>june 20th of 1995</code>, <code>6/20/1995</code>.
			</p>
			<input
				class="fw border"
				placeholder="june 20th of 1995 at 2am"
				bind:value={birthday}
			/>
			<p class="parsed">Parsed: {parseDate(birthday) ?? "—"}</p>
			<button on:click={saveBirthday}>Save birthdate</button>
		</section>

		<!-- Your own front desk. Silent when the box won't answer — the strip
		     isn't there, and nothing anywhere says "sign in to see more". -->
		{#if mine}
			<section class="fc facs">
				<h2>Your sessions</h2>
				<p class="hint">
					Sign-ins that would still work. Not a device list: a browser
					that threw its cookie away still shows here until the sign-in
					runs out on its own.
				</p>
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
				{#if mine.revoked_at}
					<p class="hint">
						You signed out everywhere
						<PassedSince epoch_seconds={mine.revoked_at} /> ago.
					</p>
				{/if}
				<button class="bad" on:click={() => (signing_out = true)}>
					Sign out everywhere
				</button>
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
		gap: 1.5em;
		align-items: center;
		padding: 1em;
	}
	section {
		gap: 0.6em;
		width: min(30em, 100%);
	}
	.photo-row {
		display: flex;
		align-items: center;
		gap: 1em;
	}
	.hint {
		font-size: 0.85em;
		color: var(--text-muted);
		text-align: center;
		margin: 0;
	}
	.parsed {
		font-size: 0.85em;
		opacity: 0.6;
		margin: 0;
	}
	.session {
		display: flex;
		gap: 1em;
		align-items: center;
		flex-wrap: wrap;
		justify-content: center;
		font-size: 0.9em;
	}
</style>
