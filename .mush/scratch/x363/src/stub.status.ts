// harness stub for `common/stores/status` — the status line's store, which
// this page reports to and nothing else reads (`Report`/`SyncStatus` are not
// mounted). `setStatus` is the one call `Edit.svelte` makes.
import { writable } from "svelte/store"
export const status = writable(undefined)
export const setStatus = (v) => v
export const signed_out$ = writable(false)
export const set_signed_out = (v) => v
