#!/bin/sh
set -eu
stty raw -echo
printf '\033[?25l\342\226\210'
exec cat > "$TYPED_LOG"
