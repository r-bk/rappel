#!/bin/sh
set -eu
printf '\033[?25l\033[2J\033[H\342\226\210\n'
wait_for() {
    while [ ! -e "$MARKS_LOG.$1" ]; do sleep 0.05; done
}
printf '\033]9;4;2;50\033\\'
: > "$MARKS_LOG.ready"
wait_for clear
printf '\033]9;4;0\033\\'
read -r _ || true
