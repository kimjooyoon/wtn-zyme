set -eu
out=$(mktemp -d "${TMPDIR:-/tmp}/zyme-octets.XXXXXXXX")
trap 'rm -r "$out"' EXIT
export LEAN_PATH="$out"
toolchain=+leanprover/lean4:v4.34.1
build() {
    dir=$1
    shift
    for unit in "$@"; do
        lean "$toolchain" -DwarningAsError=true -R "$dir" -o "$out/$unit.olean" "$dir/$unit.lean" >&2
    done
}
here=proof/induction/bytes
build proof/ledger Book Transitions Grouped
build proof Machine Validation Wire Closure Encoding
build proof/induction/snapshot Slot Quote Spend Bridge SnapshotCheck
build proof/induction/price Native PriceStep PriceLink GroupPrice PriceBatch PriceEvidence
build "$here" Octets GroupCodec Segments Output Envelope Exchange Faults
if test -z "${ZYME:-}"; then
    cargo build --quiet --locked --target-dir "$out/rust" --bin wtn-zyme
    ZYME="$out/rust/debug/wtn-zyme"
else
    cargo build --quiet --locked --target-dir "$out/rust" --lib
fi
export ZYME
deps="$out/rust/debug/deps"
set -- "$deps"/libserde_json-*.rlib "$deps"/librmp_serde-*.rlib
test "$#" -eq 2
sed -n '/^specialize!($/,/^);$/p' src/agent/packed.rs > "$out/tables.rs"
PRICE_TABLES="$out/tables.rs" rustc --edition 2024 -Dwarnings -L "dependency=$deps" \
    --extern "serde_json=$1" --extern "rmp_serde=$2" proof/induction/price/runner.rs -o "$out/price"
PRICE_CASES="$out/LivePrice.lean" "$out/price" > "$out/price.json"
build "$out" LivePrice
build "$here" ByteProof
rustc --edition 2024 -Dwarnings -L "dependency=$deps" \
    --extern "serde_json=$1" --extern "rmp_serde=$2" "$here/runner.rs" -o "$out/bytes"
BYTE_CASES="$out/LiveBytes.lean" "$out/bytes" > "$out/bytes.json"
lean "$toolchain" -DwarningAsError=true -R "$out" "$out/LiveBytes.lean" >&2
cat "$out/bytes.json"
