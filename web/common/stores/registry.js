// The view registry: the one file the shell reads. Per app a tiny eager
// manifest — name, hue offset, route prefix — plus a lazy import for the
// island root (and, later, inline views by resource kind for Resolve).
//
// Apps adopt one at a time (docs/ui/plan.md, step 4+); chunk is the first,
// and every entry after it is the same four lines.

// **Eager, for now, and not by choice.** The plan wants each entry to carry a
// `() => import(...)` so a member who never opens chunk never downloads it.
// Parcel's default bundler asserts (`assets.length === 1`, in
// DefaultBundler's skipUnusedDependencies) when an asset is *both* another
// target's entry and an async bundle here — which is exactly what chunk's
// root is, because chunk keeps its own door. Duplicating it into this target
// is fine; splitting it across the two is what it refuses.
//
// So the shape below is the lazy one — `island()` is async and awaited at the
// call site — and only the body is eager. When the bundler question is
// settled these become real dynamic imports and nothing else moves.
//
// **What it costs, measured** (step 9, six entries): the shell's bundle is
// 700 KB where five eager entries would be 502 KB. vreji, samn and zarci add
// 198 KB to every page load of the shell, and two of the three are
// super-admin-only. Making all three real `import()`s builds until it doesn't:
// `@parcel/bundler-default` throws `assert(assets.length === 1)` out of
// `skipUnusedDependencies`. Importing them asynchronously from their own
// doors too — so the asset is async in both targets — doesn't move it either,
// so the trigger isn't the sync/async mix. This is the one thing in the way of
// the plan's "a member who never opens samn never downloads it", and it is a
// bundler bug, not a shape we chose.
import { APP, IN_SHELL, island_prefix } from "@utils/base";
import AuthIsland from "../../apps/auth/Index.svelte";
import ChunkIsland from "../../apps/chunk/Index.svelte";
import VrejiIsland from "../../apps/vreji/Index.svelte";
import SamnIsland from "../../apps/samn/Index.svelte";
import ZarciIsland from "../../apps/zarci/Index.svelte";
import MediaIsland from "../../apps/media/Index.svelte";
import Home from "../../apps/talebox/Home.svelte";

// `prefix` is never written out: `island_prefix` is the same function the app
// itself calls to build its `BASE` (`@utils/base`), so the shell and the island
// cannot disagree about where the island lives.
export const REGISTRY = [
	{
		name: "talebox",
		hue_offset: 0,
		prefix: island_prefix("talebox"),
		island: async () => ({ default: Home }),
	},
	// The panel. It gates itself (`@comps/Gate.svelte`, admin) because in the
	// shell there is no door to ask at, and it is the last gear that used to
	// leave the shell — every federation ceremony now happens under the chrome.
	{
		name: "auth",
		hue_offset: 15,
		prefix: island_prefix("auth"),
		island: async () => ({ default: AuthIsland }),
	},
	{
		name: "chunk",
		hue_offset: -15,
		prefix: island_prefix("chunk"),
		island: async () => ({ default: ChunkIsland }),
	},
	{
		name: "media",
		hue_offset: 30,
		prefix: island_prefix("media"),
		island: async () => ({ default: MediaIsland }),
	},
	// The three below gate themselves (`@comps/Gate.svelte`) or need no gate
	// at all. They have no entry in `HOSTS`, so no gear points at them and
	// nothing advertises a door this box may not carry — but a link that does
	// reach them now stays in the shell like every other island.
	{
		name: "vreji",
		hue_offset: -30,
		prefix: island_prefix("vreji"),
		island: async () => ({ default: VrejiIsland }),
	},
	{
		name: "samn",
		hue_offset: 45,
		prefix: island_prefix("samn"),
		island: async () => ({ default: SamnIsland }),
	},
	{
		name: "zarci",
		hue_offset: -45,
		prefix: island_prefix("zarci"),
		island: async () => ({ default: ZarciIsland }),
	},
];

/** The island a path with no home of its own falls back to. */
export const HOME = REGISTRY.find((e) => e.prefix === APP);

/**
 * A link into another island, in whichever shape this box is served in.
 *
 * `hosts.js` already decided the door shape: a subdomain per app when we're
 * on a real `talebox.` host, a path prefix when we're not. Crossing to an app
 * that hasn't adopted yet is a page load; the *call site* shouldn't have to
 * know which — so every cross-app link in the shell goes through here.
 *
 * And once an app *is* an island, a link to it from inside the shell must
 * stay inside the shell: bouncing a member out to chunk's own door to read
 * their conflicts would throw away the chrome and reload the world to reach
 * a component already sitting in this bundle. `/app/…` is the app's own
 * route space and rebases onto the island's prefix; anything else (an
 * export, a raw endpoint) is a real link to the real door, untouched.
 */
export function app_href(name, path = "") {
	if (IN_SHELL && path.startsWith(APP)) {
		const entry = REGISTRY.find((e) => e.name === name);
		if (entry) return entry.prefix + path.slice(APP.length);
	}
	const base = globalThis.HOSTS?.[name]?.href;
	if (!base) return `/${name}${path}`;
	return base.replace(/\/$/, "") + path;
}

/** Does `path` sit inside this entry's route space? */
export const owns = (entry, path) =>
	path === entry.prefix || path.startsWith(entry.prefix + "/");

// Match a path against the registry. Longest prefix wins, so /app/chunk isn't
// swallowed by /app; the home island is the default — an unmapped path under
// /app lands there rather than blanking the shell.
export function match_route(path) {
	let best;
	for (const entry of REGISTRY) {
		if (owns(entry, path)) {
			if (!best || entry.prefix.length > best.prefix.length) best = entry;
		}
	}
	return best ?? HOME;
}

/**
 * Mount the island for the current path into `host`, as its own Svelte root
 * (not a component in the shell's tree — Svelte 4 has no error boundaries, so
 * roots are the blast-radius isolation; docs/ui/plan.md, "The shape").
 *
 * Async, because islands are lazy. Returns `{ entry, destroy }`; the destroy
 * is the island's half of the destroy contract — it unmounts the root, and
 * the root releases whatever it borrowed (chunk's socket, its listeners).
 * The caller's half is calling it before mounting the next one.
 */
export async function mount_island(host, path = location.pathname) {
	const entry = match_route(path);
	const mod = await entry.island();
	// The island's hue tilt. `hue_offset` has been in this manifest since the
	// registry existed and nothing read it: behind its own door an app tilts in
	// its `index.scss`, and that stylesheet isn't loaded here — the shell links
	// its own. So the offset comes from the entry, and `.hue-scope` on the host
	// is what makes the palette recompute (see water.css).
	host.style.setProperty("--hue-offset", entry.hue_offset ?? 0);
	const instance = new mod.default({ target: host, props: entry.props ?? {} });
	return { entry, destroy: () => instance.$destroy() };
}
