#!/bin/nu

# The index: what `source scripts/source.nu` puts in your shell.

# The families, plus the few commands that stand alone. `commands` is the
# index itself, listed last so the table reads naturally. The one-worders
# (up/down/status/dacru/deploy) are the daily drivers from daily.nu.
const FAMILIES = [dev stack fed build app nginx optics atlas release test check up down status dacru deploy load_env load_env_dev load_env_prod commands]

# Lane/test primitives — called by `app stack`, `test e2e`, `test fed`, `fed up`.
# A dev types the wrappers, not these. `commands --all` shows them.
const INTERNALS = [
	"stack up"
	"stack down"
	"fed join"
	"fed box up"
	"fed box down"
	"fed link up"
	"fed link down"
	"nginx start"
]

# The commands this repo's scripts give you — library helpers aside, and with
# lane/test primitives hidden unless `--all`. Entry points only by default.
# `commands nginx` filters; `help <command>` has the parameters.
export def commands [
	pattern?: string
	--all # also show lane/test primitives (the things `test fed`/`app stack` call)
]: nothing -> table {
	scope commands
	| where type == "custom" and (($it.name | split row " " | first) in $FAMILIES)
	| where $all or ($it.name not-in $INTERNALS)
	| select name description
	| where {|c| ($pattern | is-empty) or ([$c.name $c.description] | str join " " | str contains -i $pattern) }
	| sort-by name
}
