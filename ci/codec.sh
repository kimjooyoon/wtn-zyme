set -eu
umask 077
out=target/evidence
mkdir -p "$out"
pin=$(jq -er '.host.current|select(test("^[0-9a-f]{40}$"))' proof/induction/repack/scope.json)
if ! git --no-replace-objects cat-file -e "$pin^{commit}" 2>/dev/null; then
    git fetch --quiet --no-tags --no-write-fetch-head --depth=1 origin "$pin"
fi
test "$(git --no-replace-objects rev-parse "$pin^{commit}")" = "$pin"
git diff --exit-code "$pin" HEAD -- ci/peers.json Cargo.lock ecosystem/equivalence/Cargo.lock
sh ci/native.sh stores
host=$(sh ci/arm.sh target)
cargo fetch --locked --target "$host" --manifest-path ecosystem/equivalence/Cargo.toml
export CARGO_TARGET_DIR="$PWD/target"
base="$CARGO_TARGET_DIR/proof-replay-$pin"
export ZYME="$base/debug/wtn-zyme"
cargo build --locked --target-dir "$base" --bin wtn-zyme
sh ci/arm.sh >"$out/21.json"
ZYME_PHASE='sh proof/induction/repack/decoder.sh "" 2 >target/evidence/41.json' sh ci/observe.sh 1282 codec
jq -ce --arg pin "$pin" --arg head "$(git rev-parse HEAD)" --arg bin "$(shasum -a 256 "$ZYME"|cut -d' ' -f1)" \
    --slurpfile expected proof/induction/repack/decoder.json '
    select(.ok and .kernel.live>0 and .kernel.static>0 and .kernel.rejected==($expected[0].kernel.reject|length)
        and .settled.cases==($expected[0].settled.ids|length) and .settled.pins_rejected==$expected[0].settled.pins_rejected) |
    [$head,$pin,$bin,.checked,.settled.receipt_set,.kernel,.settled.cases,.settled.pins_rejected]' "$out/41.json" >"$out/42.json"
cat "$out/42.json"
