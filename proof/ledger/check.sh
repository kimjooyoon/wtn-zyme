set -eu
if [ -z "${ZYME:-}" ]; then
    cargo build --quiet --release --locked --bin wtn-zyme
    ZYME=target/release/wtn-zyme
fi
mkdir -p target
out=$(mktemp -d target/ledger.XXXXXXXX)
trap 'rm -r "$out"' EXIT
export LEAN_PATH="$PWD/$out"
toolchain=+leanprover/lean4:v4.34.1
for unit in Book Transitions Assets Trace Bounds Frame Projection Commit Compact Index Incremental Pages Sparse Grouped Streaming Matched Held; do
    lean "$toolchain" -DwarningAsError=true -R proof/ledger -o "$out/$unit.olean" "proof/ledger/$unit.lean"
done
python3 -I -B proof/ledger/check.py "$ZYME" "$toolchain" "$out"
