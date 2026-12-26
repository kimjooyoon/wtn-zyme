set -eu
dir=ecosystem/equivalence
if [ -z "${WTN:-}" ] && [ ! -x ../wtn/target/release/wtn ]; then
    WTN="$dir/target/reference/release/wtn"
fi
export WTN="${WTN:-../wtn/target/release/wtn}" ZYME="${ZYME:-target/release/wtn-zyme}" PYTHONOPTIMIZE=0
cargo build --quiet --offline --locked --release --manifest-path "$dir/Cargo.toml" --target-dir "$dir/target" --bin holdings
python3 -B "$dir/holdings.py"
