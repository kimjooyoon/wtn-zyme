set -eu
umask 077
src=${ZYME_SOURCE:-target/debug/wtn-zyme-source}
graph=$1
receipt=${2-}
dir=$(dirname "$graph")
pin=$(shasum -a 256 "$graph" | cut -d' ' -f1)
run=${GITHUB_RUN_ID:-0}
attempt=${GITHUB_RUN_ATTEMPT:-1}
plan="$dir/plan.json"
gate="$dir/gate.json"
"$src" 7 "$graph" "$pin" >"$plan"
test -s "$plan"
set -- "$graph" "$plan" "$run" "$attempt" "$pin"
samples="$dir/../plan-samples.json"
tmp=$(mktemp -d "${TMPDIR:-/tmp}/zyme-plan.XXXXXXXX")
trap 'rm -f "$tmp/samples" "$tmp/result"; rmdir "$tmp"' EXIT
if [ -n "$receipt" ]; then
    packed="$tmp/samples"
    if [ -f "$samples" ]; then
        "$src" 13 69 "$graph" "$run" "$attempt" "$receipt" "$samples" >"$packed"
    else
        "$src" 13 69 "$graph" "$run" "$attempt" "$receipt" >"$packed"
    fi
    samples=$packed
fi
if [ -f "$samples" ]; then
    "$src" 13 60 "$@" 10 "$samples" >"$tmp/result"
    {
        IFS= read -r observations
        IFS= read -r verdict
        if IFS= read -r extra || [ -n "$extra" ]; then exit 1; fi
        test -n "$observations" && test -n "$verdict" || exit 1
        printf '%s\n' "$observations" >"$dir/plan-observations.json"
        printf '%s\n' "$verdict" >"$gate"
    } <"$tmp/result"
else
    test ! -e "$dir/plan-observations.json"
    "$src" 13 60 "$@" >"$gate"
fi
