#!/bin/sh
set -eu
printf '\033]52;c;%s\007' "$(printf 'copied by a program' | base64)"
