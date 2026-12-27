set -eu
umask 077
out=${1:-target/evidence/62.json}
mode=${2-}
case "$mode" in ''|original) ;; *) exit 2 ;; esac
base=$(git --no-replace-objects cat-file -p HEAD | awk '$1=="parent" && !p {p=$2} /^$/ {exit} END{print p}')
printf '%s\n' "$base" | grep -Eq '^[0-9a-f]{40}$'
if ! git --no-replace-objects rev-parse --verify HEAD^ >/dev/null 2>&1; then
    git fetch --quiet --no-tags --no-write-fetch-head --depth=2 https://github.com/kimjooyoon/wtn-zyme.git "$(git rev-parse HEAD)"
fi
test "$(git --no-replace-objects rev-parse HEAD^)" = "$base"
stage=$(mktemp -d "${RUNNER_TEMP:-${TMPDIR:-/tmp}}/zyme-source.XXXXXXXX")
trap 'rm -r "$stage"' EXIT
jq -er 'select(length>0 and length<=16 and (map(.[0])|unique|length)==length) |
    .[]|select(length==3 and all(.[:2][];test("^[a-z][a-z0-9-]*$")) and (.[2]|test("^[0-9a-f]{40}$"))) | @tsv' ci/source.json >"$stage/pins"
test "$(wc -l <"$stage/pins" | tr -d ' ')" = "$(jq length ci/source.json)"
set -- .
ids=''
while read -r slug repo sha; do
    dir="$stage/$slug"
    set -- "$@" "$dir"
    (
        git init -q "$dir"
        git -C "$dir" fetch -q --no-tags --depth=1 "https://github.com/kimjooyoon/$repo.git" "$sha"
        test "$(git -C "$dir" rev-parse FETCH_HEAD)" = "$sha"
        git -C "$dir" update-ref HEAD "$sha"
    ) &
    ids="$ids $!"
done <"$stage/pins"
status=0
for id in $ids; do wait "$id" || status=1; done
test "$status" = 0
cargo test --quiet --locked --manifest-path source/Cargo.toml --target-dir target
cargo build --quiet --locked --manifest-path source/Cargo.toml --target-dir target
target/debug/wtn-zyme-source 2 "$@" >"$out" || { jq -c '.hold[:10]' "$out"; exit 1; }
jq -ce --slurpfile pins ci/source.json --arg head "$(git rev-parse HEAD)" '
    .repo as $r |select(.ok and .v==1 and .limit==400 and .hold==[] and
       $r["wtn-zyme"][0]==$head and all($pins[0][]; $r[.[0]][0]==.[2])) |
    [.epoch,.repo,(.edges|length),(.copies|length),(.review|length),(.unresolved|length)]' "$out"
sh ci/plan.sh "$out"
if [ "$mode" = original ]; then
    sh ci/original.sh "$stage" >"$stage/original"
    cp "$stage/resale" "$(dirname "$out")/resale.json"
    sh ci/resale-proof.sh >"$(dirname "$out")/resale-proof.json"
    sh ci/resale-record.sh "$(dirname "$out")" "$(git rev-parse HEAD)"
    jq -cse --slurpfile spec ci/bulk.json 'select(.==[$spec[0].original])|.[0]' "$stage/original" >"$(dirname "$out")/original.json"
    sh ci/external.sh "$stage" >"$(dirname "$out")/external.json"
fi
