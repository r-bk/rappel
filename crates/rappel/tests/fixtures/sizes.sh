#!/bin/sh
trap 'stty size >>"$SIZES"' WINCH
stty size >"$SIZES"
while :; do
    sleep 1 &
    wait $!
done
