set -eu
out=$(mktemp -d "${TMPDIR:-/tmp}/zyme-price.XXXXXXXX")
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
here=proof/induction/price
build proof/ledger Book Transitions Grouped
build proof Machine Validation Wire Closure
build proof/induction/snapshot Slot Quote Spend Bridge SnapshotCheck
build "$here" Native PriceStep PriceLink GroupPrice PriceBatch PriceEvidence
. "$here/run.sh"
generate_price "$out" > "$out/result.json"
lean "$toolchain" -DwarningAsError=true -R "$out" "$out/LivePrice.lean" >&2
cat "$out/result.json"
