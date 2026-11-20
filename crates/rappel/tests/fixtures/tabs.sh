#!/bin/sh
set -eu
printf '%s %s\n' "$PPID" "$PWD" >>"$TABS_LOG"
