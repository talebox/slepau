/*
 * The Parcel targets the default web build and the dev watch carry.
 *
 * `zarci` is not one of them: the store isn't used anywhere yet (owner,
 * 2026-10-04), so it ships only on the demo road, where the crate is built
 * too — `build web --all` (`scripts/dev.nu`'s `dev node --features
 * samn,zarci`) and `yarn watch:all` for the dev lane. The target stays in
 * `package.json` so that road can bundle it.
 *
 * Parcel has no "every target but one" flag, so the default set is spelled
 * out here once, and both readers ask this file: the yarn scripts in
 * `package.json` (no arguments → the `--target` flags Parcel wants) and
 * `build web` (`--names` → the target names, `--all` → every target).
 */
const pkg = require("./package.json");
const DEMO_ONLY = new Set(["zarci"]);
const all = process.argv.includes("--all");
const names = Object.keys(pkg.targets).filter((n) => all || !DEMO_ONLY.has(n));
if (process.argv.includes("--names")) console.log(names.join(" "));
else console.log(names.map((n) => `--target ${n}`).join(" "));
