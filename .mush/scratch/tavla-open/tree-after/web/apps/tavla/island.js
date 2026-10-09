// The async seam: `@stores/islands` imports this file, not Index.svelte,
// because a `<style>` block makes the compiled .svelte two assets (js + css)
// and @parcel/bundler-default asserts an async dependency resolves to one.
// A pure-js re-export is one asset; the css rides sync underneath it.
export { default } from "./Index.svelte";
// …and the chrome's search source, the same lazy way (`@stores/islands`):
// the caller's own conversations, asked over the island's socket
// (`./search.js`, `slepau/tavla/src/conversation/view.rs::search`).
export { search } from "./search.js";
// …and a chat or a message as a card inside another record's link
// (`@comps/Resolve.svelte`): one `Inline` that reads the id's shape and draws
// the record it names — a two-quint conversation, a four-quint node key.
export { default as Inline } from "./Inline.svelte";
