/**
 * **The compiler that builds this app is not the one `svelte/compiler`
 * resolves to in this repo.** `parcel-transformer-svelte-v4` carries its own
 * Svelte (`^3.44.0`, resolved to **3.59.2** in `web/yarn.lock`), and *that* is
 * what compiles the bundle — the root `svelte` is 4.x, whose semantics are not
 * the ones the app runs. Two things here depend on which compiler you read:
 *
 * - `{#each}` outros and `|local` (`pages/arrival.test.js`): 3.59's compiled
 *   `o(local)` differs from 4's, so a fix reasoned about with the wrong one is
 *   half a fix — measured, not guessed (`d3b3067c`, `#316`/`#317`);
 * - a11y warnings (`read.test.js`): the one the owner's editor shows comes from
 *   whichever compiler *it* is running, so the file that pins "this compiles
 *   clean" reads the build's.
 *
 * One helper, so a second file does not spell the nested path again. The
 * version comes back with it: a caller that reasons about 3.x should assert it,
 * or a reinstall that changes which compiler the build uses would rot the
 * argument silently.
 */
import { createRequire } from "node:module"

const NESTED = "parcel-transformer-svelte-v4/node_modules/svelte"

export const build_compiler = () => {
	const require = createRequire(import.meta.url)
	return {
		version: require(`${NESTED}/package.json`).version,
		compiler: require(`${NESTED}/compiler.js`),
	}
}
