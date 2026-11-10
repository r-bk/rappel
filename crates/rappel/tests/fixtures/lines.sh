#!/bin/sh
set -eu
printf '\033[?25l\033[2J\033[H'
for _ in 1 2 3 4 5 6 7 8; do
    printf '\342\224\202\n'
done
read -r _ || true
