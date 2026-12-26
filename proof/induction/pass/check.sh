set -eu
level=${1:-0}
case "$level" in 0) ;; *) exit 2 ;; esac
case "${2:-}" in *[!0-9]*) exit 2 ;; esac
test "$#" -le 2 || exit 2
here=proof/induction/pass
out=$(mktemp -d "${TMPDIR:-/tmp}/zyme-pass.XXXXXXXX")
trap 'rm -r "$out"' EXIT
cargo build --quiet --locked --lib --message-format=json-render-diagnostics --target-dir "${CARGO_TARGET_DIR:-target}" > "$out/artifacts"
artifact() {
    jq -ser --arg name "$1" '[.[]|select(.reason=="compiler-artifact" and .target.name==$name)|.filenames[]|select(endswith(".rlib"))]|unique|if length==1 then .[0] else error($name) end' "$out/artifacts"
}
serde_json=$(artifact serde_json)
zyme=$(artifact wtn_zyme)
sha2=$(artifact sha2)
rustc --edition 2024 -Dwarnings -Coverflow-checks=yes -L "dependency=$(dirname "$serde_json")" \
    --extern "serde_json=$serde_json" --extern "wtn_zyme=$zyme" --extern "sha2=$sha2" "$here/runner.rs" -o "$out/runner"
"$out/runner" "${2:-}"
