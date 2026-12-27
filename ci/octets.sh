set -eu
umask 077
unset CDPATH
export LC_ALL=C
ci=$(cd "$(dirname "$0")" && pwd)
source=$(jq -er '[.[]|select(.[0]=="wtn" and .[1]=="wtn")|.[2]] |
    select(.==["d173af7cc451512a17f542ff5711a9ef209dc2e1"])|.[0]' "$ci/source.json")
case "$WTN" in /*) ;; *) WTN="$PWD/$WTN" ;; esac
case "$ZYME" in /*) ;; *) ZYME="$PWD/$ZYME" ;; esac
test -x "$WTN"
test -x "$ZYME"
d=$(mktemp -d)
trap 'find "$d" -type f -delete; find "$d" -depth -type d -empty -delete' EXIT
trap 'exit 1' HUP INT TERM
case "$d" in /*) ;; *) d="$PWD/$d" ;; esac
cd "$d"
export TMPDIR="$d"
run_isolated() {
    env -i LC_ALL=C HOME="$d" TMPDIR="$d" LINES_CACHE="$d/cache" LINES_KEYS="$d/keys" \
        PATH=/usr/bin:/bin "$@"
}
octets_digest() {
    sum=$(shasum -a 256 <"$1")
    printf '%s\n' "${sum%% *}"
}
printf 'deposit p 100\ndeposit b 100\n' >market.deals
: >market.needs
: >bodies
append_delivery() {
    size=$(wc -c <raw)
    at=$(wc -c <bodies)
    sha=$(octets_digest raw)
    hex=$(od -An -tx1 -v raw | tr -d ' \n')
    text=/dev/null
    if test "$3" = false; then text=raw; fi
    jq -nce --arg id "$1" --arg payer "$2" --argjson binary "$3" --argjson size "$size" \
        --argjson at "$at" --arg sha "$sha" --arg hex "$hex" --rawfile text "$text" '
        select($size>0 and $size<=4096 and ($hex|length)==2*$size) |
        {$id,$payer,$binary,$size,$at,$sha,$hex,$text}' >>rows
    printf 'offer %s %s 10 sha256-%s\nprove %s maker %s\n' "$1" "$2" "$sha" "$1" "$hex" >>market.deals
    cat raw >>bodies
}
printf '\377' >raw
append_delivery private b true
append_delivery bin p true
printf 'ff' >raw
append_delivery text p false
printf '\000\t\n"\\\352\260\200' >raw
append_delivery escaped p false
printf '\300\200\000' >raw
append_delivery invalid p true
printf '%04096d' 0 | tr '0' '\377' >raw
append_delivery limit p true
pin=$(octets_digest market.deals)
run_checks() {
    jq -ce '[52,{call:"task",args:["run",.op,.args],tokens:4096,remaining:8192}]' jobs >queries
    run_isolated "$ZYME" 0 <queries >replies
    jq -nceS -L "$ci" --slurpfile jobs jobs --slurpfile replies replies \
        'include "octets"; verify($jobs;$replies)' >"$1"
}
jq -nce -L "$ci" --slurpfile rows rows --arg pin "$pin" 'include "octets"; setup($rows;$pin)' >jobs
run_checks plans
for version in 2025-11-25 2026-07-28; do
    jq -nce -L "$ci" --arg v "$version" --slurpfile plans plans \
        'include "octets"; rpc($v;$plans)' >requests
    for who in p maker anonymous; do
        set --
        if test "$who" != anonymous; then set -- --as "$who"; fi
        run_isolated "$WTN" "$d" mcp "$@" <requests >answers
        jq -nceS -L "$ci" --arg v "$version" --arg who "$who" --arg pin "$pin" \
            --slurpfile rows rows --slurpfile q requests --slurpfile a answers \
            'include "octets"; witness($v;$who;$pin;$rows;$q;$a)' >>seen
        jq -ceS --arg v "$version" --arg who "$who" '
            [$v,$who,.id,.result.structuredContent,.result.isError==true,.result.resultType]' answers >>oracle
        test "$(octets_digest market.deals)" = "$pin"
        test ! -s market.needs
    done
done
jq -ce -L "$ci" 'include "octets"; compare(.)' seen >jobs
run_checks decisions
jq -ce -L "$ci" --slurpfile verified decisions 'include "octets"; join_results(.;$verified)' seen >jobs
run_checks joined
cat plans decisions joined >proof
jq -nceS -L "$ci" --slurpfile seen seen --slurpfile proof proof --arg source "$source" \
    --arg ledger "$pin" --arg wtn "$(octets_digest oracle)" --arg zyme "$(octets_digest proof)" '
    include "octets";
    check([$ledger,$wtn,$zyme]|all(test("^[0-9a-f]{64}$"));"digest") |
    report($seen;$proof)+{source:$source,sha256:{$ledger,$wtn,$zyme}}'
