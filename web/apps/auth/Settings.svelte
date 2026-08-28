<script>
	/**
	 * The box settings — what the old per-site settings became when sites
	 * left (docs/auth_roles.md, Decision 1): how long a sign-in lasts, and
	 * the household's default claims, layered under each member's own at
	 * login.
	 */
	import { actions, LOGIN_AGES, refusal } from "./store";
	import Duration from "./Duration.svelte";
	import { second_to_pretty } from "@utils/utils";
	import { notifications } from "/common/stores/notifications";

	let settings;

	function refresh() {
		return actions
			.get_settings()
			.then((v) => v.json())
			.then((v) => (settings = v))
			.catch((e) => notifications.addError(refusal(e)));
	}
	function save() {
		actions
			.set_settings(settings)
			.then(refresh)
			.then(() => notifications.add("Saved."))
			.catch((e) => notifications.addError(refusal(e)));
	}
	function reset() {
		refresh().then(() => notifications.add("Changes reset."));
	}

	refresh();
</script>

<!-- Starts past the gear's corner — the notch discipline, docs/ui/chrome.md. -->
<h1 class="notch-clear">Settings</h1>
<div class="container">
	{#if settings}
		<details class="slice" open>
			<summary
				>Sign-ins last: <code>{second_to_pretty(settings.max_age)}</code
				></summary
			>
			<p>How long a sign-in lasts before the browser forgets it.</p>
			<Duration bind:value={settings.max_age} presets={LOGIN_AGES} custom />
			<p class="hint">
				The box takes seconds, or a shorthand like <code>12d</code>.
			</p>
		</details>

		<details class="slice">
			<summary>
				Household claims: <code
					>{Object.entries(settings.claims).length}</code
				>
			</summary>
			<p>
				Claims everyone gets on login — a member's own claims override
				them.
			</p>
			<p>
				Values are parsed as JSON, so lists and objects work:
				<code>groups: ["expert", "founder"]</code>.
				<code>user</code>, <code>admin</code> and <code>super</code> are
				ours and get overwritten.
			</p>
			{#each Object.entries(settings.claims) as [k, v], i}
				<div style="display:flex;gap:1em;align-items:center">
					<span
						><code style="width: 10em;display:inline-block">{k}</code
						>:</span
					>
					<input
						class="border"
						bind:value={settings.claims[k]}
						placeholder="value"
					/>
					<button
						class="icon delete"
						on:click={() => {
							delete settings.claims[k];
							settings.claims = settings.claims;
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
					if (typeof settings.claims[e.target.value] !== "undefined")
						return;
					settings.claims[e.target.value] = "";
					settings.claims = settings.claims;
					e.target.value = "";
				}}
				placeholder="key"
			/>
		</details>

		<div style="margin:auto;width:max-content">
			<button class="bad" on:click={reset}>Reset changes</button>
			<button class="good" on:click={save}>Save</button>
		</div>
	{/if}
</div>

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
	}
	button.icon.delete:hover {
		background: color-mix(in oklch, var(--tone-bad) 45%, transparent);
	}
	.container {
		display: flex;
		flex-flow: column;
		gap: 1em;
	}
</style>
