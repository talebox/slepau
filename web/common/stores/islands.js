// The islands' loaders: one lazy `import()` per registry entry, plus the
// mount. Only the shell's entry (`apps/talebox/shell.js`) imports this file
// — the registry itself stays loader-free so the guest door can share it
// (see the note at the top of `@stores/registry`).
//
// Islands are true `() => import(...)`: a member who never opens vreji
// never downloads it. The shell is the *only* member door for these apps
// (config/routes.toml `app = true`), which is what makes the lazy split
// possible — an island root that is also another target's entry used to
// trip `@parcel/bundler-default`'s `assert(assets.length === 1)`.
//
// Each import points at the app's `island.js` seam, never its Index.svelte
// directly — see the seam's own comment for the (bundler) reason.
import { writable } from "svelte/store";
import { REGISTRY, match_route } from "./registry";
import { mount_with } from "./stranded";
import { provide_inline } from "@utils/resolve";
import Home from "../../apps/talebox/Home.svelte";

/**
 * Which island is on screen — the registry entry, not the path.
 *
 * The shell's machine is the one thing outside an island that has to know
 * which island it is wrapping: its gear is *that* app's gear, in that app's
 * hue, and on home it is the island (docs/ui/chrome.md, "one machine, four
 * poses"). `show()` is imperative, so the pose needs somewhere reactive to
 * read; this is it, and it is set in the one place a mount actually happens.
 */
export const island$ = writable();

/**
 * Publish the island four ways, because four different things need it and
 * only one of them is a Svelte component: the palette (an inline custom
 * property on the `.hue-scope` element), the machine's pose (a `data-` hook
 * for `shell.scss`, since `#chrome` and `#island` are separate roots' hosts
 * and neither component owns the other's element), the notch discipline (the
 * corner the gear parks in, a `data-` hook the shared stylesheet reads), and
 * the shell's own tree.
 */
function announce(entry) {
	// The hue tilt is set on <body> — the `.hue-scope` element — not on the
	// island host or :root. `.hue-scope` re-runs the palette block, and it
	// declares its own `--hue-offset: 0`, so the offset must be set *on* that
	// element (inline beats the rule) for the tilt to take; setting it on :root
	// would be overridden by `.hue-scope`'s own `0`.
	//
	// This is a *cut*, in one frame, and every crossing arranges to spend it
	// where it cannot be seen: `cross` is behind the shell's cover, the dive is
	// behind a screen-sized gear. The fade the eye gets is the cover coming off
	// an already-tilted ground (`Shell.svelte`'s .slab). Do not put a transition
	// on the offset to soften this — water.css says what that cost.
	document.body.style.setProperty("--hue-offset", entry.hue_offset ?? 0);
	// …and the corner this island's gear parks in, the other per-island chrome
	// fact (`entry.corner`, `@stores/registry`). An attribute, not a custom
	// property: it switches *physical* sides — which edge `.notch-clear` indents
	// from, where the launcher's hitbox stands — and CSS has no arithmetic that
	// turns a sign into "the other side". Always written, so the stylesheet's
	// base rules are the left and the right is the exception, and the document
	// never keeps a corner the island that asked for it has left.
	document.body.dataset.gearCorner = entry.corner === "right" ? "right" : "left";
	// Same element, same cut: an island that keeps its lights down (`dark`,
	// `@stores/registry`) wears `.darkroom` where the palette is re-run
	// (water.css) — the machine's corner goes dark with it.
	document.body.classList.toggle("darkroom", !!entry.dark);
	document.body.dataset.island = entry.name;
	island$.set(entry);
	return entry;
}

// Before the first mount, which is async: the machine renders on the shell's
// first paint and would otherwise spend a frame or two in the wrong pose — on
// home, in a layer with no height, which is a machine you cannot see.
announce(match_route(location.pathname));

const ISLANDS = {
	// Eager on purpose: home is the shell's fallback island — it renders on
	// first paint for most members, so laziness buys nothing.
	talebox: async () => ({ default: Home }),
	auth: () => import("../../apps/auth/island.js"),
	chunk: () => import("../../apps/chunk/island.js"),
	kurji: () => import("../../apps/kurji/island.js"),
	tavla: () => import("../../apps/tavla/island.js"),
	vreji: () => import("../../apps/vreji/island.js"),
	rilti: () => import("../../apps/rilti/island.js"),
};

// The same seams answer a `/x/{id}` inside a note (`@comps/Resolve.svelte`):
// an island's `island.js` exports its inline view as `Inline` beside the
// root, so resolving a link costs the island's bundle once and nothing more.
// Provided from here — the shell's file — and not imported by Resolve
// itself, which the guest doors bundle too (`@utils/resolve`, `INLINE`).
provide_inline(ISLANDS);

/**
 * The chrome's search sources (`@utils/search`): one per island that
 * declares a `search` label in the manifest, each answering through the
 * same lazy seam its root comes through — `island.js` exports `search`
 * beside `default`, so asking an island you haven't visited costs its
 * bundle once, and asking the one you're standing on costs nothing. A
 * declared source whose seam exports none answers nothing, and
 * `search.test.js` holds the two files together.
 *
 * A function, like `carried`: `HOSTS` is filled in by `hosts.js` at load, and
 * an island this box doesn't carry has no door to ask.
 */
export const search_sources = () =>
	REGISTRY.filter((e) => e.search && ISLANDS[e.name] && globalThis.HOSTS?.[e.name]).map(
		(e) => ({
			name: e.name,
			label: e.search,
			search: (query) =>
				ISLANDS[e.name]().then((mod) =>
					typeof mod.search === "function" ? mod.search(query) : [],
				),
		}),
	);

/**
 * Mount the island for the current path into `host`, as its own Svelte root
 * (not a component in the shell's tree — Svelte 4 has no error boundaries, so
 * roots are the blast-radius isolation; docs/ui/plan.md, "The shape").
 *
 * Async, because islands are lazy. Returns `{ entry, destroy }`; the destroy
 * is the island's half of the destroy contract — it unmounts the root, and
 * the root releases whatever it borrowed (chunk's socket, its listeners).
 * The caller's half is calling it before mounting the next one.
 *
 * Never rejects. The import is the one thing here that can — offline, or
 * after a deploy took this bundle's chunks — and `mount_with`
 * (`@stores/stranded`) answers that with an island that says so, because the
 * old island is already gone by the time it fails and a rejection here is the
 * cover held up over nothing (WEB-3).
 */
export function mount_island(host, path = location.pathname) {
	const entry = match_route(path);
	return mount_with(host, entry, ISLANDS[entry.name], {
		root: (mod) => new mod.default({ target: host, props: entry.props ?? {} }),
		announce,
		online: () => navigator.onLine !== false,
		reload: () => location.reload(),
	});
}
