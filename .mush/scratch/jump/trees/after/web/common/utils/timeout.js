
/**
 * Like setTimeout, except if passed same id will bounce (clear previous timeout and set a new one, etc..)
 * @param {*} handler What to do
 * @param {*} time_ms Time to wait in ms
 */
export const debounceGenerator = () => {
	let t;
	/** the one run this generator has pending — `bounce` replaces it */
	const bounce = (handler, delay_ms) => {
		clearTimeout(t)
		t = setTimeout(handler, delay_ms);
	}
	/** **Drop the run instead of replacing it**, which is what a caller who is
	 *  leaving asks for (a destroyed editor's autosave, `Edit.svelte`). The
	 *  generator holds the handle; nothing outside can name it. */
	bounce.clear = () => {
		clearTimeout(t)
		t = undefined
	}
	return bounce
}

const timers = {}
/**
 * The default debounce function, with multiple timers
 * @param {*} handler 
 * @param {*} delay_ms 
 * @param {*} id 
 */
export const debounce = (handler, delay_ms=200, id = "default") => {
	if (!timers[id]) timers[id] = debounceGenerator();
	timers[id](handler, delay_ms)
};
/** **Cancel what `debounce` scheduled under `id`.** This used to clear the
 *  generator itself — `timers[id]` is a function, not the timeout handle — so
 *  the run went ahead anyway: a note's autosave still landed after its editor
 *  was destroyed, and a test's scheduled write fired into the next test. */
export const debounce_clear = (id = "default") => {
	timers[id]?.clear()
}