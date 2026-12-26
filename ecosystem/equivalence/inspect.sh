set -eu
[ "$#" -eq 0 ]
export CARGO_ENCODED_RUSTFLAGS='' RUSTFLAGS=''
umask 077
src="$PWD/ecosystem/equivalence"
pin=$(jq -er '.source | select(test("^[0-9a-f]{40}$"))' "$src/order/received.direct.json")
mkdir -p "$src/target"
stage=$(mktemp -d "$src/target/inspect.XXXXXXXX")
trap 'rm -R "$stage"' EXIT
trap 'exit 1' HUP INT TERM
git --no-optional-locks --no-replace-objects -C ../wtn archive --format=tar --output="$stage/source.tar" "$pin"
mkdir "$stage/wtn"
tar -xf "$stage/source.tar" -C "$stage/wtn"
base="$src/target/received-public-$pin"
cargo build --quiet --offline --locked --release --manifest-path "$stage/wtn/Cargo.toml" --target-dir "$base" --bin wtn
WTN_CANDIDATE="$base/release/wtn"
if command -v sha256sum >/dev/null; then
    hash=$(sha256sum < "$WTN_CANDIDATE")
else
    hash=$(shasum -a 256 < "$WTN_CANDIDATE")
fi
WTN_CANDIDATE_SHA256=${hash%% *}
export WTN_CANDIDATE WTN_CANDIDATE_SHA256 WTN_INSPECT_PIN="$pin"
sh "$src/received.sh" > "$stage/result"
jq -ces --arg pin "$pin" --arg digest "$WTN_CANDIDATE_SHA256" 'select(length==1) | .[0] | select(.paired and .candidate==$digest and .inspection.paired and .inspection.split.checks.issue==109) | .inspection.source=$pin' "$stage/result"
