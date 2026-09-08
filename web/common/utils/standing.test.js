import { test } from "node:test";
import assert from "node:assert";

import { standing, reaches, is_admin, is_super } from "./standing.js";

test("the resting standing is a member, however the claim is missing", () => {
	// A token minted before standings had a name, the public non-token, and
	// a page that hasn't heard back from `/auth/user` yet all read the same.
	assert.equal(standing(undefined), "member");
	assert.equal(standing({}), "member");
	assert.equal(standing({ user: "public" }), "member");
	assert.equal(standing({ user: "anna", admin: true, super: true }), "member");
	assert.equal(standing({ role: "member" }), "member");
});

test("a word nobody minted is not a standing", () => {
	// The ladder is closed: `keeper`, `owner`, `Admin` are not on it, and a
	// screen must never open a door for a word auth would not mint.
	for (const role of ["keeper", "owner", "Admin", "SUPER", "", null])
		assert.equal(standing({ role }), "member", `${role} is nobody`);
});

test("the ladder is ordered — a super holds an admin's doors", () => {
	const member = { role: "member" };
	const admin = { role: "admin" };
	const nina = { role: "super" };

	assert.equal(is_admin(member), false);
	assert.equal(is_admin(admin), true);
	assert.equal(is_admin(nina), true, "a super runs the people too");

	assert.equal(is_super(member), false);
	assert.equal(is_super(admin), false, "an admin does not have the box");
	assert.equal(is_super(nina), true);
});

test("reaches answers the registry's own `requires` words", () => {
	// `@stores/registry` gates a gear on the same two words, so the table
	// that decides them is this one and not a second copy.
	assert.equal(reaches({ role: "admin" }, "admin"), true);
	assert.equal(reaches({ role: "admin" }, "super"), false);
	assert.equal(reaches({ role: "super" }, "super"), true);
});
