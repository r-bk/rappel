#!/bin/sh
set -eu
stty raw -echo
printf '\033[?996n\033[?2031h'
exec cat >"$SCHEMES"
