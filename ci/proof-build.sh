set -eu
umask 077
dir=$1
pool=$2
name=$3
case "$name" in
    choice|approval) ;;
    *) exit 2 ;;
esac
cmp Cargo.lock "$dir/Cargo.lock"
if [ "${ZYME_PROOF_POOL:-0}" = 1 ]; then
    test "$pool" = "$PWD/bridge/target"
    test ! -L "$pool"
fi
messages=$dir/cargo.jsonl
cargo rustc --locked --offline --quiet --manifest-path "$dir/Cargo.toml" --target-dir "$pool" \
    --message-format=json-render-diagnostics --bin "zyme-$name" -- -Dwarnings >"$messages"
if [ "${ZYME_PROOF_POOL:-0}" = 1 ]; then
    cargo run --quiet --locked --offline --target-dir "$pool" --example blood -- units "$name" "$dir" "$pool" \
        <"$messages" >"target/evidence/$name-units.json"
fi
