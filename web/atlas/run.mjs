/**
 * The atlas build: a throwaway Parcel run whose only product is the report.
 *
 * Drives @parcel/core directly so nothing collides with the dev watch: its
 * own cache dir, its own dist under .tmp (the configured targets in
 * package.json write to dist_watch — an explicit `targets` here overrides
 * them), development mode so no minify/purge, and `.parcelrc-atlas`, which
 * swaps the compressors for raw and registers atlas/reporter.cjs — the
 * thing that actually writes docs/ui/atlas.md from the finished graph.
 */
import { Parcel } from "@parcel/core";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const WEB = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const pkg = JSON.parse(fs.readFileSync(path.join(WEB, "package.json"), "utf8"));

// Every door the real targets ship — one flat list, same entries.
const entries = [
	...new Set(
		Object.values(pkg.targets ?? {}).flatMap((t) =>
			Array.isArray(t.source) ? t.source : t.source ? [t.source] : []
		)
	),
].map((s) => path.join(WEB, s));

const TMP = path.resolve(WEB, "../.tmp/atlas");

const bundler = new Parcel({
	entries,
	config: path.join(WEB, ".parcelrc-atlas"),
	mode: "development",
	shouldDisableCache: true,
	cacheDir: path.join(TMP, "cache"),
	targets: {
		atlas: {
			distDir: path.join(TMP, "dist"),
			publicUrl: "/web",
			sourceMap: false,
			// Modern engines, or Parcel transpiles classes for the stone age and
			// injects @swc/helpers entry points the hoisted copy doesn't export.
			// The report never runs the output, so narrow engines cost nothing.
			engines: { browsers: ["last 2 Chrome versions"] },
		},
	},
	logLevel: "warn",
});

try {
	await bundler.run();
} catch (e) {
	// Parcel throws a diagnostic bundle; print it readably and fail.
	for (const d of e.diagnostics ?? [e]) console.error(d.message ?? d, d.codeFrames ?? "");
	process.exit(1);
}
