set -eu
umask 077
sh ci/route_test.sh
out=target/evidence
mkdir -p "$out"
head=$(git rev-parse HEAD)
base=${ZYME_VERIFIED:-}
case "$base" in *[!a-f0-9]*|'') base='' ;; esac
set -- src .cargo Cargo.toml Cargo.lock abi.json protocol.json context.json std.json \
    proof/Machine.lean proof/Validation.lean proof/Wire.lean proof/Closure.lean \
    streams ecosystem/jobs.json ecosystem/modules.json ecosystem/protocol.json \
    ecosystem/equivalence/Cargo.toml ecosystem/equivalence/Cargo.lock ecosystem/equivalence/replay.rs \
    ecosystem/equivalence/cases.json ecosystem/equivalence/protocol.json ecosystem/equivalence/receipts.json \
    examples/evidence proof/pattern tests/pattern.rs tests/impact.rs ci .github/workflows/2.yml
jq -er '.[]' ci/reads.json >"$out/inputs"
while IFS= read -r file; do set -- "$@" "$file"; done <"$out/inputs"
rm "$out/inputs"
if [ "${#base}" = 40 ] &&
    (git cat-file -e "$base^{commit}" 2>/dev/null || git fetch --quiet --no-tags --depth=1 origin "$base") &&
    git diff --quiet "$base" HEAD -- "$@"; then
    jq -nc --arg a "$base" --arg b "$head" '[$a,$b,"unaffected"]' >"$out/36.json"
    exit 0
fi
if [ ! -e ../wtn ]; then sh ci/native.sh sources; fi
sh ci/native.sh verify
export ZYME="$PWD/target/debug/wtn-zyme" WTN="$PWD/target/debug/wtn" ZYME_ADAPTERS="$PWD/target/debug"
cargo build --locked --bin wtn-zyme --example evidence
cargo build --locked --manifest-path ../wtn/Cargo.toml --target-dir "$PWD/target" --bin wtn
cargo build --locked --manifest-path ecosystem/equivalence/Cargo.toml --target-dir "$PWD/target" --bin zyme-replay
sh ci/arm.sh bin "$WTN"
sh ci/arm.sh bin "$ZYME_ADAPTERS/zyme-replay"
sh ci/arm.sh >"$out/21.json"
target/debug/examples/evidence 52 "$ZYME" >"$out/59.json"
jq -ce 'select(.cases==6240 and .charged+.empty==.cases)|[.sizes,.cases,.charged,.digest]' "$out/59.json"
target/debug/examples/evidence 16 replay >"$out/16.json"
GITHUB_SHA="$head" sh ci/impact.sh "$out"
jq -ce --arg revision "$head" 'select(.[0]==60 and .[2][1][0]==$revision)|.[2][5][]|select(.[0]==192 and .[1]==190 and .[2]>0 and .[3]>0 and .[4]>0 and .[5]>0)' "$out/35.json"
