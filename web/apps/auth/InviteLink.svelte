<script>
	import qrcode from "qrcode-generator";
	import { notifications } from "@stores/notifications";
	import { second_to_pretty } from "@utils/utils";
	import { node_origin } from "@utils/origin";

	/** `{id, secret, user, kind, expires}`, straight from the mint. */
	export let invite;

	// Inside the app the page's own host is the webview's (`tauri.localhost`)
	// — a QR minted on it reaches nobody — so the node's door is the default
	// there. In a browser they are the same thing.
	const node = node_origin() ? new URL(node_origin()) : null;

	// The box may answer on a name that isn't the one this admin typed
	// into their own address bar, so the host stays editable.
	let host = node?.host ?? location.host;

	// The node's own scheme while the host is still the node's; the page's
	// while it's still the page's (and actually http(s), not the webview's);
	// anything typed by hand gets https — a door someone else can reach is
	// behind it.
	$: protocol =
		node && host === node.host
			? node.protocol
			: !node &&
				  host === location.host &&
				  ["http:", "https:"].includes(location.protocol)
				? location.protocol
				: "https:";

	$: url =
		`${protocol}//${host}/login/invite` +
		`?i=${encodeURIComponent(invite.id)}&s=${encodeURIComponent(invite.secret)}`;
	$: qr = qr_svg(url);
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
		navigator.clipboard.writeText(url).then(
			() => notifications.add("Link copied."),
			() => notifications.addError("Couldn't copy, select it by hand."),
		);
	}
</script>

<div class="invite-link fc">
	<p>
		<b
			>{invite.kind === "reset"
				? "Password reset link"
				: "Enrollment link"}</b
		>
		{#if invite.user}for <code>{invite.user}</code>{/if}, good once and for
		{left}.
	</p>
	<p class="hint">
		This is the only time the secret is readable — auth keeps a hash of
		it, nothing else. Lose it and mint another.
	</p>

	<div class="qr">{@html qr}</div>

	<label>
		Host:
		<input class="border" bind:value={host} />
	</label>

	<textarea class="url" readonly rows="3" value={url} />
	<button class="good" on:click={copy}>Copy link</button>
</div>

<style>
	.invite-link {
		gap: 0.6em;
		align-items: stretch;
		max-width: 24em;
		margin: auto;
	}
	.invite-link p {
		margin: 0;
		text-align: center;
	}
	.hint {
		font-size: 0.85em;
		opacity: 0.75;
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
	.url {
		width: 100%;
		font-family: monospace;
		font-size: 0.8em;
		word-break: break-all;
		resize: vertical;
	}
</style>
