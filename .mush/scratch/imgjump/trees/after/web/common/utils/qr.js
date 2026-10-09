/**
 * **The one square**: a QR, as a scalable SVG, for whatever string a screen
 * hands a camera.
 *
 * `qrcode-generator` is the dependency the auth invites already draw with
 * (`InviteLink.svelte`, `NodeInviteLink.svelte`); this module is that idiom
 * lifted into one place, so the pair strip draws with the same hand instead
 * of a third copy. Error-correction level "M" and `typeNumber` 0 (the
 * encoder picks the smallest code the payload fits) are the invite squares'
 * own settings, kept here so a code looks the same wherever it is drawn.
 *
 * The payload is not returned: the SVG is a picture of exactly the bytes
 * `addData` was given, and two different payloads never make the same
 * picture — which is what lets a test pin what a square encodes by comparing
 * it with a square drawn from the expected string.
 */
import qrcode from "qrcode-generator";

/** The square for `text`, as a scalable SVG string. */
export function qr_svg(text) {
	const q = qrcode(0, "M");
	q.addData(text);
	q.make();
	return q.createSvgTag({ scalable: true, margin: 1 });
}
