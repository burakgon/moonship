#!/bin/sh
# Codex for the flows of profiles (run.py's profiles=yes): its `app-server` tells what its plan has left; any other start
# is written down in $HOME/started, says so in its Terminal and waits.
if [ "$*" = app-server ]; then
    while IFS= read -r line; do
        case $line in
        *'"initialize"'*) echo '{"id":1,"result":{"userAgent":"stand-in"}}' ;;
        *'"account/rateLimits/read"'*)
            echo '{"id":2,"result":{"rateLimits":{"limitId":"codex","planType":"pro","primary":{"usedPercent":100,"windowDurationMins":10080,"resetsAt":1798750800},"secondary":null}}}' ;;
        esac
    done
    exit 0
fi
[ "$1" = app-server ] && exit 1
echo "codex $* | home ${CODEX_HOME:-none}" >>"$HOME/started"
echo "Stand-in Codex in a terminal: $*"
read -r line
