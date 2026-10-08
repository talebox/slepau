// The async seam: `@stores/islands` imports this file, not Index.svelte,
// because a `<style>` block makes the compiled .svelte two assets (js + css)
// and @parcel/bundler-default asserts an async dependency resolves to one.
// A pure-js re-export is one asset; the css rides sync underneath it.
export { default } from "./Index.svelte";
// …and the chrome's search source, the same lazy way (`@stores/islands`).
export { search } from "./store.js";
// …and a media as a tile inside a note's link (`@comps/Resolve.svelte`).
export { default as Inline } from "./InlineMedia.svelte";
