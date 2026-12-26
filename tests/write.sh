#!/bin/sh
set -eu
w=$1
z=target/release/wtn-zyme
d=$(mktemp -d)
trap 'rm -rf "$d"' EXIT
pack() { echo "$1" | "$z" p; }
reject() {
    code=$1; shift
    if "$z" x "$w" "$d" "$@" >"$d/result" 2>"$d/fault"; then exit 1; fi
    jq -e --argjson c "$code" '.[0]==$c' "$d/fault" >/dev/null
}
pack '[2,3,97,110,110,129,64]' >"$d/dep"
pack '[2,3,106,111,98,2,3,97,110,110,133,65]' >"$d/bid"
"$z" x "$w" "$d" ann deposit 1 1 1 seed <"$d/dep" >"$d/out"
cp "$d/market.deals" "$d/initial"
reject 19 ann deposit 1 1 1 seed <"$d/dep"
reject 7 ann offer:job 5 5 1 insufficient <"$d/bid"
reject 18 bob deposit 1 1 1 name <"$d/dep"
reject 18 ann offer:job 1 1 1 scope <"$d/dep"
reject 18 ann deposit 19 9 3 limit <fixtures/goal.z
reject 17 ann deposit 20 9 2 short <fixtures/goal.z
reject 17 ann deposit 20 1 64 unreachable <fixtures/goal.z
cmp "$d/market.deals" "$d/initial"
"$z" x "$w" "$d" ann deposit 20 9 3 goal <fixtures/goal.z >"$d/out"
cmp "$d/.zyme/goal.jsonl" "$d/out"
jq -se '[.[]|select(.[0]==2)|.[2]]==[9,17,21] and .[-1]==[5,2,21]' "$d/out" >/dev/null
reject 18 ann offer:other 5 5 1 wrong <"$d/bid"
reject 18 ann offer:job 5 4 1 cap <"$d/bid"
"$z" x "$w" "$d" ann offer:job 5 5 1 bid <"$d/bid" >"$d/out"
jq -se '.[-1]==[5,0,16]' "$d/out" >/dev/null
cp "$d/market.deals" "$d/after"
reject 21 ann offer:job 5 5 1 conflict <"$d/bid"
cmp "$d/market.deals" "$d/after"
printf 'balance ann\n' | "$w" "$d" snapshot - | jq -e '.has==16 and .held[0].claim=="job" and .held[0].reward==5' >/dev/null
pack '[18,128,35,3,7,0,2,3,97,110,110,129,64,3,2,0,128,48,49]' >"$d/branch"
reject 18 ann offer:job 1 1 2 nested <"$d/branch"
"$z" x "$w" "$d" ann deposit 1 1 2 branch <"$d/branch" >"$d/out"
jq -se '.[0][0]==3 and .[-1]==[5,1,17]' "$d/out" >/dev/null
"$z" x "$w" "$d" ann deposit 1 1 1 race <"$d/dep" >"$d/a" 2>"$d/ae" &
a=$!
"$z" x "$w" "$d" ann deposit 1 1 1 race <"$d/dep" >"$d/b" 2>"$d/be" &
b=$!
wins=0
if wait "$a"; then wins=$((wins+1)); fi
if wait "$b"; then wins=$((wins+1)); fi
test "$wins" = 1
cat "$d/ae" "$d/be" | jq -se '.==[[19,0]]' >/dev/null
printf 'balance ann\n' | "$w" "$d" snapshot - | jq -e '.has==18' >/dev/null
cat >"$d/interfere" <<'END'
#!/bin/sh
set -eu
if [ "$2" = add ]; then
    "$WTN" "$@"
    "$WTN" "$1" add deposit ann 1 >/dev/null
else
    exec "$WTN" "$@"
fi
END
chmod +x "$d/interfere"
export WTN="$w"
w="$d/interfere"
pack '[2,3,97,110,110,149,3,0,0,66]' >"$d/identity"
reject 20 ann deposit 3 1 3 interference <"$d/identity"
jq -se '[.[]|select(.[0]==2)]==[[2,0,20]]' "$d/.zyme/interference.jsonl" >/dev/null
w="$WTN"
cp "$d/market.deals" "$d/before-cap"
pack '[129,3,7,0,2,3,97,110,110,130,64,53]' >"$d/oversize"
reject 18 ann deposit 5 5 2 oversize <"$d/oversize"
pack '[129,3,12,0,130,3,7,0,2,3,97,110,110,129,64,53,53]' >"$d/expand"
reject 18 ann deposit 5 5 3 expand <"$d/expand"
cmp "$d/market.deals" "$d/before-cap"
pack '[130,3,12,0,129,3,7,0,2,3,97,110,110,129,64,53,53]' >"$d/shrink"
"$z" x "$w" "$d" ann deposit 5 5 3 shrink <"$d/shrink" >"$d/out"
jq -se '[.[]|select(.[0]==6)|.[2]]==[2,1] and .[-1]==[5,2,21]' "$d/out" >/dev/null
