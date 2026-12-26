set -eu
dir=ecosystem/equivalence
src="$dir/funding"
build="$dir/target/projection"
if [ "$#" -eq 1 ] && [ "$1" = 52 ]; then
    exec "$build/release/zyme-funding" 52
fi
if [ "$#" -ne 0 ]; then
    [ "$#" -eq 1 ] || exit 1
    case "$1" in
        10|11|12) ;;
        *) exit 1 ;;
    esac
fi
if [ "${ZYME_PIN_SCOPE:-}" != 1 ] && { [ -e ../needs/.git ] || [ -e ../deals/.git ] || [ -e ../lines/.git ]; }; then
    PYTHONOPTIMIZE=0 exec python3 -B "$dir/settlement/source_scope.py" 1 "$@"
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
if [ "${1:-}" = 12 ]; then
    exec python3 -B "$src/verify_indexed.py"
fi
if [ "${1:-}" = 11 ]; then
    exec python3 -B "$src/verify_rank.py"
fi
exec python3 -B "$src/maturity.py" "$@"
