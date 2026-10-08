#!/bin/sh
# A `file://` page may not fetch its own sibling assets (the emoji trie the
# picker asks for) without this. The flag is the whole wrapper; chromium is
# the system package `web/e2e/pixels/cdp.mjs` already spawns, with
# `--remote-debugging-port=0` and a scratch profile under this harness.
exec /usr/bin/chromium --allow-file-access-from-files "$@"
