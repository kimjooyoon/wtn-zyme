set -eu
dir=ecosystem/equivalence
if [ -z "${WTN:-}" ] && [ ! -x ../wtn/target/release/wtn ]; then
    WTN="$dir/target/reference/release/wtn"
    if [ ! -x "$WTN" ]; then
        cargo build --locked --quiet --offline --release --manifest-path ../wtn/Cargo.toml --target-dir "$dir/target/reference" --bin wtn
    fi
fi
if [ -z "${ZYME:-}" ] && [ ! -x target/release/wtn-zyme ]; then
    ZYME="$dir/target/release/wtn-zyme"
    cargo build --locked --quiet --offline --release --target-dir "$dir/target" --bin wtn-zyme
fi
export ZYME="${ZYME:-target/release/wtn-zyme}" WTN="${WTN:-../wtn/target/release/wtn}" PYTHONOPTIMIZE=0
cargo build --locked --quiet --offline --release --manifest-path "$dir/Cargo.toml" --target-dir "$dir/target"
python3 -B "$dir/check.py"
