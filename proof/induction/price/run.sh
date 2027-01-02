generate_price() {
    if test -z "${ZYME:-}"; then
        cargo build --quiet --locked --target-dir "$1/rust" --bin wtn-zyme
        ZYME="$1/rust/debug/wtn-zyme"
    fi
    cargo rustc --quiet --locked --target-dir "$1/rust" --example zyme-price -- -Dwarnings
    ZYME="$ZYME" PRICE_CASES="$1/LivePrice.lean" "$1/rust/debug/examples/zyme-price"
}
