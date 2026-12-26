set -eu
level=${1:-0}
case "$level" in 0) ;; *) exit 2 ;; esac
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
"$out/runner" "${2:-}"
