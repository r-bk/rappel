#!/bin/sh
set -eu
printf '\033[?25l\033[2J\033[H\033]2;%s\007\342\226\210' 'Notes in vim'
read -r _ || true
