set -eu
out=$(mktemp -d "${TMPDIR:-/tmp}/zyme-scan.XXXXXXXX")
trap 'rm -r "$out"' EXIT
export LEAN_PATH="$out"
toolchain=+leanprover/lean4:v4.34.1
build() {
    dir=$1
    shift
    for unit in "$@"; do
        lean "$toolchain" -DwarningAsError=true -R "$dir" -o "$out/$unit.olean" "$dir/$unit.lean"
    done
}
build proof/ledger Book Transitions Assets Trace Bounds Frame Commit Compact Projection Incremental
build proof Machine Validation Wire Closure
build proof/induction Adaptive Publish Witness Simulation Guarded Compiler Audit
build proof/induction/direct Direct Credits Evidence
build proof/induction/scan Scan Refine Boundary
cargo build --locked --quiet --lib --target-dir "$out/rust"
set -- "$out"/rust/debug/deps/libserde_json-*.rlib
test "$#" = 1
rustc --edition 2024 -Dwarnings -L "dependency=$out/rust/debug/deps" --extern "serde_json=$1" --extern "wtn_zyme=$out/rust/debug/libwtn_zyme.rlib" proof/induction/scan/runner.rs -o "$out/runner"
python3 -I -B proof/induction/scan/verify.py "$toolchain" "$out"
