set -eu
out=${CARGO_TARGET_DIR:-target}
(
    unset GH_TOKEN GITHUB_TOKEN
    export CARGO_HTTP_TIMEOUT=15 CARGO_NET_RETRY=1
    cargo build --quiet --locked --manifest-path ci/route/Cargo.toml --target-dir "$out" --bin zyme-route
)
exec "$out/debug/zyme-route" "$@"
