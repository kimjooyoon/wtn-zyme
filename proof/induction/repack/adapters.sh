pin=$(jq -er '.host.current|select(test("^[0-9a-f]{40}$"))' "$here/scope.json")
mkdir "$out/frozen"
snapshot() {
    mkdir "$out/frozen/$1"
    git -C "$2" --no-optional-locks --no-replace-objects archive --format=tar --output="$out/$1.tar" "$3"
    tar -xf "$out/$1.tar" -C "$out/frozen/$1"
}
snapshot wtn-zyme . "$pin"
frozen="$out/frozen/wtn-zyme"
for name in lines deals; do
    rev=$(jq -er --arg name "$name" '[.[] | select(.[0]==$name and .[1]==$name) | .[2]] |
        select(length==1) | .[0] | select(test("^[0-9a-f]{40}$"))' "$frozen/ci/peers.json")
    snapshot "$name" "../$name" "$rev"
done
adapter_target="${CARGO_TARGET_DIR:-$out/target}/proof-replay-$pin"
cargo build --quiet --offline --locked --manifest-path "$frozen/ecosystem/equivalence/Cargo.toml" \
    --bin zyme-replay --target-dir "$adapter_target"
REPLAY=$(cd "$adapter_target/debug" && pwd -P)/zyme-replay
test -x "$REPLAY"
export REPLAY
