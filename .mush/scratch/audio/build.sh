#!/bin/sh
# Build just the Audio room into .mush/scratch/audio/dist with the repo's own
# parcel, via a throwaway target (parcel needs the entry inside its project).
set -e
ROOT=/home/rubend/p/talebox/.mush/wt/371
cd "$ROOT"
cp web/package.json .mush/scratch/package.json.bak
cat > web/apps/play/harness_audio.html <<'EOF'
<!doctype html>
<html lang="en">
<head>
	<meta charset="UTF-8">
	<meta name="viewport" content="width=device-width, initial-scale=1.0" />
	<link rel="stylesheet" href="npm:@styles/water.css">
	<link rel="stylesheet" href="npm:@styles/index.css">
</head>
<body>
	<div id="app"></div>
	<script type="module">
		import Audio from "./Audio.svelte"
		new Audio({ target: document.getElementById("app") })
	</script>
</body>
</html>
EOF
python3 - <<'PY'
import json
p="web/package.json"
d=json.load(open(p))
d["targets"]["audioharness"]={"source":"apps/play/harness_audio.html","distDir":"../.mush/scratch/audio/dist","publicUrl":"."}
json.dump(d,open(p,"w"),indent=2); open(p,"a").write("\n")
PY
trap 'rm -f "$ROOT/web/apps/play/harness_audio.html"; cp "$ROOT/.mush/scratch/package.json.bak" "$ROOT/web/package.json"' EXIT
cd "$ROOT/web" && npx parcel build --target audioharness 2>&1 | tail -3
