set -eu
umask 077
unset CDPATH
export LC_ALL=C
ci=$(cd "$(dirname "$0")" && pwd)
pin=$(jq -er '[.[]|select(.[:2]==["wtn","wtn"])|.[2]] |
  select(.==["e25740fe99f7447e15762a6a181f030563062232"])|.[0]' "$ci/peers.json")
case "$WTN" in /*) ;; *) WTN="$PWD/$WTN" ;; esac
case "$BRIDGE" in /*) ;; *) BRIDGE="$PWD/$BRIDGE" ;; esac
case "$ZYME" in /*) ;; *) ZYME="$PWD/$ZYME" ;; esac
test -x "$WTN" && test -x "$BRIDGE" && test -x "$ZYME" || exit 1
d=$(mktemp -d)
case "$d" in /*) ;; *) d="$PWD/$d" ;; esac
trap 'find "$d" -type f -delete; find "$d" -depth -type d -empty -delete' EXIT
trap 'exit 1' HUP INT TERM
cd "$d"
export TMPDIR="$d"
mkdir market
: >expected
isolated() {
    env -i HOME="$d" TMPDIR="$d" LC_ALL=C PATH=/usr/bin:/bin LINES_KEYS="$d/keys" \
        LINES_CACHE="$d/cache" "$@"
}
preserved() {
    cmp expected market/market.deals >&2
    test -f market/market.needs
    test ! -s market/market.needs
}
append() {
    isolated "$WTN" "$d/market" add - <"$1" >ack
    jq -se --argjson n "$(wc -l <"$1")" '.==[{added:$n}]' ack >/dev/null
    cat "$1" >>expected
    preserved
}
compare() {
    jq -er --arg k "$1" '.[$k]' frames >hex
    xxd -r -p hex >frame
    jq -nre -L "$ci" --arg k "$1" 'include "cycle-check"; plans[$k]|queries' >questions
    isolated "$WTN" "$d/market" snapshot - <questions >oracle
    preserved
    isolated "$BRIDGE" 77 "$d/market" <frame >actual
    preserved
    cmp oracle actual >&2
    if test "$1" = pages; then
        jq -se -L "$ci" --arg stage "$2" 'include "cycle-check"; pages($stage)' oracle >/dev/null
    fi
    sha=$(shasum -a 256 <oracle)
    jq -nce -L "$ci" --arg k "$1" --arg stage "$2" --arg hash "$sha" \
        --argjson frame_bytes "$(wc -c <frame)" --argjson query_bytes "$(wc -c <questions)" \
        --argjson stdout_bytes "$(wc -c <oracle)" --argjson n "$(wc -l <questions)" \
        --argjson rows "$(wc -l <oracle)" '
      include "cycle-check";
      plans[$k] as [$count,$p] | check($rows==$count and $n==$rows;"row count") |
      {case:$k,stage:$stage,period:($p|length),$rows,$frame_bytes,$query_bytes,$stdout_bytes,
       sha256:($hash|split(" ")[0])}' >>checks
}
jq -nce -L "$ci" 'include "cycle-check"; commands' >commands
isolated "$ZYME" 0 <commands >replies
jq -cse -L "$ci" 'include "cycle-check"; compiled' replies >frames
jq -nre -L "$ci" 'include "cycle-check"; seed' >seed
jq -nre -L "$ci" 'include "cycle-check"; revision' >revision
jq -nre -L "$ci" 'include "cycle-check"; fallback' >fallback
append seed
for name in one pages wide burst; do
    compare "$name" initial
done
jq -nre -L "$ci" 'include "cycle-check"; malformed' >bad
denied=0
while IFS= read -r sample; do
    printf '%s\n' "$sample" | xxd -r -p >invalid
    if isolated "$BRIDGE" 77 "$d/market" <invalid >refused 2>fault; then
        exit 1
    else
        test "$?" -eq 1
    fi
    test ! -s refused
    preserved
    denied=$((denied+1))
done <bad
jq -er '.pages' frames | xxd -r -p >frame
isolated "$BRIDGE" 77 "$d/market" 0 65535 <frame >ranged
for limits in "0 128" "1 65535" "5 4" "0 65536" "0" "0 65535 3"; do
    if isolated "$BRIDGE" 77 "$d/market" $limits <frame >refused 2>fault; then exit 1; fi
    test ! -s refused
    preserved
done
test "$(shasum -a 256 <ranged|cut -d' ' -f1)" = "$(jq -er 'select(.case=="pages")|.sha256' checks)"
append revision
compare pages appended
append fallback
compare pages native
jq -cseS -L "$ci" --argjson denied "$denied" --arg pin "$pin" '
  include "cycle-check";
  summary($denied;$pin)' checks
