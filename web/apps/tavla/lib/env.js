// Touch keyboards can't Shift+Enter, so there Enter inserts a newline and
// sending happens via the visible Send button (standard chat-app UX).
export const touch = window.matchMedia("(hover: none) and (pointer: coarse)").matches

/** Does this key stroke send a message? Enter does, and Shift+Enter is the
 *  platform's own newline — which a touch keyboard cannot spell, so there
 *  Enter inserts a newline and the visible Send button is the send. One rule
 *  for the composer and for the message's own edit box (`Composer.svelte`,
 *  `UserMessage.svelte`). */
export const sends_on_enter = (e) => e.key === "Enter" && !e.shiftKey && !touch
