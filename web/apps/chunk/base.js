/**
 * Chunk's route space. Two doors, and this is the only file that knows it:
 * chunk keeps its own (docs/ui/plan.md: "an island reachable only through the
 * shell is an island the shell can sink").
 *
 * See `@utils/base` for the rule. Deliberately its own tiny module, importing
 * nothing but that one: the guest door links into the app too, and it must not
 * pull `store.js` in to ask where — that would open a websocket on a page for
 * people who don't have an account.
 */
import { app_routes } from "@utils/base";

export const { BASE, at } = app_routes("chunk");
