#!/bin/sh
set -eu
printf '\033[?25l\033[2J\033[H\342\226\210\n'
: > "$STATUS_LOG.ready"
set -m
sh -c '
    wait_for() {
        while [ ! -e "$STATUS_LOG.$1" ]; do sleep 0.05; done
    }
    wait_for block
    printf "\033]7501;state=blocked:kind=permission:app=claude-code\007"
    wait_for fail
    printf "\033]7501;state=error:app=claude-code:msg=VGhlIHRlc3RzIGZhaWxlZA\007"
    wait_for done
    printf "\033]7501;state=done:app=claude-code\007\033]777;notify;Build;all green\007"
    read -r _ || true
'
