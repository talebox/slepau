/**
 * **The words the address card says before the click.**
 *
 * Here rather than buried in `Address.svelte` because these sentences *are*
 * the card: a keeper signing a new address for the whole family has to be
 * told, before they click, that the click is not a save. The card owns no
 * knob and no preference — the address is a line in the root-signed record
 * every peer dials — and web's `node --test` has no DOM lane
 * (`docs/app_testing.md`, lane 3), so this module is where a test can pin the
 * words and the card's own source is where it pins that they are rendered.
 *
 * The card draws as one `<details class="slice">` row, the row the settings
 * page's bands wear: a bold title and one dim line. So two of the three
 * sentences are **tooltips**, not prose — `NOT_A_KNOB` on the row's summary
 * and `ENV_VS_RECORD` on the input — and `CONSEQUENCE` is the one sentence
 * left visible in the body, above the button, and again in the confirm.
 */

/**
 * What this is **not**: one more setting on the box. The settings page is
 * built so nothing on it knows a knob by name, and this card is not a knob —
 * it is a line in the family record. It rides the row's summary as a tooltip.
 */
export const NOT_A_KNOB =
	"Not a preference on this box: the address is a line in the root-signed family record every peer dials.";

/**
 * What the click is. The one sentence the card keeps in the open row, above
 * the button, and says again in the confirm — a signature, not a save.
 */
export const CONSEQUENCE =
	"This is a signature, not a save: it writes the next epoch of the family record, and every peer takes it.";

/**
 * Which wins when the box's own env and the record disagree, and what to do
 * about it. The input's tooltip, and the confirm's footnote.
 *
 * `TALEBOX_ADDR` is what this box says about itself at boot — it is what its
 * own reach card carries and what first boot wrote into the record the first
 * time. Peers read the record; the card is only a fallback road after the
 * record's address fails (`docs/family_directory.md`). So the record wins for
 * peers, and the env is worth setting to match.
 */
export const ENV_VS_RECORD =
	"Peers read the record first; TALEBOX_ADDR is only what this box says about itself at boot. When the two disagree the record wins — set TALEBOX_ADDR to the same line and restart.";

/** The button that begins the signature. */
export const SIGN = "Sign the new address";
