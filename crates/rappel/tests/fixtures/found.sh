#!/bin/sh
set -eu
printf '\033[?25lneedle\none\ntwo\nneedle\nthree\nfour\nneedle\n'
i=0
while [ "$i" -lt 200 ]; do
    printf 'line %s\n' "$i"
    i=$((i + 1))
done
: > "$SEARCH_LOG.ready"
IFS= read -r typed || true
printf '%s\n' "$typed" > "$SEARCH_LOG"
read -r _ || true
