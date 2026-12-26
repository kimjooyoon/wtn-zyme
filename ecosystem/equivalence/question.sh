set -eu
[ "$#" -eq 0 ]
dir=ecosystem/equivalence
build="$dir/target"
export PYTHONOPTIMIZE=0 RUSTFLAGS='' CARGO_ENCODED_RUSTFLAGS=''
if [ "${ZYME_PIN_SCOPE:-}" != 1 ] && { [ -e ../needs/.git ] || [ -e ../deals/.git ] || [ -e ../lines/.git ]; }; then
    exec python3 -B "$dir/settlement/source_scope.py" 2
fi
if [ -z "${ZYME:-}" ] && [ ! -x target/release/wtn-zyme ]; then
    ZYME="$build/release/wtn-zyme"
    cargo build --quiet --offline --locked --release --target-dir "$build" --bin wtn-zyme
fi
export ZYME="${ZYME:-target/release/wtn-zyme}"
cargo build --quiet --offline --locked --release --manifest-path "$dir/Cargo.toml" --target-dir "$build" --bin delivery
cargo build --quiet --offline --locked --release --manifest-path "$dir/order/Cargo.toml" --target-dir "$build/review" --bin review
exec python3 -B "$dir/question.py"
