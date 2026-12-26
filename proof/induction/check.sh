set -eu
umask 077
case "${1:-0}" in
    0) test "$#" -le 1 || exit 2 ;;
    1) test "$#" -le 2 || exit 2 ;;
    *) exit 2 ;;
esac
out=$(mktemp -d "${TMPDIR:-/tmp}/zyme-induction.XXXXXXXX")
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
build proof/ledger Book Transitions Assets Trace Bounds Frame Commit Compact Projection Incremental
build proof Machine Validation Wire Closure
build proof/induction Adaptive Publish Witness Simulation Guarded Compiler Audit
case "${1:-0}" in
  0) lean "$toolchain" -DwarningAsError=true -R proof/induction --run proof/induction/Check.lean ;;
  1)
    lean "$toolchain" -DwarningAsError=true -R proof/induction proof/induction/Check.lean
    kind=0
    selected=${2:-}
    . proof/induction/frames/run.sh
    ;;
  *) exit 2 ;;
esac
