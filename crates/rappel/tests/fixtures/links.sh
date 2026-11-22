#!/bin/sh
set -eu
: > "$LINKS_LOG.file"
printf '\033[?25l\033]8;;https://gnome.org\033\\gnome\033]8;;\033\\ www.gnome.org/x file://elsewhere/tmp/a\n'
printf 'file://localhost%s.file\n' "$LINKS_LOG"
: > "$LINKS_LOG.ready"
read -r _ || true
