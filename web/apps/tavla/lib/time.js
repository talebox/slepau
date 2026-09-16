/**
 * A message's stamp, as a person reads it.
 *
 * The visible text is relative — "3 m ago", `@comps/PassedSince` — and these
 * two are what a hover adds: the local time in words, and the same instant in
 * the machine-readable form a `<time datetime>` wants. Both take Unix seconds,
 * which is what a node's `at` is (`docs/tavla.md` §9, P4).
 */

/** The local, absolute time: `2026-09-16, 14:32:07` in whatever the browser's
 *  locale spells. */
export const absolute = (secs) => new Date(secs * 1000).toLocaleString()

/** …and the same instant for a `<time datetime>`: ISO 8601, UTC. */
export const iso = (secs) => new Date(secs * 1000).toISOString()
