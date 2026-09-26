/**
 * **Lane 2 cannot load chunk's store — `beba0b6d` gave a shared store a
 * `.svelte` import.**
 *
 * `web/common/stores/media.ts` imports `../comps/Upload.svelte` at module
 * scope (line 5, the upload card's renderer, handed to
 * `notifications.add({card: …})`). `web/apps/chunk/store.js` imports that
 * store (`@stores/media`, line 13) and re-exports its actions, and this
 * lane's hook — `web/e2e/aliases.mjs`, the one `docs/app_testing.md` §Lane 2
 * names — has the alias table and the extension rule but no `.svelte` shim,
 * because until `beba0b6d` nothing a lane-2 test imported reached one.
 *
 * So the import `web/e2e/webview.test.js:335` makes now throws before a
 * single assertion:
 *
 *   TypeError [ERR_UNKNOWN_FILE_EXTENSION]: Unknown file extension ".svelte"
 *   for …/web/common/comps/Upload.svelte
 *
 * `web/apps/chunk/store.test.js` never sees this because `beba0b6d` also
 * added `if (spec.endsWith(".svelte")) return next("data:text/javascript,
 * export default class {}", ctx)` to *its own* hook — a stub that is right
 * for a test that never mounts a card, and that hides the edge from lane 2.
 *
 * Run (the lane's own hook, `docs/app_testing.md` §Lane 2; `web/` is the cwd
 * the lane uses):
 *
 *   cd web && node --test --import ./e2e/aliases.mjs \
 *     e2e/lane2_store_import.test.mjs
 *
 * Found by the 2026-09-23 chunk audit's shared-code probe and re-run in the
 * audit's own worktree: 1 pass (the control below), 1 fail (this import).
 * The audit's report is `docs/ui/plan.md` §Owed.
 *
 * Fixes worth weighing: give `aliases.mjs` the same stub (a seam, not a lie:
 * the lane never mounts a card), or stop the island's store from naming a
 * component — hand `notifications.add` the *name* of a renderer the stack
 * owns (`common/comps/Notifications.svelte` already switches on `card`),
 * which keeps a shared store free of view imports.
 *
 * **One more thing the import needs: the globals a webview has.** Chunk's
 * store constructs its db at module scope (`new ChunkDB()` → `SocketDB`'s
 * `window.location`) and asks `window.matchMedia` whether it is a phone, so
 * with the `.svelte` edge gone the import still stops at `window is not
 * defined` — not the seam this pin is about. `webview.test.js` installs the
 * same four globals before the very same import, and this pin does now too;
 * the extension error still lands first when a store names a view, so the
 * pin stays red for the breakage it was written for.
 */
import { test } from "node:test"
import assert from "node:assert/strict"

// The globals `webview.test.js` hands the same import.
globalThis.addEventListener = () => {}
globalThis.window = globalThis
globalThis.location = new URL("http://tauri.localhost/app/chunk")
globalThis.matchMedia = () => ({ matches: false })

// The import `web/e2e/webview.test.js:335` makes, spelled the same way.
test("lane 2 can load chunk's store — the store whose drop minted a card", async () => {
	const chunk = await import("../apps/chunk/store.js")
	assert.equal(typeof chunk.actions.media.post_many, "function", "the drop actions are there")
})

// The control, and the proof it is the `.svelte` edge and nothing else: the
// other store this change touched has no view import and loads fine here.
test("the same hook loads the notification store (no `.svelte` edge)", async () => {
	const { notifications } = await import("@stores/notifications")
	assert.equal(typeof notifications.add, "function")
})
