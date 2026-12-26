set -eu
case "${1:-0}" in
    0|1) profile=dev ;;
    *) exit 2 ;;
esac
case "${2:-}" in
    *[!0-9]*) exit 2 ;;
esac
test "$#" -le 2 || exit 2
here=proof/induction/eventframe
out=$(mktemp -d "${TMPDIR:-/tmp}/zyme-eventframe.XXXXXXXX")
trap 'rm -r "$out"' EXIT
mkdir "$out/packet"
cp bridge/src/packet.rs "$out/packet/mod.rs"
cp bridge/src/packet/direct.rs "$out/packet/direct.rs"
cp bridge/src/scope.rs "$out/scope.rs"
cp "$here/runner.rs" "$here/scope.json" "$out/"
cargo build --quiet --locked --lib --profile "$profile" --message-format=json-render-diagnostics > "$out/artifacts"
artifact() {
    jq -ser --arg name "$1" '[.[]|select(.reason=="compiler-artifact" and .target.name==$name)|.filenames[]|select(endswith(".rlib"))]|unique|if length==1 then .[0] else error($name) end' "$out/artifacts"
}
serde=$(artifact serde)
serde_json=$(artifact serde_json)
zyme=$(artifact wtn_zyme)
level=${1:-0}
index=${2:-}
set --
if test "$level" = 1; then
    set -- --cfg extended
    cp "$here/live.rs" "$out/"
    export EVENT_CASES="$out/EventFrames.lean"
fi
rustc --edition 2024 -Dwarnings -Coverflow-checks=yes "$@" -L "dependency=$(dirname "$serde")" \
    --extern "serde=$serde" --extern "serde_json=$serde_json" --extern "wtn_zyme=$zyme" \
    "$out/runner.rs" -o "$out/runner"
"$out/runner" "$index" > "$out/report.json"
if test "$level" = 1; then
    export LEAN_PATH="$out"
    toolchain=+leanprover/lean4:v4.34.1
    build() {
        root=$1
        shift
        for unit in "$@"; do
            lean "$toolchain" -DwarningAsError=true -R "$root" -o "$out/$unit.olean" "$root/$unit.lean" >&2
        done
    }
    build proof Machine Validation Wire Closure Layout
    build proof/induction/lanes Mask Projection Retire LaneBatch Interleave LaneProof
    build proof/induction/affine AffineForm AffineFold Consumed Classifier TwoPoints Fused
    build proof/ledger Book Transitions Assets Trace Bounds Frame Commit Compact Streaming
    build "$here" EventShape EventMatrix EventRows EventStream EventAudit EventCursor EventCases EventCaseAudit
    lean "$toolchain" -j1 -DwarningAsError=true -R "$out" "$EVENT_CASES" >&2
fi
cat "$out/report.json"
