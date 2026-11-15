#!/bin/sh
set -eu
printf '\033[?25l\033[2J\033[H\342\226\210'
while [ ! -e "$RECOLOR" ]; do
    sleep 0.05
done
printf '\033[?2026h\033[H\033[38;2;255;0;0m\342\226\210'
: >"$RECOLOR.done"
read -r _ || true
