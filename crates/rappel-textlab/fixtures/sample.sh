#!/bin/sh
set -eu
sample="$(dirname "$0")/sample.txt"
printf '\033[?25l\033[2J\033[H'
while IFS= read -r line; do
    case "$line" in
        "@b "*) printf '\033[1m%s\033[0m\n' "${line#@b }" ;;
        "@i "*) printf '\033[3m%s\033[0m\n' "${line#@i }" ;;
        *) printf '%s\n' "$line" ;;
    esac
done < "$sample"
read -r _ || true
printf '\033[?25h'
