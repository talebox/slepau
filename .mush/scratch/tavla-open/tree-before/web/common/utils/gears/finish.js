/**
 * The finish, in every pose: short notches scattered over a band.
 *
 * Scattered, and therefore *seeded* — same machine, same speckle, every time.
 * The solvers' contract is that the layout is a pure function of its input
 * (see the test of the same name), and a texture that reshuffled itself on
 * every re-solve would be a surface that crawled whenever the window moved.
 * The generator is the plainest LCG there is; nothing here needs randomness
 * to be good, only to be repeatable.
 */

const seeded = (s) => () => ((s = (s * 1103515245 + 12345) & 0x7fffffff) / 0x7fffffff);

/**
 * One notch: a short segment along `way` — the direction the surface travels
 * — leaned off it by `j`. Along the travel, because that is how a part is
 * worked as it moves; marks square to it would read as knurling, which is a
 * grip, not a finish.
 */
const notch = (p, way, half, j) => {
	const n = [way[1], -way[0]];
	const d = [
		(Math.cos(j) * way[0] + Math.sin(j) * n[0]) * half,
		(Math.cos(j) * way[1] + Math.sin(j) * n[1]) * half,
	];
	return `M ${p[0] - d[0]} ${p[1] - d[1]} L ${p[0] + d[0]} ${p[1] + d[1]} `;
};

/**
 * `count` notches of nominal length `len`, one path for the lot of them.
 * `spot(rand)` owns the surface: it draws a place and the travel direction
 * there — rejecting (and re-drawing, so the knob still means "this many
 * marks") anything that would sit behind a word — or returns null to skip.
 * The lean and the length jitter are the same on every surface, which is
 * what makes the ring's band and the racks' backs read as one metal.
 */
export function speckle(seed, count, len, spot) {
	if (count <= 0) return "";
	const rand = seeded(seed);
	let d = "";
	for (let i = 0; i < count; i++) {
		const s = spot(rand);
		if (!s) continue;
		const j = (rand() - 0.5) * 0.9;
		d += notch(s[0], s[1], (len * (0.35 + 0.65 * rand())) / 2, j);
	}
	return d;
}
