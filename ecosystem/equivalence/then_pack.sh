set -eu
dir=ecosystem/equivalence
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
cargo build --quiet --offline --locked --release --manifest-path "$dir/Cargo.toml" --target-dir "$dir/target" --bin then --bin then_pack
cargo test --quiet --offline --locked --release --manifest-path "$dir/Cargo.toml" --target-dir "$dir/target" --bin then_pack >/dev/null
python3 -B "$dir/then_pack.py"
