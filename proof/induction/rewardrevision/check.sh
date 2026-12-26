set -eu
level=${1:-0}
case "$level" in 0|1) ;; *) exit 2 ;; esac
case "${2:-}" in ''|[0-4]) ;; *) exit 2 ;; esac
test "$#" -le 2 || exit 2
here=proof/induction/rewardrevision
out=$(mktemp -d "${TMPDIR:-/tmp}/zyme-rewardrevision.XXXXXXXX")
trap 'rm -r "$out"' EXIT
cargo build --quiet --locked --manifest-path bridge/Cargo.toml --bin wtn-zyme-bridge --message-format=json-render-diagnostics --target-dir "${CARGO_TARGET_DIR:-bridge/target}" > "$out/artifacts"
MATCH_HOST=$(jq -ser '[.[]|select(.reason=="compiler-artifact" and .target.name=="wtn-zyme-bridge")|.executable|select(.!=null)]|unique|if length==1 then .[0] else error("bridge") end' "$out/artifacts")
test -x "$MATCH_HOST"
export MATCH_HOST MATCH_ROOT="$out"
CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-bridge/target}" sh ci/rewards/build.sh "$out" --bin reward-capture --bin reward-resume --bin reward-revision
export FLOW_CASES="$out/LiveRewardFlow.lean" FLOW_CAPTURE="$out/reward-capture" REVISION_CASES="$out/LiveRevision.lean" RESUME_WORKER="$out/reward-resume"
"$out/reward-revision" "${2:-}" "$level" > "$out/report.json"
jq -e --slurpfile scope "$here/scope.json" '.rust == $scope[0].rust' "$out/report.json" > /dev/null
if test "$level" = 0; then
    cat "$out/report.json"
    exit 0
fi
export LEAN_PATH="$out"
toolchain=+leanprover/lean4:v4.34.1
build() {
    dir=$1
    shift
    for unit in "$@"; do
        lean "$toolchain" -DwarningAsError=true -R "$dir" -o "$out/$unit.olean" "$dir/$unit.lean" >&2
    done
}
set -- Revision LiveBinding
for unit in "$@"; do
    awk '/^theorem / {print $2}' "$here/$unit.lean" > "$out/names"
    jq -er --arg unit "$unit" '.kernel.theorems[$unit][]' "$here/scope.json" | cmp - "$out/names"
    cat "$out/names" >> "$out/static"
done
grep -o '``[a-zA-Z0-9_]*' "$here/RewardRevisionAudit.lean" | cut -c3- | cmp - "$out/static"
awk '/^theorem / {print $2}' "$REVISION_CASES" > "$out/live"
jq -er '.kernel.live.theorems[]' "$here/scope.json" | cmp - "$out/live"
grep -o '``[a-zA-Z0-9_]*' "$REVISION_CASES" | cut -c3- | cmp - "$out/live"
test "$(wc -l < "$out/live" | tr -d ' ')" = "$(jq -er '.rust.pairs' "$here/scope.json")"
awk '/^theorem / {print $2}' "$FLOW_CASES" > "$out/captured"
jq -er '.kernel.live.theorems[]' proof/induction/rewardflow/scope.json | cmp - "$out/captured"
grep -o '``[a-zA-Z0-9_]*' "$FLOW_CASES" | cut -c3- | cmp - "$out/captured"
build proof/ledger Book Transitions Assets Trace Bounds Frame Commit Compact Projection Incremental
build proof Machine Validation Wire Closure
build proof/induction Adaptive Publish Witness Simulation Guarded Compiler Audit
build proof/induction/direct Direct Credits Evidence
build proof/induction/scan Scan Refine Boundary
build proof/induction/rewards Rewards
build proof/induction/rewardflow ReceiptReplay RewardFlow BoundReceipt
build proof Encoding
build proof/induction/bytes Octets
build proof/induction/rewardresume Restore Resume ResumeWire
build proof/ledger Streaming Matched
build proof/induction/matched MatchedGuard MatchedDecision MatchedReceipt MatchedRead
lean "$toolchain" -j1 -DwarningAsError=true -R "$out" -o "$out/LiveRewardFlow.olean" "$FLOW_CASES" >&2
build "$here" "$@" RewardRevisionAudit
lean "$toolchain" -j1 -DwarningAsError=true -R "$out" "$REVISION_CASES" >&2
count() {
    awk 'END {print NR}' "$1"
}
jq -c --argjson n "$(count "$out/static")" --argjson m "$(count "$out/live")" '.kernel={theorems:$n,live:$m}' "$out/report.json"
