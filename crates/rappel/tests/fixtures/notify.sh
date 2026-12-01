#!/bin/sh
set -eu
printf '\033[?25l\033[2J\033[H\342\226\210\n'
if mkdir "$NOTIFY_LOG.first" 2>/dev/null; then
    while [ ! -e "$NOTIFY_LOG.shown" ]; do sleep 0.05; done
    printf '\033]9;dropped\033\\'
    : > "$NOTIFY_LOG.ready"
    while [ ! -e "$NOTIFY_LOG.bell" ]; do sleep 0.05; done
    printf '\a'
    while [ ! -e "$NOTIFY_LOG.post" ]; do sleep 0.05; done
    printf '\033]777;notify;Build;done; all green\033\\'
else
    : > "$NOTIFY_LOG.second"
fi
read -r _ || true
