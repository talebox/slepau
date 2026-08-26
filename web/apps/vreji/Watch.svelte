<script>
	/**
	 * The second line: *did anything happen that shouldn't have?*
	 *
	 * Three canned lenses over the same endpoints everything else uses —
	 * derived, never configured (no alert rules, no thresholds UI): failures
	 * (`%_error` by key and by ip), new faces (ips whose `first_time` falls
	 * inside the window), ceremonies (where custody changes hands).
	 *
	 * Quiet is exactly one line. A line that needs a human links out to the
	 * room with the lever — the button never lives here.
	 */
	import { app_href } from "@stores/registry";
	import Chip from "./Chip.svelte";
	import { room$, day_pretty } from "./store";

	$: w = $room$.data?.watch;

	// The failures line already names its sources and tags the never-seen
	// ones — the first-seen line repeating those ips would be the watchman
	// saying one fact twice. It keeps only the faces no other line spoke.
	$: named = new Set(
		w && w.failures.length === 1
			? w.failure_ips.slice(0, 2).map(([ip]) => ip)
			: [],
	);
	$: fresh = w ? w.new_faces.filter(([ip]) => !named.has(ip)) : [];

	// Two sources, each tagged "(never seen before)", is the same three words
	// twice in one breath. When every source it names is new, the line says
	// so once, at the end, where it covers all of them.
	$: sources = w ? w.failure_ips.slice(0, 2) : [];
	$: all_new =
		sources.length > 0 && sources.every(([ip]) => w.face_set.has(ip));

	/** A ceremony as {who, verb, subject?} so the names can be chips. */
	const parts = (r) => {
		const who = r.user;
		switch (r.key) {
			case "auth_register":
				return { who, verb: "signed up" };
			case "auth_invite_new":
				return { who, verb: "made an invite" };
			case "auth_invite_del":
				return { who, verb: "withdrew an invite" };
			case "auth_invite_redeem":
				return { who, verb: "redeemed an invite" };
			case "auth_revoke":
				return { who, verb: "revoked", subject: r.subject };
			case "auth_revoke_self":
				return { who, verb: "signed out everywhere" };
			case "auth_device_new":
				return { who, verb: "added a device" };
			case "auth_fed_invite":
				return { who, verb: "invited a box" };
			case "auth_fed_invite_del":
				return { who, verb: "withdrew a box invite" };
			case "auth_fed_join":
				return { who, verb: "asked a box to join" };
			case "auth_fed_approve":
				return { who, verb: "approved a box" };
			case "auth_fed_decline":
				return { who, verb: "turned a box away" };
			case "auth_fed_flip":
				return { who, verb: "moved a pen" };
			case "auth_fed_handover":
				return { who, verb: "handed a pen over" };
			case "auth_fed_pin":
				return { who, verb: "changed a box's pins" };
			default:
				// A custody key this map doesn't know yet still reads as words.
				return { who, verb: r.key.replace(/^auth_/, "").replaceAll("_", " ") };
		}
	};
</script>

{#if w}
	{#if w.quiet}
		<p class="line quiet">Nothing unusual {w.noun}.</p>
	{:else}
		{#each w.failures as [key, g, phrase] (key)}
			<p class="line watch">
				<span class="warn-mark" aria-hidden="true">⚠</span>
				{g.count}
				<Chip kind="key" value={key}>{phrase}</Chip>
				<!-- The sources are one list for every error key together, so they
				     only attach when there is exactly one kind to belong to. -->
				{#if w.failures.length === 1 && sources.length}
					from
					{#each sources as [ip], j (ip)}{#if j},
						{/if}<Chip kind="ip" value={ip} />{#if !all_new && w.face_set.has(ip)}{" "}<span
								class="muted">(never seen before)</span
							>{/if}{/each}{#if all_new}{" "}<span class="muted"
							>(never seen before)</span
						>{/if}{#if w.failure_ips.length > 2}
						<span class="muted">and {w.failure_ips.length - 2} more</span>
					{/if}
				{/if}
			</p>
		{/each}

		{#if fresh.length}
			<p class="line watch">
				first seen {w.noun}:
				{#each fresh.slice(0, 5) as [ip], j (ip)}{#if j}, {/if}<Chip
						kind="ip"
						value={ip}
					/>{/each}{#if fresh.length > 5}
					<span class="muted">and {fresh.length - 5} more</span>
				{/if}
			</p>
		{/if}

		{#each w.ceremonies as r, i (r.key + r.time + (r.user ?? ""))}
			{@const p = parts(r)}
			<p class="line watch">
				{#if p.who}<Chip kind="user" value={p.who} />{:else}Someone{/if}
				{p.verb}
				{#if p.subject}<Chip kind="user" value={p.subject} />{/if}
				<span class="muted">· {day_pretty(r.time)}</span>
				<!-- A watchman line may link to the room with the lever; the
				     button never lives here — and two words don't get their own
				     line, they ride the last one. -->
				{#if i === w.ceremonies.length - 1}
					<a class="lever" href={app_href("auth", "/app")}>front desk →</a>
				{/if}
			</p>
		{/each}
	{/if}
{/if}
