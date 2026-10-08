// harness stub for `common/routing` (the `routing` alias) — the real index
// re-exports Router/Route/Link components and a history-backed `navigate`.
// This page is not routed and never leaves it: a navigate is recorded, which
// is all any measurement here asks of it.
export const navigated = (globalThis.__navigated ??= [])
export const navigate = (to) => {
	navigated.push(to)
}
export const globalHistory = undefined
