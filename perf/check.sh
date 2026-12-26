set -eu
export ZYME="${ZYME:-target/release/wtn-zyme}"
if [ -z "${ZYME_EVIDENCE:-}" ]; then
    cargo build --quiet --release --locked --example evidence
    ZYME_EVIDENCE=target/release/examples/evidence
fi
m=perf/Cargo.toml
export CARGO_TARGET_DIR="$PWD/bridge/target"
mkdir -p target
cargo fmt --manifest-path "$m" --check
cargo clippy --manifest-path "$m" --locked --all-features --all-targets -- -D warnings
cargo build --quiet --locked --manifest-path "$m" --release
cp bridge/target/release/wtn-zyme-perf target/zyme-time
cargo build --quiet --locked --manifest-path "$m" --release --features meter
cp bridge/target/release/wtn-zyme-perf target/zyme-meter
out=$(mktemp -d target/bench.XXXXXXXX)
trap 'rm -R "$out"' EXIT
"$ZYME_EVIDENCE" 9 "$out"
