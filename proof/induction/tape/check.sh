set -eu
level=${1:-0}
record=${2:-}
selected=${3:-}
case "$level" in 0|2) ;; *) exit 2 ;; esac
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
if test "$level" = 2; then
    cp "$here/host.rs" "$out/"
    set -- --cfg host --extern "sha2=$(artifact sha2)"
    cargo build --quiet --locked --manifest-path bridge/Cargo.toml --bin wtn-zyme-bridge \
        --message-format=json-render-diagnostics --target-dir "${TAPE_TARGET_DIR:-${CARGO_TARGET_DIR:-bridge/target}}" > "$out/bridge.json"
    TAPE_HOST=$(jq -ser '[.[]|select(.reason=="compiler-artifact" and .target.name=="wtn-zyme-bridge")|.executable|select(.!=null)]|unique|if length==1 then .[0] else error("bridge") end' "$out/bridge.json")
    export TAPE_HOST TAPE_TMP="$out"
fi
rustc --edition 2024 -Dwarnings -Coverflow-checks=yes -L "dependency=$(dirname "$serde_json")" \
    --extern "serde_json=$serde_json" --extern "wtn_zyme=$zyme" "$@" "$out/runner.rs" -o "$out/runner"
"$out/runner" "$record" "$selected"
