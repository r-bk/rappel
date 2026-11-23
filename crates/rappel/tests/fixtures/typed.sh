#!/bin/sh
set -eu
: > "$TYPED_LOG.ready"
IFS= read -r typed || true
printf '%s\n' "$typed" > "$TYPED_LOG"
printf '\033[?25lcaf\303\251\n'
: > "$TYPED_LOG.printed"
read -r _ || true
