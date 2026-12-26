set -eu
out=$1
shift
cargo build --quiet --locked --manifest-path ci/rewards/Cargo.toml \
    --target-dir "${CARGO_TARGET_DIR:-target}" --message-format=json-render-diagnostics \
    "$@" >"$out/binaries"
while [ "$#" -gt 0 ]; do
    test "$1" = --bin
    exe=$(jq -ser --arg name "$2" '[.[]|select(.reason=="compiler-artifact" and .target.name==$name)|.executable|strings]|unique|select(length==1)|.[0]' "$out/binaries")
    test -x "$exe"
    cp "$exe" "$out/$2"
    shift 2
done
