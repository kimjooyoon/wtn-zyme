set -eu
umask 077
unset CDPATH
export LC_ALL=C
ci=$(cd "$(dirname "$0")" && pwd)
rev=$(jq -er --slurpfile peers "$ci/peers.json" '
  .target.rev as $rev | select($rev=="e25740fe99f7447e15762a6a181f030563062232" and
    [$peers[][]|select(.[:2]==["wtn","wtn"])|.[2]]==[$rev]) | $rev' "$ci/../abi.json")
case "${MATRIX_FOLD:-0}" in
    0) modes="71 73" ;;
    1) modes="71 73 75" ;;
    *) exit 1 ;;
esac
case "$WTN" in /*) ;; *) WTN="$PWD/$WTN" ;; esac
case "$BRIDGE" in /*) ;; *) BRIDGE="$PWD/$BRIDGE" ;; esac
test -x "$WTN"
test -x "$BRIDGE"
tmp=$(mktemp -d)
case "$tmp" in /*) ;; *) tmp="$PWD/$tmp" ;; esac
trap 'find "$tmp" -type f -delete; find "$tmp" -depth -type d -empty -delete' EXIT
trap 'exit 1' HUP INT TERM
cd "$tmp"
export TMPDIR="$tmp"
mkdir ledger
isolated() {
    env -i LC_ALL=C HOME="$tmp" TMPDIR="$tmp" LINES_CACHE="$tmp/cache" LINES_KEYS="$tmp/keys" \
        PATH=/usr/bin:/bin "$@"
}
digest() {
    value=$(shasum -a 256 <"$1")
    printf '%s\n' "$value" | cut -d' ' -f1
}
preserved() {
    cmp "$1" ledger/market.deals >&2
    test -f ledger/market.needs
    test ! -s ledger/market.needs
}
different() {
    status=0
    cmp -s "$1" "$2" || status=$?
    test "$status" = 1
}
snapshot() {
    isolated "$WTN" "$tmp/ledger" add - <"$1" >ack
    jq -se --argjson n "$(wc -l <"$1")" '.==[{added:$n}]' ack >/dev/null
    preserved "$2"
    isolated "$WTN" "$tmp/ledger" snapshot - <queries >"$3"
    preserved "$2"
    for mode in $modes; do
        isolated "$BRIDGE" "$mode" "$tmp/ledger" <queries >output
        preserved "$2"
        cmp "$3" output >&2
    done
}
jq -ner -L "$ci" 'include "read-matrix"; initial' >initial
jq -ner -L "$ci" 'include "read-matrix"; changes' >changes
jq -ner -L "$ci" 'include "read-matrix"; requests' >queries
cat initial changes >appended
snapshot initial initial before
snapshot changes appended after
sed '1s/^/ /' output >altered
different after altered
awk 'NR==1 {first=$0; next} NR==2 {print; print first; next} {print}' output >reordered
different after reordered
different after before
jq -nceS -L "$ci" --arg source "$rev" --arg modes "$modes" --rawfile queries queries --rawfile before before --rawfile after after \
    --arg input "$(digest queries)" --arg a "$(digest initial)" --arg b "$(digest appended)" \
    --arg x "$(digest before)" --arg y "$(digest after)" --argjson initial "$(wc -l <initial)" \
    --argjson added "$(wc -l <changes)" '
    include "read-matrix";
    check([$input,$a,$b,$x,$y]|all(test("^[0-9a-f]{64}$"));"digest") |
    matrix($queries;$before;$after;($modes|split(" ")|map(tonumber)))+{source:$source,events:[$initial,$added],
      controls:["whitespace","order","stale"],sha256:{queries:$input,ledger:[$a,$b],replies:[$x,$y]}}'
