set -eu
out=$(mktemp -d "${TMPDIR:-/tmp}/zyme-snapshot.XXXXXXXX")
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
here=proof/induction/snapshot
build proof/ledger Book Transitions Assets Trace Bounds Frame Commit Compact Streaming Grouped
build proof Machine Validation Wire Encoding
build proof/induction/bytes Octets
build proof/induction/tape TapeWire TapeBounds TapeColumns
build "$here" Slot Quote Spend Bridge SnapshotCheck
if test -z "${ZYME:-}"; then
    cargo build --locked --quiet --target-dir "$out/rust" --bin wtn-zyme
    ZYME="$out/rust/debug/wtn-zyme"
else
    cargo build --locked --quiet --target-dir "$out/rust" --lib
fi
deps="$out/rust/debug/deps"
set -- "$deps"/libserde_json-*.rlib "$deps"/librmp_serde-*.rlib
test "$#" -eq 2
rustc --edition 2024 -Dwarnings -L "dependency=$deps" --extern "serde_json=$1" --extern "rmp_serde=$2" "$here/runner.rs" -o "$out/runner"
ZYME="$ZYME" SNAPSHOT_CASES="$out/Live.lean" "$out/runner" >"$out/result.json"
lean "$toolchain" -DwarningAsError=true -R "$out" "$out/Live.lean" >&2
cat "$out/result.json"
