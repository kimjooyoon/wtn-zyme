set -eu
level=${1:-0}
case "$level" in 0|1) ;; *) exit 2 ;; esac
case "${2:-}" in *[!0-9]*) exit 2 ;; esac
test "$#" -le 2 || exit 2
here=proof/induction/rewardresume
out=$(mktemp -d "${TMPDIR:-/tmp}/zyme-rewardresume.XXXXXXXX")
trap 'rm -r "$out"' EXIT
cargo build --quiet --locked --lib --message-format=json-render-diagnostics --target-dir "${CARGO_TARGET_DIR:-target}" > "$out/artifacts"
artifact() {
    jq -ser --arg name "$1" '[.[]|select(.reason=="compiler-artifact" and .target.name==$name)|.filenames[]|select(endswith(".rlib"))]|unique|if length==1 then .[0] else error($name) end' "$out/artifacts"
}
serde_json=$(artifact serde_json)
zyme=$(artifact wtn_zyme)
sha2=$(artifact sha2)
rustc --edition 2024 -Dwarnings -Coverflow-checks=yes -L "dependency=$(dirname "$serde_json")" \
    --extern "serde_json=$serde_json" --extern "wtn_zyme=$zyme" --extern "sha2=$sha2" proof/induction/rewardflow/runner.rs -o "$out/capture"
export FLOW_CASES="$out/LiveRewardFlow.lean" FLOW_CAPTURE="$out/capture" RESTART_CASES="$out/LiveResume.lean"
rmp=$(artifact rmp_serde)
rustc --edition 2024 -Dwarnings -Coverflow-checks=yes -L "dependency=$(dirname "$serde_json")" \
    --extern "serde_json=$serde_json" --extern "wtn_zyme=$zyme" --extern "rmp_serde=$rmp" "$here/runner.rs" -o "$out/runner"
"$out/runner" "${2:-}" "$level" > "$out/report.json"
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
set -- Restore Resume ResumeWire ResumeFlow
for unit in "$@"; do
    awk '/^theorem / {print $2}' "$here/$unit.lean" > "$out/names"
    jq -er --arg unit "$unit" '.kernel.theorems[$unit][]' "$here/scope.json" | cmp - "$out/names"
    cat "$out/names" >> "$out/static"
done
grep -o '``[a-zA-Z0-9_]*' "$here/RewardResumeAudit.lean" | cut -c3- | cmp - "$out/static"
awk '/^theorem / {print $2}' "$RESTART_CASES" > "$out/live"
jq -er '.kernel.live.theorems[]' "$here/scope.json" | cmp - "$out/live"
grep -o '``[a-zA-Z0-9_]*' "$RESTART_CASES" | cut -c3- | cmp - "$out/live"
test "$(wc -l < "$out/live" | tr -d ' ')" = "$(jq -er '.rust.processes' "$here/scope.json")"
awk '/^theorem / {print $2}' "$FLOW_CASES" > "$out/captured"
jq -er '.kernel.live.theorems[]' proof/induction/rewardflow/scope.json | cmp - "$out/captured"
grep -o '``[a-zA-Z0-9_]*' "$FLOW_CASES" | cut -c3- | cmp - "$out/captured"
build proof/ledger Book Transitions Assets Trace Bounds Frame Commit Compact Projection Incremental
build proof Machine Validation Wire Closure
build proof/induction Adaptive Publish Witness Simulation Guarded Compiler Audit
build proof/induction/direct Direct Credits Evidence
build proof/induction/scan Scan Refine Boundary
build proof/induction/rewards Rewards
build proof/induction/rewardflow ReceiptReplay RewardFlow BoundReceipt RewardFlowAudit
build proof Encoding
build proof/induction/bytes Octets
lean "$toolchain" -j1 -DwarningAsError=true -R "$out" -o "$out/LiveRewardFlow.olean" "$FLOW_CASES" >&2
build "$here" "$@" RewardResumeAudit
lean "$toolchain" -j1 -DwarningAsError=true -R "$out" "$RESTART_CASES" >&2
count() {
    awk 'END {print NR}' "$1"
}
jq -c --argjson n "$(count "$out/static")" --argjson m "$(count "$out/live")" '.kernel={theorems:$n,live:$m}' "$out/report.json"
