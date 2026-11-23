#!/bin/sh
set -eu
printf '\033[?25l\360\237\230\200\342\235\244\357\270\217\n'
: > "$EMOJI_LOG.printed"
read -r _ || true
