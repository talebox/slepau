#!/bin/sh
# cdp.mjs reads PIXELS_CHROME; file:// module scripts need this one flag.
exec /usr/bin/chromium --allow-file-access-from-files "$@"
