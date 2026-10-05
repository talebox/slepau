/**
 * The reachability reading (`reach.js`).
 *
 * The line is the difference between "your family can reach this box from
 * anywhere" and "only from your sofa" — a claim about the record's addresses,
 * so the cells are the addresses that could make it lie: a private IP read as
 * public, a public domain read as home, a name-as-IP misread. `my_addrs` is
 * the other half — which row of the record is this box's.
 */
import { test } from "node:test";
import assert from "node:assert/strict";
import { at_home, host_of, my_addrs, reach_line, reach_of } from "./reach.js";

test("an address's authority survives scheme, path and port", () => {
	assert.equal(host_of("http://192.168.1.10:4000"), "192.168.1.10:4000");
	assert.equal(host_of("192.168.1.10:4000"), "192.168.1.10:4000");
	assert.equal(host_of("https://talebox.example"), "talebox.example");
	assert.equal(host_of("Talebox.Example:443"), "talebox.example:443");
	assert.equal(host_of("[fe80::1]:4000"), "[fe80::1]:4000");
	assert.equal(host_of("mybox"), "mybox");
	assert.equal(host_of(""), "");
});

test("home is what only your own network can dial", () => {
	for (const addr of [
		"http://192.168.88.44:47400",
		"10.0.0.4:9000",
		"172.16.0.1",
		"172.31.255.255",
		"127.0.0.1:4000",
		"169.254.10.1",
		"100.64.0.1",
		"localhost:4000",
		"mybox.local",
		"box:4000",
		"[fe80::1]:4000",
		"[fd00::2]:4000",
		"[::1]:4000",
	]) {
		assert.equal(at_home(addr), true, addr);
	}
});

test("a public address is not home", () => {
	for (const addr of [
		"8.8.8.8",
		"203.0.113.7:4000",
		"https://talebox.example",
		"talebox.example:443",
		"https://box.talebox.dev",
	]) {
		assert.equal(at_home(addr), false, addr);
	}
});

test("the state, from every address the record lists", () => {
	assert.equal(reach_of([]), "none");
	assert.equal(reach_of(undefined), "none");
	assert.equal(reach_of(["http://192.168.1.10:4000"]), "home");
	assert.equal(reach_of(["192.168.1.10:4000", "box.local"]), "home");
	// One public road makes the box reachable from anywhere.
	assert.equal(reach_of(["192.168.1.10:4000", "https://talebox.example"]), "internet");
	assert.equal(reach_of(["", "  "]), "none");
});

test("the one line, said the three ways", () => {
	assert.equal(
		reach_line(["http://192.168.88.44:47400"]),
		"Reachable at home only — http://192.168.88.44:47400.",
	);
	assert.equal(
		reach_line(["https://talebox.example"]),
		"Reachable from the internet — https://talebox.example.",
	);
	assert.equal(
		reach_line([]),
		"No address yet — nobody dials it; it dials out.",
	);
});

test("this box's addresses are its own row, or the only row there is", () => {
	// The wider road wins, and it is read off the row marked `is_me`, never
	// off the row the record happens to list first.
	const two = {
		nodes: [
			{ name: "a", addrs: ["http://192.168.88.44:47400"] },
			{ name: "b", is_me: true, addrs: ["https://home.talebox.dev"] },
		],
	};
	assert.deepEqual(my_addrs(two), ["https://home.talebox.dev"]);
	assert.equal(
		reach_line(my_addrs(two)),
		"Reachable from the internet — https://home.talebox.dev.",
	);
	// A one-box record has nothing to mark: the only row is this box.
	assert.deepEqual(my_addrs({ nodes: [{ name: "a", addrs: ["box.local"] }] }), [
		"box.local",
	]);
	// A record with no rows, or one that never arrived: no addresses, and the
	// line is the honest sentence for that.
	assert.deepEqual(my_addrs(undefined), []);
	assert.deepEqual(my_addrs({}), []);
	assert.equal(
		reach_line(my_addrs({ nodes: [{ is_me: true }] })),
		"No address yet — nobody dials it; it dials out.",
	);
});
