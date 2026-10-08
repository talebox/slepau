// The read page is server-rendered HTML; the one thing it still needs a
// hand for is drawing its diagrams.
import { render_diagrams } from "@utils/diagrams"

render_diagrams(document.body)
