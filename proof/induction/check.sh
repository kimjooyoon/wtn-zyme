set -eu
out=$(mktemp -d "${TMPDIR:-/tmp}/zyme-induction.XXXXXXXX")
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
case "${1:-0}" in
  0) lean "$toolchain" -DwarningAsError=true -R proof/induction --run proof/induction/Check.lean ;;
  1)
    lean "$toolchain" -DwarningAsError=true -R proof/induction proof/induction/Check.lean
    python3 -I -B proof/induction/compare.py "${ZYME:-target/release/wtn-zyme}" "$toolchain" "$out"
    ;;
  *) exit 2 ;;
esac
