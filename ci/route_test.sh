set -eu
out=${CARGO_TARGET_DIR:-target}
unset GH_TOKEN GITHUB_TOKEN
cargo test --quiet --locked --manifest-path ci/route/Cargo.toml --target-dir "$out" --bin zyme-route >&2
d=$(mktemp -d "${TMPDIR:-/tmp}/zyme-route.XXXXXXXX")
trap 'rm -r "$d"' EXIT
export GITHUB_OUTPUT="$d/route"
for host in macos-15 ubuntu-24.04-arm; do
    : > "$GITHUB_OUTPUT"
    ZYME_HOST="$host" sh ci/route.sh
    grep -qx "host=$host" "$GITHUB_OUTPUT"
    grep -qx 'reason=explicit' "$GITHUB_OUTPUT"
done
ZYME_HOST=unknown "$out/debug/zyme-route" && exit 1 || test "$?" = 2
