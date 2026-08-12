/**
 * Chunk's route space. See `@utils/base` for the rule. Deliberately its own
 * tiny module, importing nothing but that one: the guest door links into the
 * app too, and it must not pull `store.js` in to ask where — that would open
 * a websocket on a page for people who don't have an account.
 */
import { app_routes } from "@utils/base";

export const { BASE, at } = app_routes("chunk");
