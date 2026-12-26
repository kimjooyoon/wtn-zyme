set -eu
if [ -z "${ZYME:-}" ]; then
    cargo build --quiet --release --locked --bin wtn-zyme
    ZYME=target/release/wtn-zyme
fi
mkdir -p target
out=$(mktemp -d target/proof.XXXXXXXX)
trap 'rm -rf "$out"' EXIT
export LEAN_PATH="$PWD/$out"
toolchain=+leanprover/lean4:v4.34.1
for unit in Machine Validation Wire Encoding Closure Budget Exact Layout; do
    lean "$toolchain" -DwarningAsError=true -R proof -o "$out/$unit.olean" "proof/$unit.lean"
done
python3 -I -B proof/check.py "$ZYME" "$toolchain" "$out" "${1:-0}"
