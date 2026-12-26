set -eu
out=$(mktemp -d "${TMPDIR:-/tmp}/zyme-refine.XXXXXXXX")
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
here=proof/induction/refine
build proof Machine Validation Wire Closure Budget
build "$here" Review Progress Verified Window
if test -z "${ZYME:-}"; then
    cargo build --quiet --locked --target-dir "$out/rust" --bin wtn-zyme
    ZYME="$out/rust/debug/wtn-zyme"
else
    cargo build --quiet --locked --target-dir "$out/rust" --lib
fi
deps="$out/rust/debug/deps"
set -- "$deps"/libserde_json-*.rlib "$deps"/librmp_serde-*.rlib
test "$#" -eq 2
rustc --edition 2024 -Dwarnings -L "dependency=$deps" \
    --extern "serde_json=$1" --extern "rmp_serde=$2" "$here/runner.rs" -o "$out/runner"
ZYME="$ZYME" REFINE_CASES="$out/LiveRefine.lean" "$out/runner" > "$out/result.json"
lean "$toolchain" -DwarningAsError=true -R "$out" "$out/LiveRefine.lean" >&2
cat "$out/result.json"
