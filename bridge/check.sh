set -eu
export WTN="${WTN:-../wtn/target/debug/wtn}" ZYME="${ZYME:-target/release/wtn-zyme}" PYTHONOPTIMIZE=0
cargo build --quiet --locked --release --manifest-path bridge/Cargo.toml --target-dir bridge/target
python3 -B bridge/check.py
