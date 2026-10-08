#!/usr/bin/env bash
# Revert proofs: break one rule, run its cell, put it back. Scratch only.
set -u
cd "$(dirname "$0")/../.." || exit 1

sub() { # sub <file> <old> <new>
	python3 - "$1" "$2" "$3" <<'PY'
import sys, pathlib
p = pathlib.Path(sys.argv[1])
s = p.read_text()
old, new = sys.argv[2], sys.argv[3]
assert old in s, f"NOT FOUND in {p}:\n{old!r}"
p.write_text(s.replace(old, new, 1))
PY
}

case_it() { # case_it <label> <file> <old> <new> <cmd...>
	local label="$1" file="$2" old="$3" new="$4"; shift 4
	cp "$file" "$file.revert.bak"
	sub "$file" "$old" "$new" || { echo "!! could not break $file"; mv "$file.revert.bak" "$file"; return; }
	echo "======== REVERT: $label"
	"$@" 2>&1 | grep -iE "panicked|assertion|not ok|^# (fail|pass)|FAILED|test result|expected|actual|error" | head -14
	mv "$file.revert.bak" "$file"
	echo
}

case_it "view::node_view answers a card nobody owns (gone lies)" \
	slepau/tavla/src/conversation/view.rs \
	'	ReplyView {
		node: key.to_string(),
		gone: true,' \
	'	ReplyView {
		node: key.to_string(),
		gone: false,' \
	cargo test -p tavla --lib a_message_key

case_it "the message face 307 forgets the message leg" \
	slepau/tavla/src/ends.rs \
	'format!("/app/tavla?c={id}&n={key}")' \
	'format!("/app/tavla?c={id}")' \
	cargo test -p tavla --lib a_message_key

case_it "a 3xx is no longer a hit (a redirect is Unsure)" \
	slepau/talebox/src/web/resolve.rs \
	's if s.is_success() || s.is_redirection() => Word::Hit,' \
	's if s.is_success() => Word::Hit,' \
	cargo test -p talebox --lib a_four_quint_id

case_it "node_in trusts any ?n= value" \
	web/apps/tavla/lib/link.js \
	'return value && is_node(value) ? value : null' \
	'return value || null' \
	node --test web/apps/tavla/link.test.js

case_it "a landing jumps without the room its key belongs to" \
	web/apps/tavla/lib/landing.js \
	'if (!key || !room_in(search)) return false' \
	'if (!key) return false' \
	node --test web/apps/tavla/landing.test.js

case_it "the card drops the reply bar's own rule" \
	web/apps/tavla/InlineMessage.svelte \
	'reply_said(view, { assistant_name: $assistant_name })' \
	'view' \
	node --test web/apps/tavla/card.test.js

case_it "the four-quint shape names no message kind" \
	web/common/utils/resolve.js \
	'4: ["media", "message"]' \
	'4: ["media"]' \
	node --test web/common/utils/resolve.test.js
