/**
 * **Fiction, for looking at pages** — the one demo switch, and every fixture.
 *
 * A `dev up` box of one is quiet: no federation, nobody knocking, nothing
 * published. The pages still have layouts worth looking at, so `?demo`
 * fills them with a plausible day — fictional data, the real renderers.
 * Nothing here is a second layout to keep in step.
 *
 * The switch **sticks**: `?demo` turns it on for this origin (localStorage)
 * until `?demo=off` turns it off, so one visit covers every page rather
 * than retyping it per URL. A value picks a variant where a page has one
 * (`?demo=quiet` empties the desk).
 *
 * A page's whole demo surface is one line: `demo("name") ?? the real fetch`.
 * The fixtures live here, next to the switch, so demo behaviour has one home.
 *
 * Development builds only. Parcel folds `NODE_ENV` to a literal, so in
 * production the branch below — the switch, the fixtures, the fed-map
 * import — falls out of the bundle and `demo()` compiles to "no".
 */
import { EXAMPLE_MOBILE } from "./fed_map.js";

let pick = () => undefined;

if (process.env.NODE_ENV === "development") {
	const q = new URLSearchParams(location.search).get("demo");
	if (q === "off") localStorage.removeItem("demo");
	else if (q != null) localStorage.setItem("demo", q || "1");
	const mode = localStorage.getItem("demo");

	const now = Date.now() / 1000;
	const FIXTURES = {
		/** The family page federated: the mobile map, me on the root box,
		 * a warning's worth of state and two nodes waiting. */
		fed: () => ({
			...EXAMPLE_MOBILE,
			nodes: EXAMPLE_MOBILE.nodes.map((n) => ({
				...n,
				node_pk: "8f".repeat(32),
			})),
			why: "",
			me: "lusab",
			my_tier: "root",
			holds_root: true,
			wired: true,
			waiting: 2,
			root: "8f".repeat(32),
		}),

		/** The front desk on a busy day — or, `?demo=quiet`, an empty one,
		 * so both readings of the three bands can be seen. */
		desk: () =>
			mode === "quiet"
				? {
						joins: [],
						invites: [],
						counts: {
							people: 4,
							sites: 2,
							boxes: 1,
							waiting: 0,
							epoch: 1,
							federated: false,
							holds_root: true,
							signers: [],
						},
					}
				: {
						joins: [
							{
								id: "babab_dabab",
								name: "lusov",
								grant: { tier: "member", household: "home" },
								issuer: "rubend",
								addrs: ["10.0.0.4:9000"],
								at: now - 60 * 47,
							},
							{
								id: "babab_gabab",
								name: "nolop",
								grant: { tier: "blind", household: "the shed" },
								issuer: "rubend",
								addrs: [],
								at: now - 60 * 60 * 30,
							},
						],
						invites: [
							{
								id: "habab_babab",
								kind: "node",
								grant: { tier: "root", household: "the cousin's" },
								site_name: "",
								user: "",
								issuer: "rubend",
								created: now - 60 * 20,
								expires: now + 60 * 9,
							},
							{
								id: "habab_dabab",
								kind: "reset",
								site: "jinov_kalus",
								site_name: "talebox",
								user: "mom",
								issuer: "rubend",
								created: now - 60 * 60 * 2,
								expires: now + 60 * 60 * 5,
							},
							{
								id: "habab_gabab",
								kind: "enroll",
								site: "jinov_kalus",
								site_name: "talebox",
								user: "",
								issuer: "dad",
								created: now - 60 * 60 * 24,
								expires: now + 60 * 60 * 40,
							},
						],
						counts: {
							people: 6,
							sites: 2,
							boxes: 3,
							waiting: 2,
							epoch: 4,
							federated: true,
							// false so the queue shows its "signing happens elsewhere"
							// half — the branch a one-box dev machine never reaches.
							holds_root: false,
							signers: ["lusov"],
						},
					},

		/** A published release with one of every artifact kind, so every
		 * section of run.html lights up — links 404 if clicked, which is
		 * honest: nothing was actually built. */
		release: () => ({
			version: "0.4.0",
			built_secs: now - 60 * 60 * 26,
			notes: "first cut",
			artifacts: [
				{
					kind: "apk",
					target: "android",
					name: "talebox.apk",
					bytes: 18874312,
					digest: "8f".repeat(32),
				},
				{
					kind: "desktop",
					target: "x86_64-unknown-linux-gnu",
					name: "talebox-app-0.4.0-1-x86_64.pkg.tar.zst",
					bytes: 42117632,
					digest: "9c".repeat(32),
				},
				{
					kind: "arch",
					target: "x86_64",
					name: "talebox.db",
					bytes: 537,
					digest: "e5".repeat(32),
				},
				{
					kind: "arch",
					target: "x86_64",
					name: "talebox.files",
					bytes: 692,
					digest: "f6".repeat(32),
				},
				{
					kind: "node",
					target: "x86_64-unknown-linux-gnu",
					name: "talebox",
					bytes: 9437184,
					digest: "b2".repeat(32),
				},
				{
					kind: "node",
					target: "aarch64-unknown-linux-gnu",
					name: "talebox",
					bytes: 9017344,
					digest: "c3".repeat(32),
				},
				{
					kind: "dacru",
					target: "x86_64-unknown-linux-gnu",
					name: "dacru",
					bytes: 4718592,
					digest: "d4".repeat(32),
				},
			],
		}),
	};
	if (mode) pick = (name) => FIXTURES[name]?.();
}

/**
 * The page's one call: its fixture when the switch is on, else `undefined`.
 * Evaluated per call so a fixture is free to be fresh (relative timestamps).
 */
export const demo = (name) => pick(name);
