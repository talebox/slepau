/**
 * Chat state against tavla — all of it — as one module. The island's callers
 * import *this* file, exactly as they always have; the state itself lives in
 * `store/`, split by the seam it was always made of:
 *
 *   - `store/views.js` — the wire and every view off it: the socket, the boot
 *     cache, the four device rules (`lib/sync.js`), the conversation list, the
 *     transcript, search, a lone message (`node_view`), the export and the
 *     tab's own voice;
 *   - `store/room.js` — who is in the conversation, its names and faces, the
 *     read watermark, the room's held set (`armed$`) and the way between chats;
 *   - `store/effort.js` — the header's level and what a first POST asks;
 *   - `store/tray.js` — the composer's files;
 *   - `store/panels.js` — the picker standing over the chat, and the one
 *     history entry the phone's back closes it by;
 *   - `store/turns.js` — the send, the offline queue and the message acts;
 *   - `store/errors.js` — the toast, one sentence per conversation.
 *
 * Every export below is the same instance it was when this was 902 lines: a
 * store written once, read everywhere. Nothing else in the app moves.
 *
 * No cycle runs through here: `store/views.js` never imports `store/room.js`,
 * and the tab's notice voice is wired from the rooms with `switch_chat` handed
 * in as a callback (`views.js::notices`).
 */
export {
	anchor,
	busy,
	close_window,
	conversations,
	conversations_arrived,
	copy_export,
	current_id,
	drawn,
	edges,
	export_md,
	grow_window,
	held,
	landed,
	messages,
	node_view,
	open_around,
	open_window,
	search_chats,
	transcript,
} from "./store/views.js"

export {
	answering,
	close_settings,
	composer_wait,
	current_title,
	delete_chat,
	drawer_tab,
	enter_chat,
	in_room,
	load_people,
	marks,
	me$,
	new_chat,
	open_settings,
	people$,
	rename_chat,
	room,
	row_view,
	set_room,
	settings_open,
	shown_room,
	show_list,
	sidebar_open,
	start_room,
	switch_chat,
} from "./store/room.js"

export {
	assistant_name,
	set_thinking,
	thinking,
	thinking_changed,
	thinking_sent,
	user_settings,
} from "./store/effort.js"

export {
	attach,
	attach_records,
	attachments,
	clear_attachments,
	reorder_attachments,
	restore_attachments,
	unattach,
	uploading,
} from "./store/tray.js"

export {
	delete_message,
	drop_owed,
	edit_user,
	retry,
	send,
	send_again,
	stop,
} from "./store/turns.js"

export {
	close_panel,
	open_panel,
	panel$,
	pop_panel,
} from "./store/panels.js"

export { error } from "./store/errors.js"
