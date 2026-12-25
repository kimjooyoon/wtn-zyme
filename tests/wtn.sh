#!/bin/sh
set -eu
z=target/release/wtn-zyme
d=$(mktemp -d)
trap 'rm -rf "$d"' EXIT
"$1" "$d" add deposit ann 100 >/dev/null
"$z" s <fixtures/gate.z >"$d/q"
"$1" "$d" snapshot - <"$d/q" >"$d/a"
"$z" e fixtures/gate.z <"$d/a" >"$d/o"
test "$(cat "$d/o")" = '[[0,100],[1,[2,3,97,110,110,17,48]]]'
jq -c ".[1][1]" "$d/o" | "$z" p >"$d/next"
"$z" s <"$d/next" >"$d/q"
"$1" "$d" snapshot - <"$d/q" >"$d/a"
test "$("$z" e "$d/next" <"$d/a")" = '[[0,0]]'
