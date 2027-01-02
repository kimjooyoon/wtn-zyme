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
export ZYME ZYME_EVIDENCE
if [ "${GITHUB_ACTIONS:-}" = true ] || [ "${1:-}" = portfolio ]; then
    mkdir -p target/evidence
    (
        unset GH_TOKEN GITHUB_TOKEN
        if [ "${GITHUB_ACTIONS:-}" = true ]; then export BLOOD_FETCH=1; fi
        sh ci/blood/check.sh portfolio "$out/blood" "$out" </dev/null
    ) >"$out/ordered"
    mv "$out/blood/verified.json" target/evidence/blood.json
    mv "$out/ordered" target/evidence/floor-trace.json
else
    sh ci/blood/check.sh ledger "$out/blood" "$out" </dev/null >"$out/checked"
fi
cat "$out/blood/ledger.json"
