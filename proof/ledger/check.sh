set -eu
if [ -z "${ZYME:-}" ]; then
    cargo build --quiet --release --locked --bin wtn-zyme
    ZYME=target/release/wtn-zyme
fi
mkdir -p target
out=$(mktemp -d target/ledger.XXXXXXXX)
trap 'rm -r "$out"' EXIT
if [ -z "${ZYME_EVIDENCE:-}" ]; then
    cargo build --quiet --release --locked --example evidence
    ZYME_EVIDENCE=target/release/examples/evidence
fi
if [ "${GITHUB_ACTIONS:-}" = true ] || [ "${1:-}" = portfolio ]; then
    mkdir -p target/evidence
    (
        unset GH_TOKEN GITHUB_TOKEN
        if [ "${GITHUB_ACTIONS:-}" = true ]; then export BLOOD_FETCH=1; fi
        export ZYME ZYME_EVIDENCE
        sh ci/blood/check.sh portfolio "$out/blood" "$out" </dev/null
    ) >"$out/ordered"
    mv "$out/blood/verified.json" target/evidence/blood.json
    mv "$out/ordered" target/evidence/floor-trace.json
    cat "$out/blood/ledger.json"
    exit
fi
export LEAN_PATH="$PWD/$out"
toolchain=+leanprover/lean4:v4.34.1
for unit in Book Transitions Assets Trace Bounds Frame Projection Commit Compact Index Incremental Pages Sparse Grouped Streaming Matched Held CommitView ProgramScope Supply Delivery Quotes Claims Market Session Preference Budget Transfer Intake Reuse ReuseIndex ReuseRead; do
    lean "$toolchain" -DwarningAsError=true -R proof/ledger -o "$out/$unit.olean" "proof/ledger/$unit.lean"
done
ZYME="$ZYME" "$ZYME_EVIDENCE" 6 "$out"
