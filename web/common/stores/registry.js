// The view registry: the one file the shell reads. Per app a tiny eager
// manifest — name, hue offset, route prefix — plus a lazy import for the
// island root (and, later, inline views by resource kind for Resolve).
//
// For now only the home island is registered; apps adopt as they become
// islands (docs/ui/plan.md, step 4+). The shape is settled here so the
// shell, cross-app navigation and Resolve all grow against the same file.

// The island root. Static for now — there is only one island (home), so there
// is nothing to split. When apps adopt (step 4+) each entry gains a lazy
// `() => import(...)` so crossing islands doesn't pay for the ones not shown.
import Home from "../../apps/talebox/Home.svelte";

export const REGISTRY = [
	{
		name: "home",
		hue_offset: 0,
		prefix: "/app",
		island: Home,
	},
];

/**
 * A link into another island, in whichever shape this box is served in.
 *
 * `hosts.js` already decided that: a subdomain per app when we're on a real
 * `talebox.` host, a path prefix when we're not. Until an app is an island
 * (step 4+) crossing to it is a page load, but the *call site* shouldn't have
 * to know which — so every cross-app link in the shell goes through here.
 */
export function app_href(name, path = "") {
	const base = globalThis.HOSTS?.[name]?.href;
	if (!base) return `/${name}${path}`;
	return base.replace(/\/$/, "") + path;
}

// Match a path against the registry. The home island is the default — an
// unmapped path under /app lands there rather than blanking the shell.
export function match_route(path) {
	for (const entry of REGISTRY) {
		if (path === entry.prefix || path.startsWith(entry.prefix + "/")) {
			return entry;
		}
	}
	return REGISTRY.find((e) => e.name === "home");
}

// Mount the island for the current path into `host`, as its own Svelte root
// (not a component in the shell's tree — Svelte 4 has no error boundaries,
// so roots are the blast-radius isolation; docs/ui/plan.md, "The shape").
//
// Returns a destroy() that tears the island down. The full destroy contract
// (release sockets, remove listeners, scope stores) is exercised when chunk
// adopts (step 4); for the home island there is nothing to leak yet.
export function mount_island(host) {
	const entry = match_route(location.pathname);
	const instance = new entry.island({ target: host, props: entry.props ?? {} });
	return () => instance.$destroy();
}
