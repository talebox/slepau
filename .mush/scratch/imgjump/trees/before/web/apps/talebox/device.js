/**
 * **What the browser can honestly say about the machine reading the page.**
 *
 * `Run.svelte` shows one band per visitor, and a browser has one glance to
 * make the guess with: the user-agent string. (`app_info` is the app's own
 * answer and this page runs in a browser, not the shell.) Android, macOS and
 * Windows names are reliable enough to act on; a Linux browser cannot tell
 * Arch from Fedora, so the desktop band is offered as an Arch Linux package
 * with the guess said out loud (`guess_says`). iOS is out of scope, so an
 * iPhone or an iPad reads as its own kind — named once and offered nothing,
 * rather than folded into "other" and promised a build "yet".
 *
 * A page that only *shows* the bands it can justify is the point: the old
 * page rendered every artifact to every visitor, which meant a phone was
 * offered a server binary and a Fedora visitor was told to run `pacman`.
 *
 * Kind is one of `android`, `ios`, `linux`, `macos`, `windows`, `other`.
 */

const IOS = /iphone|ipad|ipod/i;

/** "android" | "ios" | "linux" | "macos" | "windows" | "other". */
export function device_kind(ua = "") {
	const s = String(ua ?? "");
	if (!s) return "other";
	if (/android/i.test(s)) return "android";
	// iOS before macOS: an iPad's user agent says "like Mac OS X".
	if (IOS.test(s)) return "ios";
	if (/windows/i.test(s)) return "windows";
	if (/mac os x|macintosh/i.test(s)) return "macos";
	// ChromeOS is Linux-based but is not an Arch desktop.
	if (/linux/i.test(s) && !/cros/i.test(s)) return "linux";
	return "other";
}

/** Which machine a released desktop target is built for. */
export function target_os(target = "") {
	const t = String(target ?? "");
	if (t.includes("android")) return "other";
	if (t.includes("linux")) return "linux";
	if (t.includes("darwin") || t.includes("apple")) return "macos";
	if (t.includes("windows")) return "windows";
	return "other";
}

/** The artifact this device should take from the head, if the head carries one. */
export function app_for(artifacts = [], kind = "other") {
	const list = artifacts ?? [];
	if (kind === "android") return list.find((a) => a.kind === "apk");
	return list.find((a) => a.kind === "desktop" && target_os(a.target) === kind);
}

const OS_WORDS = {
	linux: "Arch Linux",
	macos: "macOS",
	windows: "Windows",
};

/** The app builds the head carries, in the words the page says them. */
export function ships_says(artifacts = []) {
	const words = [];
	const add = (w) => {
		if (w && !words.includes(w)) words.push(w);
	};
	for (const a of artifacts ?? []) {
		if (a.kind === "apk") add("Android");
		else if (a.kind === "desktop") add(OS_WORDS[target_os(a.target)]);
	}
	return words;
}

/**
 * The tail of "this family ships … builds" — "Android and Arch Linux", or
 * "nothing at all" when the head carries no app. Saying what *is* shipped is
 * the whole sentence an unmatched device needs.
 */
export function ships_clause(artifacts = []) {
	const words = ships_says(artifacts);
	if (!words.length) return "no app builds at all";
	if (words.length === 1) return `${words[0]} builds`;
	return `${words.slice(0, -1).join(", ")} and ${words[words.length - 1]} builds`;
}

/**
 * The caveat a guess earns. Every band is a guess — a browser has only the
 * user-agent string — and the Linux one carries the extra warning because a
 * Linux browser cannot name its distribution and the desktop artifact is an
 * Arch package.
 */
export const guess_says = (kind) => {
	switch (kind) {
		case "linux":
			return "Guessed from your browser: Arch Linux. On another Linux, this package won't install.";
		case "android":
			return "Guessed from your browser: Android.";
		case "macos":
			return "Guessed from your browser: macOS.";
		case "windows":
			return "Guessed from your browser: Windows.";
		default:
			return "";
	}
};
