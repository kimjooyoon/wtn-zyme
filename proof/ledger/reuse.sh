set -eu
out=$(mktemp -d target/reuse.XXXXXXXX)
trap 'rm -r "$out"' EXIT
export LEAN_PATH="$PWD/$out"
for unit in Reuse ReuseIndex ReuseRead; do
    lean +leanprover/lean4:v4.34.1 -DwarningAsError=true -R proof/ledger -o "$out/$unit.olean" "proof/ledger/$unit.lean"
done
"${ZYME_EVIDENCE:-target/release/examples/evidence}" 610
