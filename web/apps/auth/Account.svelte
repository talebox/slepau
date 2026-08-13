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
	 * logged-in member may open.
	 *
	 * What used to be chunk's `Settings.svelte` broke into three fates
	 * (docs/ui/plan.md, "Cross-cutting chores"): photo + birthday moved here
	 * (auth-owned); the device-local view knobs (zoom, preview, details) stayed
	 * in chunk's `local_settings$`, toggled in-situ; experimental_features,
	 * lojban and the location setting were removed.
	 */
	 import { user_claims } from "@stores/user";
	import { notifications } from "/common/stores/notifications";
	import { fetchE, fetchJson } from "@utils/network";
	import UserImg from "@comps/UserImg.svelte";
	import { parseDate } from "chrono-node";
	import { at } from "./base";
	import { navigate } from "routing";

	let photoInput;
	let birthday = user_claims.birthday ?? "";

	$: birthday, user_claims; // keep reactive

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

<a class="back" href={at("/")}>← Back to the panel</a>

<div class="page">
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
</div>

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
	.back {
		display: inline-block;
		margin: 0.5em 1em;
		font-size: 0.9em;
		opacity: 0.8;
	}
</style>
