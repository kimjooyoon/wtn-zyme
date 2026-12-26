set -eu
out=$(mktemp -d "${TMPDIR:-/tmp}/zyme-image.XXXXXXXX")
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
here=proof/induction/image
base=proof/induction/refine
build proof Machine Validation Wire Closure Encoding Budget
build proof/induction/bytes Octets
build "$base" Review Progress Verified Window
build "$here" Cells ImageGraph Capsule Restored Batch Witness
if test -z "${ZYME:-}"; then
    cargo build --quiet --locked --target-dir "$out/rust" --bin wtn-zyme
    ZYME="$out/rust/debug/wtn-zyme"
else
    cargo build --quiet --locked --target-dir "$out/rust" -p serde_json -p rmp-serde -p sha2
fi
export ZYME
deps="$out/rust/debug/deps"
set -- "$deps"/libserde_json-*.rlib "$deps"/librmp_serde-*.rlib "$deps"/libsha2-*.rlib
test "$#" -eq 3
rustc --edition 2024 -Dwarnings -L "dependency=$deps" \
    --extern "serde_json=$1" --extern "rmp_serde=$2" "$base/runner.rs" -o "$out/refine"
REFINE_CASES="$out/LiveRefine.lean" "$out/refine" > "$out/refine.json"
build "$out" LiveRefine
rustc --edition 2024 -Dwarnings -L "dependency=$deps" \
    --extern "serde_json=$1" --extern "rmp_serde=$2" --extern "sha2=$3" "$here/runner.rs" -o "$out/image"
IMAGE_CASES="$out/LiveImage.lean" "$out/image" > "$out/image.json"
lean "$toolchain" -DwarningAsError=true -R "$out" "$out/LiveImage.lean" >&2
cat "$out/image.json"
