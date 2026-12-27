set -eu
umask 077
unset CDPATH
export LC_ALL=C
ci=$(cd "$(dirname "$0")" && pwd)
source=$(jq -er '[.[]|select(.[:2]==["wtn","wtn"])|.[2]] |
    select(.==["d173af7cc451512a17f542ff5711a9ef209dc2e1"])|.[0]' "$ci/source.json")
case "$WTN" in /*) ;; *) WTN="$PWD/$WTN" ;; esac
case "$ZYME" in /*) ;; *) ZYME="$PWD/$ZYME" ;; esac
test -x "$WTN"
test -x "$ZYME"
d=$(mktemp -d)
case "$d" in /*) ;; *) d="$PWD/$d" ;; esac
trap 'find "$d" -type f -delete; find "$d" -depth -type d -empty -delete' EXIT
trap 'exit 1' HUP INT TERM
cd "$d"
export TMPDIR="$d"
mkdir market
: >market/market.needs
log=market/market.deals
: >"$log"
isolated_append() {
    env -i PATH=/usr/bin:/bin HOME="$d" TMPDIR="$d" LC_ALL=C LINES_CACHE="$d/cache" \
        LINES_KEYS="$d/keys" "$@"
}
ledger_hex() {
    od -An -tx1 -v "$1" | tr -d ' \n'
}
ledger_digest() {
    sum=$(shasum -a 256 <"$1")
    printf '%s\n' "${sum%% *}"
}
delivery_sample() {
    text=/dev/null
    if test "$2" = false; then text=body; fi
    jq -nce --arg id "$1" --argjson binary "$2" --arg hex "$(ledger_hex body)" \
        --arg sha "$(ledger_digest body)" --rawfile text "$text" \
        '{$id,$hex,$sha,value:(if $binary then {hex:$hex} else $text end)}' >>samples
}
printf '\377' >body
delivery_sample bin true
printf 'ff' >body
delivery_sample text false
printf '\015\012\000\377' >body
delivery_sample mixed true
printf '\000"\\\n\352\260\200' >body
delivery_sample escaped false
jq -rse '"deposit p 5000", (to_entries[] |
    "offer \(.value.id) p \(10+.key) sha256-\(.value.sha)", "prove \(.value.id) maker \(.value.hex)"),
    "offer copy p 17 sha256-\(.[0].sha)", "reuse copy maker bin"' samples >seed
jq -nre -L "$ci" 'include "append-oracle"; orders[] | "offer \(.id) p \(.reward)"' >batch
cp "$log" empty
isolated_append "$WTN" "$d/market" add - <seed >seed.reply
cp "$log" before
cmp seed before
isolated_append "$WTN" "$d/market" add - <batch >add.reply
cp "$log" after
cat before batch >expected
cmp expected after
pin=$(ledger_digest after)
jq -nre -L "$ci" --slurpfile samples samples 'include "append-oracle"; snapshots($samples)' >questions
read_snapshot() {
    isolated_append "$WTN" "$d/market" snapshot - <questions >"$1"
    cmp after "$log"
}
read_snapshot snapshot
jq -nce -L "$ci" --arg pin "$pin" --slurpfile samples samples \
    'include "append-oracle"; requests($samples;$pin)' >rpc
isolated_append "$WTN" "$d/market" mcp --as p <rpc >response
cmp after "$log"
printf 'offer staged p 5\noffer other p 8\noffer r0 p 9\n' >conflict
printf 'offer staged p 5\noffer bad p 8 ignored trailing fields\n' >suffix
reject_append() {
    if isolated_append "$WTN" "$d/market" add - <"$1" >"$2.reply"; then
        exit 1
    else
        test "$?" -eq 1
    fi
    cp "$log" "$2.image"
    cmp after "$2.image"
}
reject_append batch duplicate
reject_append conflict conflict
reject_append suffix suffix
read_snapshot replay
cmp snapshot replay
test ! -s market/market.needs
jq -nceS -L "$ci" --slurpfile samples samples --arg pin "$pin" \
    --arg empty "$(ledger_hex empty)" --arg seed "$(ledger_hex seed)" --arg old "$(ledger_hex before)" \
    --arg batch "$(ledger_hex batch)" --arg log "$(ledger_hex after)" \
    --arg duplicate "$(ledger_hex duplicate.image)" --arg conflict "$(ledger_hex conflict.image)" \
    --arg suffix "$(ledger_hex suffix.image)" --arg staged "$(ledger_hex conflict)" \
    --arg trailing "$(ledger_hex suffix)" --rawfile old_text before --rawfile input batch \
    --rawfile raw after --rawfile rejected suffix \
    --rawfile init seed.reply --rawfile added add.reply --rawfile again duplicate.reply \
    --rawfile failed conflict.reply --rawfile malformed suffix.reply \
    --rawfile response response --rawfile snapshot snapshot '
    include "append-oracle";
    $ARGS.named+{samples:$samples}|observed' >witness
jq -ce -L "$ci" 'include "append-oracle"; checks' witness >cases
jq -ce '[52,{call:"task",args:["run",.op,.args],remaining:8192,tokens:4096}]' cases >queries
isolated_append "$ZYME" 0 <queries >results
jq -nceS -L "$ci" --slurpfile cases cases --slurpfile results results \
    'include "append-oracle"; verified($cases;$results)' >proof
jq -ceS -L "$ci" --slurpfile proof proof --arg source "$source" \
    --arg wtn "$(ledger_digest witness)" --arg zyme "$(ledger_digest proof)" \
    'include "append-oracle"; summary($proof)+{source:$source,sha256:{ledger:.pin,$wtn,$zyme}}' witness
