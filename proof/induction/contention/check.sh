set -eu
level=${1:-0}
case "$level" in 0|1) ;; *) exit 2 ;; esac
case "${2:-}" in *[!0-9]*) exit 2 ;; esac
test "$#" -le 2 || exit 2
here=proof/induction/contention
out=$(mktemp -d "${TMPDIR:-/tmp}/zyme-contention.XXXXXXXX")
trap 'rm -r "$out"' EXIT
cargo build --quiet --locked --manifest-path bridge/Cargo.toml --bin wtn-zyme-bridge --message-format=json-render-diagnostics --target-dir "${CARGO_TARGET_DIR:-bridge/target}" > "$out/artifacts"
MATCH_HOST=$(jq -ser '[.[]|select(.reason=="compiler-artifact" and .target.name=="wtn-zyme-bridge")|.executable|select(.!=null)]|unique|if length==1 then .[0] else error("bridge") end' "$out/artifacts")
test -x "$MATCH_HOST"
export MATCH_HOST MATCH_ROOT="$out"
artifact() {
    jq -ser --arg name "$1" '[.[]|select(.reason=="compiler-artifact" and .target.name==$name)|.filenames[]|select(endswith(".rlib"))]|unique|if length==1 then .[0] else error($name) end' "$out/artifacts"
}
serde_json=$(artifact serde_json)
zyme=$(artifact wtn_zyme)
sha2=$(artifact sha2)
rustc --edition 2024 -Dwarnings -Coverflow-checks=yes -L "dependency=$(dirname "$serde_json")" \
    --extern "serde_json=$serde_json" --extern "wtn_zyme=$zyme" --extern "sha2=$sha2" --extern "hex=$(artifact hex)" "$here/runner.rs" -o "$out/runner"
export RACE_CASES="$out/LiveContention.lean"
"$out/runner" "${2:-}" "$level" > "$out/report.json"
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
set -- ContentionClock ContentionWriters ContentionOrder ContentionRound
for unit in "$@"; do
    awk '/^theorem / {print $2}' "$here/$unit.lean" > "$out/names"
    jq -er --arg unit "$unit" '.kernel.theorems[$unit][]' "$here/scope.json" | cmp - "$out/names"
    cat "$out/names" >> "$out/static"
done
grep -o '``[a-zA-Z0-9_]*' "$here/ContentionAudit.lean" | cut -c3- | cmp - "$out/static"
awk '/^theorem / {print $2}' "$RACE_CASES" > "$out/live"
jq -er '.kernel.live.theorems[]' "$here/scope.json" | cmp - "$out/live"
grep -o '``[a-zA-Z0-9_]*' "$RACE_CASES" | cut -c3- | cmp - "$out/live"
build proof/ledger Book Transitions Assets Trace Bounds Frame Commit Compact Streaming Matched
build proof Machine Validation Wire Closure Layout
build proof/induction/lanes Mask Projection Retire LaneBatch Interleave LaneProof
build proof/induction/affine AffineForm AffineFold Consumed Classifier TwoPoints Fused
build proof/induction/eventframe EventShape EventMatrix EventRows EventStream EventAudit
build proof/induction/matched MatchedGuard MatchedDecision MatchedReceipt MatchedRead MatchedTrace MatchedAudit
build "$here" "$@" ContentionAudit
lean "$toolchain" -j1 -DwarningAsError=true -R "$out" "$RACE_CASES" >&2
count() {
    awk 'END {print NR}' "$1"
}
jq -c --argjson n "$(count "$out/static")" --argjson m "$(count "$out/live")" '.kernel={theorems:$n,live:$m}' "$out/report.json"
