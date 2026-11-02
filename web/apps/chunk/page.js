// The read page is server-rendered HTML; what it still needs a hand for is
// drawing its diagrams — and dressing its media, because a served page is the
// same note everywhere else is and a note's sound is the house's strip
// (`@utils/media_html`). No island, no `use:` here: `dress_media` is the plain
// function the action is spelled from.
//
// **What this page cannot fetch.** It runs in a sandbox (`ends.rs::PAGE_CSP`),
// an opaque origin with no cookie, so an embed of *private* media answers
// nothing here — public media is unaffected (`docs/testing.md`'s public-read
// row). That is the page's own contract, not this file's: the twins' native
// markup is the fallback, and `Player`'s `on_error` hands it back.
import { render_diagrams } from "@utils/diagrams"
import { dress_media } from "@utils/media_html"
import Player from "@comps/Player.svelte"

render_diagrams(document.body)
dress_media(document.body, Player)
