#!/bin/sh
set -eu
printf '\033[?25l\033[2J\033[H'
i=0
while [ "$i" -lt 100 ]; do
    if [ "$i" -gt 0 ]; then
        printf '\n'
    fi
    if [ $((i % 2)) -eq 1 ]; then
        printf '\342\226\210'
    fi
    i=$((i + 1))
done
read -r _ || true
