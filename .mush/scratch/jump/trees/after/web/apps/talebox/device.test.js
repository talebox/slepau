/**
 * The device guess and the band it picks (`device.js`).
 *
 * A page that shows one band per visitor is only as honest as its guess, so
 * the interesting cells are the ones that would put a lie on screen: a phone
 * offered the desktop package, a Fedora visitor told to run `pacman`, a Mac
 * offered the Linux bundle, an iPhone anything at all.
 */
import { test } from "node:test";
import assert from "node:assert/strict";
import {
	app_for,
	device_kind,
	guess_says,
	ships_clause,
	ships_says,
	target_os,
} from "./device.js";

const UA = {
	android:
		"Mozilla/5.0 (Linux; Android 14; Pixel 8) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Mobile Safari/537.36",
	iphone:
		"Mozilla/5.0 (iPhone; CPU iPhone OS 17_5 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.5 Mobile/15E148 Safari/604.1",
	ipad: "Mozilla/5.0 (iPad; CPU OS 17_5 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.5 Mobile/15E148 Safari/604.1",
	fedora:
		"Mozilla/5.0 (X11; Fedora; Linux x86_64; rv:133.0) Gecko/20100101 Firefox/133.0",
	mac: "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.5 Safari/605.1.15",
	windows:
		"Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36",
	cros: "Mozilla/5.0 (X11; CrOS x86_64 14541.0.0) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36",
};

test("the device a user agent names, and the names it does not", () => {
	assert.equal(device_kind(UA.android), "android");
	assert.equal(device_kind(UA.mac), "macos"); // after the iOS check, never iPad
	assert.equal(device_kind(UA.windows), "windows");
	assert.equal(device_kind(UA.fedora), "linux");
	// iOS is out of scope: an iPhone or iPad is its own kind, offered nothing.
	assert.equal(device_kind(UA.iphone), "ios");
	assert.equal(device_kind(UA.ipad), "ios");
	// ChromeOS is Linux-based but not an Arch desktop.
	assert.equal(device_kind(UA.cros), "other");
	assert.equal(device_kind(""), "other");
	assert.equal(device_kind("curl/8.9.1"), "other");
});

test("a desktop target names its machine", () => {
	assert.equal(target_os("x86_64-unknown-linux-gnu"), "linux");
	assert.equal(target_os("aarch64-apple-darwin"), "macos");
	assert.equal(target_os("x86_64-pc-windows-msvc"), "windows");
	assert.equal(target_os("aarch64-linux-android"), "other");
	assert.equal(target_os(""), "other");
});

const HEAD = [
	{ kind: "apk", target: "android" },
	{ kind: "desktop", target: "x86_64-unknown-linux-gnu" },
	{ kind: "desktop", target: "aarch64-apple-darwin" },
	{ kind: "arch", target: "x86_64" },
	{ kind: "node", target: "x86_64-unknown-linux-gnu" },
];

test("the band is the head's artifact for this device, and only this device's", () => {
	assert.equal(app_for(HEAD, "android").kind, "apk");
	assert.equal(app_for(HEAD, "linux").target, "x86_64-unknown-linux-gnu");
	// A Mac gets the Mac bundle, never the Linux one.
	assert.equal(app_for(HEAD, "macos").target, "aarch64-apple-darwin");
	assert.equal(app_for(HEAD, "windows"), undefined);
	assert.equal(app_for(HEAD, "other"), undefined);
	// The node binary is not an app for anybody's device.
	assert.equal(
		app_for([{ kind: "node", target: "x86_64-unknown-linux-gnu" }], "linux"),
		undefined,
	);
});

test("the nothing-yet sentence names what the family does ship", () => {
	assert.deepEqual(ships_says(HEAD), ["Android", "Arch Linux", "macOS"]);
	assert.equal(ships_clause(HEAD), "Android, Arch Linux and macOS builds");
	assert.equal(
		ships_clause([{ kind: "apk" }, { kind: "desktop", target: "x86_64-unknown-linux-gnu" }]),
		"Android and Arch Linux builds",
	);
	assert.equal(ships_clause([{ kind: "apk" }]), "Android builds");
	assert.equal(ships_clause([{ kind: "node" }]), "no app builds at all");
	assert.equal(ships_clause([]), "no app builds at all");
});

test("a guess is labelled, and the Linux one carries the distribution warning", () => {
	assert.equal(guess_says("android"), "Guessed from your browser: Android.");
	assert.equal(guess_says("windows"), "Guessed from your browser: Windows.");
	assert.match(guess_says("linux"), /Arch Linux/);
	assert.match(guess_says("linux"), /won't install/);
	assert.equal(guess_says("other"), "");
	assert.equal(guess_says("ios"), "");
});
