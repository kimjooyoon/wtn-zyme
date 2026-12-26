set -eu
level=${1:-0}
record=${2:-}
selected=${3:-}
case "$level" in 0|1|2) ;; *) exit 2 ;; esac
case "${2:-}${3:-}" in *[!0-9]*) exit 2 ;; esac
test "$#" -le 3 || exit 2
here=proof/induction/tape
out=$(mktemp -d "${TMPDIR:-/tmp}/zyme-tape.XXXXXXXX")
trap 'rm -r "$out"' EXIT
cp "$here/runner.rs" "$here/scope.json" "$out/"
cargo build --quiet --locked --lib --message-format=json-render-diagnostics > "$out/artifacts"
artifact() {
    jq -ser --arg name "$1" '[.[]|select(.reason=="compiler-artifact" and .target.name==$name)|.filenames[]|select(endswith(".rlib"))]|unique|if length==1 then .[0] else error($name) end' "$out/artifacts"
}
serde_json=$(artifact serde_json)
zyme=$(artifact wtn_zyme)
set --
if test "$level" = 1; then
    cp "$here/live.rs" "$out/"
    export TAPE_CASES="$out/LiveTape.lean"
    set -- --cfg kernel
elif test "$level" = 2; then
    cp "$here/host.rs" "$out/"
    set -- --cfg host --extern "sha2=$(artifact sha2)"
    cargo build --quiet --locked --manifest-path bridge/Cargo.toml --bin wtn-zyme-bridge \
        --message-format=json-render-diagnostics --target-dir "${TAPE_TARGET_DIR:-${CARGO_TARGET_DIR:-bridge/target}}" > "$out/bridge.json"
    TAPE_HOST=$(jq -ser '[.[]|select(.reason=="compiler-artifact" and .target.name=="wtn-zyme-bridge")|.executable|select(.!=null)]|unique|if length==1 then .[0] else error("bridge") end' "$out/bridge.json")
    export TAPE_HOST TAPE_TMP="$out"
fi
rustc --edition 2024 -Dwarnings -Coverflow-checks=yes -L "dependency=$(dirname "$serde_json")" \
    --extern "serde_json=$serde_json" --extern "wtn_zyme=$zyme" "$@" "$out/runner.rs" -o "$out/runner"
"$out/runner" "$record" "$selected" > "$out/report.json"
if test "$level" != 1; then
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
set -- TapeWire TapeBounds TapeColumns TapeStatus
for unit in "$@"; do
    awk '/^theorem / {print $2}' "$here/$unit.lean" > "$out/names"
    jq -er --arg unit "$unit" '.kernel.theorems[$unit][]' "$out/scope.json" | cmp - "$out/names"
    cat "$out/names" >> "$out/all"
done
sed -n '/^run_cmd audit /,/]/p' "$here/TapeAudit.lean" | grep -o '``[a-zA-Z0-9_]*' | cut -c3- | cmp - "$out/all"
build proof Machine Validation Wire Encoding
build proof/induction/bytes Octets
build proof/ledger Book Transitions Assets Trace Bounds Frame Commit Compact Streaming
build "$here" "$@" TapeAudit
lean "$toolchain" -j1 -DwarningAsError=true -R "$out" "$TAPE_CASES" >&2
jq -c --argjson count "$(awk 'END {print NR}' "$out/all")" '.kernel.theorems=$count' "$out/report.json"
