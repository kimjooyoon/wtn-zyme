set -eu
out=$(mktemp -d target/reuse.XXXXXXXX)
trap 'rm -r "$out"' EXIT
export LEAN_PATH="$PWD/$out"
lean +leanprover/lean4:v4.34.1 -DwarningAsError=true -R proof/ledger -o "$out/Reuse.olean" proof/ledger/Reuse.lean
"${ZYME_EVIDENCE:-target/release/examples/evidence}" 610
