#!/bin/sh
set -eu
printf '\033]2;%s\007' "$1"
