#!/bin/sh
set -eu
while [ ! -e "$TABS_LOG.go" ]; do
    sleep 0.1
done
