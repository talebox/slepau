/**
 * The harness's fake store — the same names the real `store.js` exports to the
 * components `Log.svelte` reaches, as plain writables and no-ops.
 *
 * The real `store.js` is a façade over `store/*.js` (a socket, a boot cache,
 * four device rules, the turn queue). None of that is what this harness
 * measures: it measures the log's own drawing and its scroll. So the whole
 * wire is replaced by values the harness seeds (`entry.js`) and functions that
 * do nothing. The name list is read off the imports of the components in the
 * `Log.svelte` closure (AssistantMessage / UserMessage / Work / MsgSlot /
 * MediaBand / Clamp), nothing more.
 */
import { writable } from "svelte/store"

const w = (v) => writable(v)
const noop = () => {}
const noop_p = async () => {}

// ── Log.svelte's own ────────────────────────────────────────────────
export const anchor = w(null)
export const assistant_name = w("")
export const busy = w(false)
export const current_id = w(null)
export const drawn = w([])
export const edges = w({ before: null, has_before: false, has_after: false })
export const error = w(null)
export const in_room = w(false)
export const room = w({ others: [], assistant: false, members: [] })
export const transcript = w("")

// ── the rows' own ───────────────────────────────────────────────────
export const landed = w(null)
export const people$ = w({ list: [] })
export const me$ = w("")

// ── the rest of the façade, so nothing a component touches is missing ──
export const conversations = w([])
export const sidebar_open = w(false)
export const settings_open = w(false)
export const current_title = w("")
export const drawer_tab = w("chats")
export const marks = w(new Set())
export const held = w([])
export const thinking = w("off")
export const attachments = w([])
export const uploading = w(false)
export const user_settings = w({})
export const answering = w(false)
export const composer_wait = w(false)
export const thinking_changed = w(false)
export const thinking_sent = w(false)

export const open_window = noop_p
export const close_window = noop
export const open_around = noop_p
export const stop = noop
export const enter_chat = noop
export const switch_chat = noop
export const load_people = noop
export const copy_export = noop
export const export_md = noop
export const search_chats = noop
export const open_settings = noop
export const close_settings = noop
export const new_chat = noop
export const delete_chat = noop
export const rename_chat = noop
export const set_room = noop
export const start_room = noop
export const show_list = noop
export const edit_user = noop
export const retry = noop
export const send = noop
export const send_again = noop
export const delete_message = noop
export const drop_owed = noop
export const set_thinking = noop
export const attach = noop
export const clear_attachments = noop
export const unattach = noop
export const conversations_arrived = noop
export const landed_at = noop
export const row_view = noop
export const messages = w([])
