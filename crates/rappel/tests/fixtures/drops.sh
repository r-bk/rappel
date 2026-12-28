#!/bin/sh
set -eu
stty raw -echo
pane=1
while ! mkdir "$DROPS_LOG.$pane" 2>/dev/null; do
    pane=$((pane + 1))
done
printf '\033[?25l\033[?2004h'
exec cat >"$DROPS_LOG.$pane/typed"
