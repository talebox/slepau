#!/bin/sh
# chromium, with file:// module loading allowed (CDP launches a file:// page
# whose ES modules Chrome otherwise blocks on CORS from origin "null").
exec /usr/bin/chromium --allow-file-access-from-files "$@"
