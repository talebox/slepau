/**
 * Mounts the shell chrome and the home island.
 *
 * The chrome is the shell's own Svelte root; the island is a separate root
 * mounted into #island by the registry (docs/ui/plan.md, "The shape"). For
 * step 2 only the home island mounts; apps adopt as they become islands.
 */
import Shell from "./Shell.svelte";
import { mount_island } from "@stores/registry";

new Shell({
	target: document.getElementById("chrome"),
});

mount_island(document.getElementById("island"));
