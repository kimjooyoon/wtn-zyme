set -eu
umask 077
compile_source() {
    cargo build --quiet --locked --manifest-path source/Cargo.toml --target-dir target --bin wtn-zyme-source
}
if [ "$#" = 1 ] && [ "$1" = build ]; then compile_source; exit 0; fi
out=${1:-target/evidence/62.json}
mode=${2-}
case "$mode" in ''|original) ;; *) exit 2 ;; esac
base=$(git --no-replace-objects cat-file -p HEAD | awk '$1=="parent" && !p {p=$2} /^$/ {exit} END{print p}')
printf '%s\n' "$base" | grep -Eq '^[0-9a-f]{40}$'
if ! git --no-replace-objects rev-parse --verify HEAD^ >/dev/null 2>&1; then
    git fetch --quiet --no-tags --no-write-fetch-head --depth="${ZYME_DEPTH:-2}" https://github.com/kimjooyoon/wtn-zyme.git "$(git rev-parse HEAD)"
fi
test "$(git --no-replace-objects rev-parse HEAD^)" = "$base"
stage=$(sh ci/pair-root.sh)
trap 'rm -r "$stage"' EXIT
cargo test --quiet --locked --manifest-path source/Cargo.toml --target-dir target
compile_source
src=target/debug/wtn-zyme-source
"$src" 13 62 >"$stage/pins"
set -- .
while read -r slug repo sha; do
    set -- "$@" "$stage/$slug"
done <"$stage/pins"
measure() {
    k=$1
    label=$2
    shift 2
    if [ "${ZYME_QUEUE_TRACE:-}" = 1 ]; then
        sh ci/observe.sh "$k" "$label" "$stage/steps" "$@"
    else
        "$@"
    fi
}
measure 163 graph.peers sh ci/route.sh graph "$stage"
"$src" 2 "$@" >"$out" || { "$src" 13 62 "$out" "$(git rev-parse HEAD)"; exit 1; }
"$src" 13 62 "$out" "$(git rev-parse HEAD)"
if [ "$mode" = original ]; then
    measure 164 graph.pairs sh ci/ledger-pairs.sh "$stage" "$out" >"$stage/ledger-pairs.json"
    measure 165 graph.plan sh ci/plan.sh "$out" "$stage/ledger-pairs.json"
    dir=$(dirname "$out")
    forecast() {
        measure 180 ledger.forecast env ZYME_METER="${CARGO_TARGET_DIR:-$PWD/target}/release/examples/zyme-meter" \
        WTN="$stage/ledger-pair/verified/wtn" ZYME_BRIDGE="${CARGO_TARGET_DIR:-$PWD/target}/release/wtn-zyme-bridge" \
            "$src" 13 "$@" "$out" "${GITHUB_RUN_ID:-0}" "${GITHUB_RUN_ATTEMPT:-1}" 16 "$dir/plan-observations.json"
    }
    measure 179 ledger.review sh ci/review.sh "$stage/ledger-pair" >"$dir/review-cost.json"
    forecast 152 154 153 >"$stage/ordered"
    {
        IFS= read -r chain
        IFS= read -r control
        IFS= read -r ordered
        if IFS= read -r extra || [ -n "$extra" ]; then exit 1; fi
        test -n "$chain" && test -n "$control" && test -n "$ordered" || exit 1
        printf '%s\n' "$chain" >"$dir/forecast-chain.json"
        printf '%s\n' "$control" >"$dir/forecast-replies.json"
        printf '%s\n' "$ordered" >"$dir/forecast-order.json"
    } <"$stage/ordered"
else
    sh ci/plan.sh "$out"
fi
if [ "$mode" = original ]; then
    measure 166 graph.reference sh ci/original.sh "$stage" "$out" >"$stage/original"
    cp "$stage/resale" "$(dirname "$out")/resale.json"
    sh ci/resale-proof.sh >"$(dirname "$out")/resale-proof.json"
    sh ci/resale-record.sh "$(dirname "$out")" "$(git rev-parse HEAD)"
    "$src" 13 66 "$stage/original" >"$(dirname "$out")/original.json"
    measure 167 graph.external sh ci/external.sh "$stage" >"$(dirname "$out")/external.json"
fi
