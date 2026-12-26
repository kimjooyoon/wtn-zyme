set -eu
dir=ecosystem/equivalence
src="$dir/settlement"
build="$dir/target/settlement"
if [ "$#" -eq 1 ] && [ "$1" = 52 ]; then
    exec "$build/release/zyme-settlement" 52
fi
[ "$#" -eq 0 ]
if [ -z "${ZYME:-}" ] && [ ! -x target/release/wtn-zyme ]; then
    ZYME="$build/release/wtn-zyme"
    cargo build --quiet --offline --locked --release --target-dir "$build" --bin wtn-zyme
fi
export CARGO_ENCODED_RUSTFLAGS='' RUSTFLAGS=''
export ZYME="${ZYME:-target/release/wtn-zyme}" PYTHONOPTIMIZE=0
cargo build --quiet --offline --release --locked --manifest-path "$dir/order/Cargo.toml" --target-dir "$build" --bin zyme-order
cargo build --quiet --offline --release --locked --manifest-path "$src/Cargo.toml" --target-dir "$build"
report="$(cargo test --quiet --offline --release --locked --manifest-path "$src/Cargo.toml" --target-dir "$build")" || {
    printf '%s\n' "$report" >&2
    exit 1
}
python3 -B "$src/trial.py"
