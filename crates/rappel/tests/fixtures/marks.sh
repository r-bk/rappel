#!/bin/sh
set -eu
printf '\033[?25l\033[2J\033[H\342\226\210\n'
wait_for() {
    while [ ! -e "$MARKS_LOG.$1" ]; do sleep 0.05; done
}
if mkdir "$MARKS_LOG.first" 2>/dev/null; then
    printf '\033]9;4;2;50\033\\'
    : > "$MARKS_LOG.ready"
    wait_for clear
    printf '\033]9;4;0\033\\'
    if [ -e "$MARKS_LOG.status" ]; then
        wait_for block
        set -m
        sh -c 'printf "\033]7501;state=blocked:kind=permission\007"
            while [ ! -e "$MARKS_LOG.answer" ]; do sleep 0.05; done'
        set +m
        printf 'prompt\n'
    fi
    if [ -e "$MARKS_LOG.spin" ]; then
        set -m
        sh -c 'printf "\033]7501;state=working\007"
            while [ ! -e "$MARKS_LOG.rest" ]; do sleep 0.05; done'
        set +m
        printf 'rested\n'
        : > "$MARKS_LOG.rested"
    fi
    if [ -e "$MARKS_LOG.agent" ]; then
        : > "$MARKS_LOG.cleared"
        wait_for claude
        set -m
        sh -c 'printf "\033]7501;state=idle:app=claude-code\007"
            while [ ! -e "$MARKS_LOG.quit" ]; do sleep 0.05; done'
        set +m
        printf '\033[m'
        : > "$MARKS_LOG.quitted"
    fi
    wait_for bell
    printf '\a'
    : > "$MARKS_LOG.rang"
elif mkdir "$MARKS_LOG.second" 2>/dev/null; then
    wait_for print
    printf 'printed\n'
    : > "$MARKS_LOG.printed"
else
    sleep 0.5
    printf 'restored\n'
    : > "$MARKS_LOG.restored.$$"
fi
read -r _ || true
