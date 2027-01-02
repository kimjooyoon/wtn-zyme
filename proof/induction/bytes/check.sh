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
. proof/induction/price/run.sh
generate_price "$out" > "$out/price.json"
build "$out" LivePrice
build "$here" ByteProof
cargo rustc --quiet --locked --offline --target-dir "$out/rust" --example zyme-bytes -- -Dwarnings
ZYME="$ZYME" BYTE_CASES="$out/LiveBytes.lean" "$out/rust/debug/examples/zyme-bytes" > "$out/bytes.json"
lean "$toolchain" -DwarningAsError=true -R "$out" "$out/LiveBytes.lean" >&2
cat "$out/bytes.json"
