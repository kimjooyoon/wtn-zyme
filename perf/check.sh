set -eu
export PYTHONOPTIMIZE=0 ZYME="${ZYME:-target/release/wtn-zyme}"
m=perf/Cargo.toml
export CARGO_TARGET_DIR="$PWD/bridge/target"
mkdir -p target
cargo fmt --manifest-path "$m" --check
cargo clippy --manifest-path "$m" --locked --all-features --all-targets -- -D warnings
cargo build --quiet --locked --manifest-path "$m" --release
cp bridge/target/release/wtn-zyme-perf target/zyme-time
cargo build --quiet --locked --manifest-path "$m" --release --features meter
cp bridge/target/release/wtn-zyme-perf target/zyme-meter
python3 -B perf/check.py
