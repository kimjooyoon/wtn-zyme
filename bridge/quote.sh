set -eu
umask 077
test "$#" = 2
sh ci/arm.sh native
dst=$(mkdir -p "$2" && cd "$2" && pwd)
spec=ci/supply.json
pin=$(jq -er '.selected.source[1][0]|select(test("^[0-9a-f]{40}$"))' "$spec")
test "$(git -C "$1" rev-parse "$pin^{tree}")" = "$(jq -er '.selected.source[1][1]' "$spec")"
tmp=$(mktemp -d "$dst/quote.XXXXXXXX")
trap 'rm -r "$tmp"' EXIT
git -C "$1" archive -o "$tmp/input.tar" "$pin"
tar -C "$tmp" -xf "$tmp/input.tar"
test "$(shasum -a 256 <"$tmp/Cargo.lock" | cut -d' ' -f1)" = "$(jq -er '.selected.lock' "$spec")"
printf '\n[[bin]]\nname="wtn-zyme-quote"\npath="src/zyme_quote.rs"\n' >>"$tmp/Cargo.toml"
cp src/checks/supply/slots.rs "$tmp/src/slots.rs"
{
    printf '%s\n' '#![allow(dead_code, unused_imports)]' 'mod slots;'
    awk '/^fn main\(\) -> ExitCode \{$/ {print "#[cfg(any())]"; n++} {print} END {if (n!=1) exit 1}' "$tmp/src/main.rs"
    cat bridge/quote.rs
} >"$tmp/src/zyme_quote.rs"
set -- cargo build --offline --locked --release --manifest-path "$tmp/Cargo.toml" --target-dir "$dst" --bin wtn-zyme-quote
if [ -n "${ZYME_QUEUE:-}" ]; then set -- "$ZYME_QUEUE" 19 88 "$@"; fi
"$@"
sh ci/arm.sh bin "$dst/release/wtn-zyme-quote"
