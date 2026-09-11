<script>
	import qrcode from "qrcode-generator";
	import { notifications } from "@stores/notifications";
	import { second_to_pretty } from "@utils/utils";
	import { share_origin } from "@utils/origin";

	/** `{id, secret, grant, expires, root, node, addrs, epoch}` from the mint. */
	export let invite;

	// The doc's own address for this box, when first boot recorded one;
	// the door the admin is standing at otherwise. The box may answer on a
	// name that isn't the one this admin typed into their own address bar,
	// so it stays editable — and it goes in the invite, not in a follow-up
	// message. `share_origin`, not `location.origin`: in the app the page's
	// origin is the webview's, and it must not leak into the invite JSON.
	let addr = invite.addrs?.[0] || share_origin();

	// One line, three fields: who to trust, the secret, and where to call
	// first. The id, the tier and the household are this screen's business —
	// the joining box learns its grant from the signed record — so they are
	// shown here and never written into the paste line (W5).
	$: text = JSON.stringify({
		root: invite.root,
		secret: invite.secret,
		at: addr,
	});
	$: qr = qr_svg(text);
	$: left = second_to_pretty(
		Math.max(invite.expires - Date.now() / 1000, 0),
	);

	function qr_svg(v) {
		const q = qrcode(0, "M");
		q.addData(v);
		q.make();
		return q.createSvgTag({ scalable: true, margin: 1 });
	}
	function copy() {
		navigator.clipboard.writeText(text).then(
			() => notifications.add("Invite copied."),
			() => notifications.addError("Couldn't copy, select it by hand."),
		);
	}
</script>

<div class="node-invite fc">
	<p>
		<b>Node invite</b> — good once, for {left}, as a
		<b>{invite.grant.tier}</b> in household
		<code>{invite.grant.household}</code>.
	</p>
	<p class="hint">
		You'll only see the secret once. Paste it into the new box's join
		screen, or point its camera at the square — then come back here to
		approve it.
	</p>

	<div class="qr">{@html qr}</div>

	<label>
		Address the new box should call:
		<input class="border" bind:value={addr} />
	</label>
	{#if !invite.addrs?.length}
		<p class="hint warn-text">
			This box has no address yet — the wire can't form until one is
			signed in.
		</p>
	{/if}

	<p class="hint">
		Below is the family's fingerprint — the new box will trust nothing
		that isn't signed by it. Reading the invite out over the phone? Read
		that part too.
	</p>
	<code class="fingerprint">{invite.root}</code>

	<textarea class="paste" readonly rows="4" value={text} />
	<button class="good" on:click={copy}>Copy invite</button>
</div>

<style>
	.node-invite {
		gap: 0.6em;
		align-items: stretch;
		max-width: 26em;
		margin: auto;
	}
	.node-invite p {
		margin: 0;
		text-align: center;
	}
	.hint {
		font-size: 0.85em;
		opacity: 0.75;
	}
	.fingerprint {
		word-break: break-all;
		font-size: 0.75em;
		text-align: center;
	}
	.qr {
		background: #fff;
		padding: 0.6em;
		border-radius: 8px;
		width: 14em;
		margin: auto;
	}
	.qr :global(svg) {
		display: block;
		width: 100%;
		height: auto;
	}
	.paste {
		width: 100%;
		font-family: monospace;
		font-size: 0.8em;
		word-break: break-all;
		resize: vertical;
	}
</style>
