set -eu
umask 077
out=${1:-target/evidence/62.json}
mode=${2-}
case "$mode" in ''|original) ;; *) exit 2 ;; esac
base=$(git --no-replace-objects cat-file -p HEAD | awk '$1=="parent" && !p {p=$2} /^$/ {exit} END{print p}')
printf '%s\n' "$base" | grep -Eq '^[0-9a-f]{40}$'
if ! git --no-replace-objects rev-parse --verify HEAD^ >/dev/null 2>&1; then
    git fetch --quiet --no-tags --no-write-fetch-head --depth="${ZYME_DEPTH:-2}" https://github.com/kimjooyoon/wtn-zyme.git "$(git rev-parse HEAD)"
fi
test "$(git --no-replace-objects rev-parse HEAD^)" = "$base"
stage=$(mktemp -d "${RUNNER_TEMP:-${TMPDIR:-/tmp}}/zyme-source.XXXXXXXX")
trap 'rm -r "$stage"' EXIT
cargo test --quiet --locked --manifest-path source/Cargo.toml --target-dir target
cargo build --quiet --locked --manifest-path source/Cargo.toml --target-dir target --bin wtn-zyme-source
src=target/debug/wtn-zyme-source
"$src" 13 62 >"$stage/pins"
set -- .
while read -r slug repo sha; do
    set -- "$@" "$stage/$slug"
done <"$stage/pins"
sh ci/route.sh graph "$stage"
"$src" 2 "$@" >"$out" || { "$src" 13 62 "$out" "$(git rev-parse HEAD)"; exit 1; }
"$src" 13 62 "$out" "$(git rev-parse HEAD)"
if [ "$mode" = original ]; then
    sh ci/ledger-pairs.sh "$stage" "$out" >"$stage/ledger-pairs.json"
    sh ci/plan.sh "$out" "$stage/ledger-pairs.json"
else
    sh ci/plan.sh "$out"
fi
if [ "$mode" = original ]; then
    sh ci/original.sh "$stage" "$out" >"$stage/original"
    cp "$stage/resale" "$(dirname "$out")/resale.json"
    sh ci/resale-proof.sh >"$(dirname "$out")/resale-proof.json"
    sh ci/resale-record.sh "$(dirname "$out")" "$(git rev-parse HEAD)"
    "$src" 13 66 "$stage/original" >"$(dirname "$out")/original.json"
    sh ci/external.sh "$stage" >"$(dirname "$out")/external.json"
fi
