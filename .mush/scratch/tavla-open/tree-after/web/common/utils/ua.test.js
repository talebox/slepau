import { test } from "node:test";
import assert from "node:assert/strict";
import { ua_pretty } from "./ua.js";

test("the big four read as a person would say them", () => {
	assert.equal(
		ua_pretty(
			"Mozilla/5.0 (X11; Linux x86_64; rv:133.0) Gecko/20100101 Firefox/133.0",
		),
		"Firefox on Linux",
	);
	assert.equal(
		ua_pretty(
			"Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36",
		),
		"Chrome on Windows",
	);
	assert.equal(
		ua_pretty(
			"Mozilla/5.0 (iPhone; CPU iPhone OS 17_5 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.5 Mobile/15E148 Safari/604.1",
		),
		"Safari on iPhone",
	);
	assert.equal(
		ua_pretty(
			"Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.5 Safari/605.1.15",
		),
		"Safari on macOS",
	);
});

test("chrome forks are themselves, not chrome", () => {
	assert.equal(
		ua_pretty(
			"Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36 Edg/131.0.0.0",
		),
		"Edge on Windows",
	);
});

test("no user agent, or an odd one, degrades quietly", () => {
	assert.equal(ua_pretty(""), "");
	assert.equal(ua_pretty(undefined), "");
	// A pocket-refresh session records the device's proquint instead of a
	// UA; it reads as itself.
	assert.equal(ua_pretty("hobab_kusad"), "hobab_kusad");
	assert.equal(ua_pretty("curl/8.9.1"), "curl/8.9.1");
});
