set -eu
umask 077
src=${ZYME_SOURCE:-target/debug/wtn-zyme-source}
graph=$1
dir=$(dirname "$graph")
pin=$(shasum -a 256 "$graph" | cut -d' ' -f1)
run=${GITHUB_RUN_ID:-0}
attempt=${GITHUB_RUN_ATTEMPT:-1}
plan="$dir/plan.json"
gate="$dir/gate.json"
"$src" 7 "$graph" "$pin" >"$plan"
test -s "$plan"
set -- "$graph" "$plan" "$run" "$attempt"
samples="$dir/../plan-samples.json"
if [ -f "$samples" ]; then
    "$src" 10 "$@" "$samples" >"$dir/plan-observations.json"
    set -- "$@" "$pin" "$dir/plan-observations.json"
else
    test ! -e "$dir/plan-observations.json"
    set -- "$@" "$pin"
fi
"$src" 13 60 "$@" >"$gate"
