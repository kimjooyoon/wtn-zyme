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
"$z" s <fixtures/capture.z >"$d/q"
"$1" "$d" snapshot - <"$d/q" >"$d/initial"
"$1" "$d" add deposit ann 17 >/dev/null
"$1" "$d" snapshot - <"$d/q" >"$d/final"
{
  od -An -tu1 -v fixtures/capture.z | jq -sc '[0,.]'
  jq -sc '[1,1,.]' "$d/initial"
  echo '[2,2,0]'
  jq -sc '[1,3,.]' "$d/final"
} | "$z" r >"$d/frames"
jq -se 'length==4 and .[0]==[0,1,["balance ann"]] and .[1][2][0][0]==1 and .[2]==[0,3,["balance ann"]] and .[3]==[1,4,[[0,17]]]' "$d/frames" >/dev/null
