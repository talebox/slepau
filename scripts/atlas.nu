#!/bin/nu

# Atlas: what each screen shows, from a dedicated Parcel observation build.
#
# `web/atlas/run.mjs` drives @parcel/core over every door's html entry with
# `.parcelrc-atlas` (own cache and dist under .tmp, raw compressors) so the
# reporter gets the real resolved graph — aliases, lazy island seams, doors —
# while `web/atlas/extract.cjs` reads the original sources with the svelte
# compiler for the meaning: routes, socket resources, http calls, gates,
# links. `web/atlas/assemble.cjs` writes `docs/ui/atlas.md`: one compact map
# of routes, per-screen data, and a link check. Regenerate after touching
# routes, stores, or links, and read it before deciding where a fix lands.

# Renders docs/ui/atlas.md from a throwaway Parcel build (~10s).
export def "atlas render" [] {
	cd web
	node atlas/run.mjs
}
