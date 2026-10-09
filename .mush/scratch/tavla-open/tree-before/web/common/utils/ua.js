/**
 * A `User-Agent` string, read the way a person would say it: "Firefox on
 * Linux", "Safari on iPhone". auth records the raw string on every session
 * (`Session.device`); screens that list sessions run it through here so
 * nobody has to recognize themselves in `Mozilla/5.0 (X11; …`.
 *
 * Deliberately tiny — a handful of substring checks, not a UA parser.
 * Order matters twice over: Chrome carries `Safari/` too (so Safari goes
 * last), and every Chrome fork carries `Chrome/` (so the forks go first).
 */

const BROWSERS = [
	["Firefox/", "Firefox"],
	["Edg/", "Edge"],
	["OPR/", "Opera"],
	["SamsungBrowser/", "Samsung Internet"],
	["Chrome/", "Chrome"],
	["Safari/", "Safari"],
];
const SYSTEMS = [
	["Android", "Android"],
	["iPhone", "iPhone"],
	["iPad", "iPad"],
	["Mac OS X", "macOS"],
	["Windows", "Windows"],
	["CrOS", "ChromeOS"],
	["Linux", "Linux"],
];

/** "Mozilla/5.0 (X11; Linux…) … Firefox/133.0" -> "Firefox on Linux"; "" -> "" */
export function ua_pretty(ua) {
	if (!ua) return "";
	const browser = BROWSERS.find(([k]) => ua.includes(k))?.[1];
	const os = SYSTEMS.find(([k]) => ua.includes(k))?.[1];
	if (browser && os) return `${browser} on ${os}`;
	// One name is still better than the raw string; none at all (a pocket
	// refresh records the device's proquint) reads as itself.
	return browser || os || ua.split(" ")[0] || "";
}
