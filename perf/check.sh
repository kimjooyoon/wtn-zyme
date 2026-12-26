set -eu
export PYTHONOPTIMIZE=0 ZYME="${ZYME:-target/release/wtn-zyme}"
m=perf/Cargo.toml
mkdir -p target
cargo fmt --manifest-path "$m" --check
cargo clippy --manifest-path "$m" --locked --all-features --all-targets -- -D warnings
cargo build --quiet --locked --manifest-path "$m" --release --target-dir perf/target
cp perf/target/release/wtn-zyme-perf target/zyme-time
cargo build --quiet --locked --manifest-path "$m" --release --features meter --target-dir perf/target
cp perf/target/release/wtn-zyme-perf target/zyme-meter
python3 -B perf/check.py
