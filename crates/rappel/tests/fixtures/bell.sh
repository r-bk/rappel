#!/bin/sh
set -eu
printf '\033[?25l\033[2J\033[H\342\226\210\n'
: > "$BELL_LOG.ready"
while [ ! -e "$BELL_LOG.ring" ]; do sleep 0.05; done
printf '\a'
read -r _ || true
