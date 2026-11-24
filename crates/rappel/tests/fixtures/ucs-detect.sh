#!/bin/sh
"$UCS_DETECT" --no-terminal-test --no-final-summary --save-json "$UCS_REPORT"
echo $? >"$UCS_REPORT.part"
mv "$UCS_REPORT.part" "$UCS_REPORT.status"
read -r _ || true
