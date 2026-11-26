#!/bin/sh
set -eu
printf '\033[?25l  \342\226\210\r\n'
printf '\327\251\327\234\327\225\327\235 \327\242\327\225\327\234\327\235\r\n\r\n'
printf '\033[8l\327\235\327\234\327\225\327\242 \327\235\327\225\327\234\327\251\r\n\033[8h\r\n'
printf '\330\263\331\204\330\247\331\205\r\n\r\n'
printf '\033[8l\331\205\330\247\331\204\330\263\r\n\033[8h\r\n'
printf '\033[2 k'
stty raw -echo
: > "$RTL_LOG.printed"
dd bs=1 count=3 of="$RTL_LOG.key" 2>/dev/null
stty sane
read -r _ || true
