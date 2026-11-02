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
//
// **The one ask this page now makes is cross-origin by construction**: a
// note's strip asks the record for its facts (`@stores/facts` — the name it was
// uploaded under, its length, its poster key), and an opaque origin means that
// fetch only answers because the facts door carries
// `Access-Control-Allow-Origin: *` (`slepau/kurji/src/ends.rs::facts`). The
// store is imported by the component, not plumbed through here: every island's
// pill and this page's dressing share the one session cache, so nothing about
// this file changes when the door grows a fact.
//
// The HEAD probes the dressing still costs (a picture's ladder ask, a poster
// off the markup) are the next deletion: the facts door answers the poster key
// and the drawn shape, and a request-census audit decides what goes. The sandbox
// allows downloads (`allow-downloads`), so a shared record's save chip works
// here; it still cannot carry the reader's cookie to a private one.
import { render_diagrams } from "@utils/diagrams"
import { dress_media } from "@utils/media_html"
import Player from "@comps/Player.svelte"

render_diagrams(document.body)
dress_media(document.body, Player)
