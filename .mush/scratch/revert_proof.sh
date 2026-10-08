#!/bin/sh
# Every new/changed cell, broken on purpose: the rule is edited, the test is
# shown red, and the file is put back. Prints the failing assertion only.
set -u
cd "$(dirname "$0")/../.." || exit 1
W=web

run() { # name, file, needle, replacement, testfile, what
	name=$1; file=$2; needle=$3; repl=$4; tf=$5; what=$6
	cp "$file" "$file.bak"
	perl -0pi -e "s/\Q$needle\E/$repl/" "$file" || { echo "$name: patch failed"; return; }
	if cmp -s "$file" "$file.bak"; then echo "$name: PATCH DID NOT APPLY"; cp "$file.bak" "$file"; rm "$file.bak"; return; fi
	echo "── $name: $what"
	( cd "$W" && node --test "$tf" 2>&1 ) | grep -E "^not ok|AssertionError|Expected values|expected:|actual:|message:" | head -6
	cp "$file.bak" "$file"; rm "$file.bak"
	cmp -s "$file" "$file.bak" 2>/dev/null
	echo "   (restored)"
}

run "floor" "$W/common/comps/emoji_search.js" \
	'export const MIN_QUERY = 3;' 'export const MIN_QUERY = 1;' \
	"common/comps/emoji_search.test.js" "the floor raised to 1"

run "cap" "$W/common/comps/emoji_search.js" \
	'hits.length > max ? hits.slice(0, max) : hits' 'hits.length > max ? hits : hits' \
	"common/comps/emoji_search.test.js" "the cap dropped"

run "read" "$W/common/comps/emoji_recent.js" \
	'return Array.isArray(list) ? list.filter((e) => typeof e === "string") : [];' \
	'return Array.isArray(list) ? list : [];' \
	"common/comps/emoji_recent.test.js" "non-strings kept"

run "push" "$W/common/comps/emoji_recent.js" \
	'return [emoji, ...list.filter((e) => e !== emoji)].slice(0, keep);' \
	'return [emoji, ...list].slice(0, keep);' \
	"common/comps/emoji_recent.test.js" "the repeat not moved"

run "words" "$W/common/comps/emoji_db/parse.js" \
	'const asked = words(query)' 'const asked = String(query ?? "").toLowerCase().split(/\s+/).filter(Boolean)' \
	"common/comps/emoji_db/parse.test.js" "the household tokenizer dropped"

run "land" "$W/common/comps/emoji_db/parse.js" \
	'const ids = [...lists[0]].filter((id) => lists.every((list) => list.has(id)))' \
	'const ids = [...new Set(lists.flatMap((l) => [...l]))]' \
	"common/comps/emoji_db/parse.test.js" "every-word-meets turned into a union"
