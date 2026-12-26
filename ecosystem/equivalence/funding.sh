set -eu
dir=ecosystem/equivalence
src="$dir/funding"
build="$dir/target/projection"
if [ "$#" -eq 1 ] && [ "$1" = 52 ]; then
    exec "$build/release/zyme-funding" 52
fi
test=verify_funding.py
if [ "$#" -eq 1 ] && [ "$1" = 10 ]; then
    test=maturity.py
else
    [ "$#" -eq 0 ]
fi
export CARGO_ENCODED_RUSTFLAGS='' RUSTFLAGS='' PYTHONOPTIMIZE=0
if [ -z "${ZYME:-}" ] && [ ! -x target/release/wtn-zyme ]; then
    ZYME="$build/release/wtn-zyme"
    cargo build --quiet --offline --locked --release --target-dir "$build" --bin wtn-zyme
fi
export ZYME="${ZYME:-target/release/wtn-zyme}"
cargo build --quiet --offline --locked --release --manifest-path "$src/Cargo.toml" --target-dir "$build"
result="$(cargo test --quiet --offline --locked --release --manifest-path "$src/Cargo.toml" --target-dir "$build")" || {
    printf '%s\n' "$result" >&2
    exit 1
}
exec python3 -B "$src/$test"
