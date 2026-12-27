set -eu
umask 077
unset CDPATH
export LC_ALL=C
test "$#" = 0
ci=$(cd "$(dirname "$0")" && pwd)
pin=$(jq -er '[.[]|select(.[:2]==["wtn","wtn"])|.[2]] |
    select(.==["e25740fe99f7447e15762a6a181f030563062232"])|.[0]' "$ci/peers.json")
case "$WTN" in /*) ;; *) WTN="$PWD/$WTN" ;; esac
case "$BRIDGE" in /*) ;; *) BRIDGE="$PWD/$BRIDGE" ;; esac
case "$ZYME" in /*) ;; *) ZYME="$PWD/$ZYME" ;; esac
for bin in "$WTN" "$BRIDGE" "$ZYME"; do test -f "$bin"; test -x "$bin"; done
d=$(mktemp -d "${TMPDIR:-/tmp}/zyme-period.XXXXXXXX")
case "$d" in /*) ;; *) d="$PWD/$d" ;; esac
trap 'rm -r -- "$d"' EXIT
trap 'exit 1' HUP INT TERM
cd "$d"
export TMPDIR="$d"
mkdir market
: >expected
isolated() {
    env -i HOME="$d" TMPDIR="$d" LC_ALL=C PATH=/usr/bin:/bin LINES_KEYS="$d/keys" \
        LINES_CACHE="$d/cache" "$@"
}
bytes() {
    count=$(wc -c <"$1")
    printf '%s\n' "$((count))"
}
digest() {
    sum=$(shasum -a 256 <"$1")
    printf '%s\n' "${sum%% *}"
}
preserved() {
    cmp -s expected market/market.deals
    test -f market/market.needs
    test ! -s market/market.needs
}
append() {
    isolated "$WTN" "$d/market" add - <"$1" >ack
    jq -se --argjson n "$(wc -l <"$1")" '.==[{added:$n}]' ack >/dev/null
    cat "$1" >>expected
    preserved
}
refuse() {
    input=$1
    shift
    test -f "$input"
    if isolated "$BRIDGE" "$@" <"$input" >refused 2>fault; then exit 1; else test "$?" -eq 1; fi
    test ! -s refused
    preserved
    rejected=$((rejected+1))
}
expand() {
    limit=$(bytes "$3")
    test "$limit" -le 8388608
    isolated "$BRIDGE" 99 "$1" "$2" "$limit" <wire >actual
    preserved
    cmp -s "$3" actual
    refuse wire 99 "$1" "$2" "$((limit-1))"
}
compare() {
    jq -er --arg k "$1" '.jobs[$k]|@tsv' frames >job
    read -r mode rows period hex header <job
    printf '%s\n' "$hex" | xxd -r -p >frame
    jq -nre -L "$ci" --arg k "$1" 'include "period-check"; period_queries($k)' >questions
    test "$(wc -l <questions)" -eq "$rows"
    isolated "$WTN" "$d/market" snapshot - <questions >oracle
    preserved
    test "$(wc -l <oracle)" -eq "$rows"
    isolated "$BRIDGE" "$mode" "$d/market" <frame >wire
    preserved
    if [ "$mode" = 77 ]; then
        cmp -s oracle wire
        refuse frame 98 "$d/market"
    else
        printf '%s\n' "$header" | xxd -r -p >packed
        head -n "$period" oracle >>packed
        cmp -s packed wire
        expand 0 "$rows" oracle
        sed -n "${period},$((period+2))p" oracle >window
        expand "$((period-1))" 3 window
        tail -n 1 oracle >last
        expand "$((rows-1))" 1 last
    fi
    if [ "$1" = pages ]; then
        jq -se -L "$ci" --arg stage "$2" 'include "cycle-check"; pages($stage)' oracle >/dev/null
        isolated "$BRIDGE" 98 "$d/market" 0 65535 <frame >scoped
        preserved
        cmp -s wire scoped
        if [ "$2" = initial ]; then
            printf '62%s\n' "${hex#4d}" | xxd -r -p >wrong-tag
            refuse wrong-tag 98 "$d/market"
            for scope in "0 128" "1 65535" "5 4" "0 65536" "0" "0 65535 3"; do
                refuse frame 98 "$d/market" $scope
            done
        fi
    fi
    jq -nce --arg k "$1" --arg stage "$2" --argjson rows "$rows" --argjson period "$period" \
        --argjson mode "$mode" --argjson stdout_bytes "$(bytes oracle)" --argjson wire_bytes "$(bytes wire)" \
        --arg sha256 "$(digest oracle)" --arg wire_sha256 "$(digest wire)" \
        '{case:$k,$stage,$rows,$period,$mode,$stdout_bytes,$wire_bytes,$sha256,$wire_sha256}' >>checks
}
jq -nce -L "$ci" 'include "period-check"; requests' >commands
isolated "$ZYME" 0 <commands >replies
jq -cse -L "$ci" 'include "period-check"; frames' replies >frames
rejected=$(jq -er .compiler_rejected frames)
jq -nre -L "$ci" 'include "cycle-check"; seed' >seed
jq -nre -L "$ci" 'include "cycle-check"; revision' >revision
jq -nre -L "$ci" 'include "cycle-check"; fallback' >fallback
append seed
jq -er '.jobs|keys_unsorted[]' frames >names
while IFS= read -r name; do compare "$name" initial; done <names
jq -nre -L "$ci" 'include "cycle-check"; malformed' >invalid
while IFS= read -r sample; do
    printf '%s\n' "$sample" | xxd -r -p >bad
    refuse bad 98 "$d/market"
done <invalid
append revision
compare pages appended
append fallback
compare pages native
jq -nre -L "$ci" 'include "period-check"; bad_responses' >invalid
while IFS= read -r sample; do
    printf '%s\n' "$sample" | xxd -r -p >bad
    refuse bad 99 0 1 8388608
done <invalid
printf '\142\001\004\000\001' >header
printf '\173\175\n' >minimal
printf '\173\200\377\175\n' >opaque
cat header minimal opaque >wire
cat opaque minimal >window
expand 3 2 window
isolated "$BRIDGE" 99 0 1 8388608 <wire >actual
preserved
cmp -s minimal actual
for args in "0 1" "0 1 3 0" "-1 1 3" "0 -1 3" "0 0 3" "5 1 3" "4 2 8" "0 6 99" \
    "0 1 0" "0 1 8388609" "18446744073709551615 1 3" "1 18446744073709551615 8"; do
    refuse wire 99 $args
done
refuse wire 99 "$d/market" 0 1 3
cat header minimal >wire
jq -nr '"{"+("x"*16382)+"}"' >>wire
refuse wire 99 0 1 3
printf '\142\001\377\377\377' >wire
jq -nr '("{"+("x"*16381)+"}") as $row | range(256) | $row' >body
cat body >>wire
test "$(bytes wire)" -eq 4194309
cat body body >window
expand 65024 512 window
refuse wire 99 0 513 8388608
printf '\000' >>wire
refuse wire 99 0 1 16384
jq -cse -L "$ci" --arg source "$pin" --argjson denied "$rejected" --slurpfile spec "$ci/../src/checks/graph.json" '
    include "period-check"; result($source;$denied;$spec[0].cycle.controls)' checks >report
test "$(bytes report)" -le 4096
cat report
