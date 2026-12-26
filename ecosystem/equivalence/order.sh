set -eu
dir=ecosystem/equivalence
if [ "$#" -eq 1 ] && [ "$1" = 52 ]; then
    exec "$dir/target/release/zyme-order" 52
fi
[ "$#" -eq 0 ]
if [ -z "${WTN:-}" ] && [ ! -x ../wtn/target/release/wtn ]; then
    WTN="$dir/target/reference/release/wtn"
    if [ ! -x "$WTN" ]; then
        cargo build --quiet --offline --locked --release --manifest-path ../wtn/Cargo.toml --target-dir "$dir/target/reference" --bin wtn
    fi
fi
if [ -z "${ZYME:-}" ] && [ ! -x target/release/wtn-zyme ]; then
    ZYME="$dir/target/release/wtn-zyme"
    cargo build --quiet --offline --locked --release --target-dir "$dir/target" --bin wtn-zyme
fi
export WTN="${WTN:-../wtn/target/release/wtn}" ZYME="${ZYME:-target/release/wtn-zyme}" PYTHONOPTIMIZE=0
cargo build --quiet --offline --locked --release --manifest-path "$dir/order/Cargo.toml" --target-dir "$dir/target" --bin zyme-order
python3 -B "$dir/order/verify.py"
