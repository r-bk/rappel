#!/bin/sh
set -eu
set -m
while [ ! -e "$RESTART_LOG.go" ]; do
    sleep 0.1
done
if [ -n "${RAPPEL:-}" ]; then
    "$RAPPEL" restart
fi
sh -c ': > "$RESTART_LOG.busy"; exec sleep 60'
