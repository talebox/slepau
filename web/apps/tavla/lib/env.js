// Touch keyboards can't Shift+Enter, so there Enter inserts a newline and
// sending happens via the visible Send button (standard chat-app UX).
export const touch = window.matchMedia("(hover: none) and (pointer: coarse)").matches
