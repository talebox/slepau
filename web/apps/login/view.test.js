import test from "node:test";
import assert from "node:assert";

import { params_of, safe_path, view_of } from "./view.js";

test("the sign-in form is the default, trailing slash or not", () => {
	assert.equal(view_of("/login"), "login");
	assert.equal(view_of("/login/"), "login");
	assert.equal(view_of(""), "login");
});

test("/login/reset is the forgot state — the old Reset tab's URL still lands", () => {
	assert.equal(view_of("/login/reset"), "forgot");
	assert.equal(view_of("/login/reset/"), "forgot");
});

test("an invite link's URL shows the invite page, with or without its token", () => {
	assert.equal(view_of("/login/invite"), "invite");
	assert.equal(view_of("/login/invite/"), "invite");
});

test("an unknown sub-path falls back to the sign-in form", () => {
	assert.equal(view_of("/login/whatever"), "login");
	assert.equal(view_of("/login/resetting"), "login");
});

test("a reset link lands here: the path says invite, the token rides the query", () => {
	// The shape `InviteLink.svelte` mints — `/login/invite?i=<id>&s=<secret>`.
	const url = new URL(
		"https://home.example/login/invite?i=babab_dabab&s=s3cr3t",
	);
	assert.equal(view_of(url.pathname), "invite");
	const { id, secret } = params_of(url.search);
	assert.equal(id, "babab_dabab");
	assert.equal(secret, "s3cr3t");
});

test("a link with no token still opens the invite page, which says so", () => {
	const { id, secret } = params_of("");
	assert.equal(id, null);
	assert.equal(secret, null);
});

test("the landing is only ever an internal path", () => {
	assert.equal(safe_path(undefined), "/");
	assert.equal(safe_path(null), "/");
	assert.equal(safe_path(""), "/");
	assert.equal(safe_path("//evil.example/app"), "/", "no protocol-relative escape");
	assert.equal(safe_path("https://evil.example"), "/", "no absolute escape");
	assert.equal(safe_path("app/chunk"), "/", "no relative path either");
	assert.equal(
		safe_path("/app/chunk?x=1#h"),
		"/app/chunk?x=1#h",
		"an internal path, query and hash intact",
	);
});

test("?path= is the complete landing, decoded once and never prefixed", () => {
	assert.equal(
		params_of("?path=%2Fapp%2Fmedia%3Fkind%3Dimage").path,
		"/app/media?kind=image",
	);
	assert.equal(
		params_of("?path=%2F%2Fevil.example").path,
		"/",
		"sanitized like any other",
	);
	assert.equal(params_of("?i=x").path, "/", "no landing means the front door");
});
