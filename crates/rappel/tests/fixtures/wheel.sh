#!/bin/sh
set -eu
printf '\033[?1000h\033[?1006h\033[?25l\342\226\210'
IFS= read -r typed || true
printf '%s\n' "$typed" > "$TYPED_LOG"
read -r _ || true
