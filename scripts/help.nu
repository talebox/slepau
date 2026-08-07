#!/bin/nu

# The index: what `source scripts/source.nu` puts in your shell.

# The families, plus the few commands that stand alone.
const FAMILIES = [dev stack fed build app nginx release test check load_env load_env_dev load_env_prod slepau_commands]

# The commands this repo's scripts give you — library helpers aside.
# `slepau_commands nginx` filters; `help <command>` has the parameters.
export def slepau_commands [pattern?: string]: nothing -> table {
	scope commands
	| where type == "custom" and (($it.name | split row " " | first) in $FAMILIES)
	| select name description
	| where {|c| ($pattern | is-empty) or ([$c.name $c.description] | str join " " | str contains -i $pattern) }
	| sort-by name
}
