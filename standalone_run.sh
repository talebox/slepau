#!/bin/env sh
echo "Launching everything:"

HERE="$(cd "$(dirname "$0")" && pwd)"
PORT="${PORT:-8080}"

# Initializing DB_PATH_LOG (where every slepau will log to)
export DB_PATH_LOG="../vreji_db"
mkdir -p vreji_db media media_cache

sh -c "cd auth; URL='http://localhost:$PORT' SOCKET='0.0.0.0:4001' ./auth" &
sh -c "cd chunk; URL='http://localhost:$PORT' SOCKET='0.0.0.0:4002' ./chunk" &
sh -c "cd media; URL='http://localhost:$PORT' SOCKET='0.0.0.0:4003' ./media" &

sleep 1s

# The nginx prefix ships rendered (scripts/nginx.nu, `stack` flavor) with
# roots relative to it, so there is nothing to substitute here and no sudo:
# it listens on an unprivileged port.
echo ""
echo "	Talebox -> http://localhost:$PORT"
echo ""
nginx -p "$HERE/nginx" -c nginx.conf -g "daemon off;pid logs/nginx.pid;"

pkill -P $$
