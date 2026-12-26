set -eu
[ "$#" -eq 0 ]
export CARGO_ENCODED_RUSTFLAGS='' RUSTFLAGS=''
umask 077
src="$PWD/ecosystem/equivalence"
build="$src/target"
mkdir -p "$build"
stage=$(mktemp -d "$build/received.XXXXXXXX")
trap 'rm -R "$stage"' EXIT
trap 'exit 1' HUP INT TERM
digest_file() {
    if command -v sha256sum >/dev/null; then
        sha256sum < "$1"
    else
        shasum -a 256 < "$1"
    fi | awk '{print $1}'
}
check_archive() {
    folder=$1
    expected=$(jq -rc --arg key "$2" '.[$key][1:]' "$src/settlement/sources.json")
    (
        cd "$folder"
        [ -z "$(find . ! -type f ! -type d -print -quit)" ]
        find . -type f -print > "$stage/paths"
        while IFS= read -r file; do
            mode=0
            if [ -x "$file" ]; then mode=1; fi
            printf '%s\t%d\t%d\t%s\n' "${file#./}" "$mode" "$(wc -c < "$file")" "$(digest_file "$file")"
        done < "$stage/paths" > "$stage/records"
        jq -Rascj 'split("\n")[:-1]|map(split("\t")|[.[0],(.[1]=="1"),(.[2]|tonumber),.[3]])|sort_by(.[0]|split("/"))' "$stage/records" > "$stage/digest"
        [ "$expected" = "[$(jq 'length' "$stage/digest"),\"$(digest_file "$stage/digest")\"]" ]
    )
}
for peer in wtn needs deals lines; do
    rev=$(jq -er --arg key "$peer" '.[]|select(.[0]==$key)|.[2]' ci/peers.json)
    [ "$rev" = "$(jq -er --arg key "$peer" '.[$key][0]' "$src/settlement/sources.json")" ]
    mkdir "$stage/$peer"
    if [ -e "../$peer/.git" ]; then
        git --no-optional-locks --no-replace-objects -C "../$peer" archive --format=tar --output="$stage/source.tar" "$rev"
        tar -xf "$stage/source.tar" -C "$stage/$peer"
    else
        (cd "../$peer"; tar --exclude=./target --exclude=./.git -cf "$stage/source.tar" .)
        tar -xf "$stage/source.tar" -C "$stage/$peer"
        check_archive "$stage/$peer" "$peer"
    fi
done
pin=$(jq -er '.wtn[0]' "$src/settlement/sources.json")
base="$build/received-origin-$pin"
cargo build --quiet --offline --locked --release --manifest-path "$stage/wtn/Cargo.toml" --target-dir "$base" --bin wtn
if [ -n "${WTN:-}" ] && ! cmp -s "$WTN" "$base/release/wtn"; then
    sealed="$build/settlement/origin-$pin"
    cmp -s "$WTN" "$sealed/release/wtn"
    jq -e --arg pin "$pin" --arg hash "$(digest_file "$WTN")" '.==[$pin,$hash]' "$sealed/origin.json" >/dev/null
fi
export WTN="${WTN:-$base/release/wtn}"
[ "$pin" = "$(jq -er '.reference' "$src/order/received.cases.json")" ]
root="$stage/zyme"
folder="$root/ecosystem/equivalence/order"
mkdir -p "$root/ci" "$root/streams" "$root/proof/induction/choice" "$folder/src/bin"
cp -R src "$root/"
cp Cargo.toml Cargo.lock abi.json std.json protocol.json "$root/"
cp ci/*.json "$root/ci/"
cp streams/*.json "$root/streams/"
cp proof/*.lean "$root/proof/"
cp proof/induction/choice/scope.json proof/induction/choice/observed.json proof/induction/choice/probe.json "$root/proof/induction/choice/"
cp ecosystem/*.json "$root/ecosystem/"
cp "$src/question.json" "$folder/../"
cp "$src/order/build.rs" "$src/order/Cargo.toml" "$src/order/Cargo.lock" "$src/order/main.rs" "$src/order"/received*.json "$folder/"
cp "$src/order"/src/bin/received*.rs "$folder/src/bin/"
cp -R "$src/order/src/bin/received" "$folder/src/bin/"
cargo build --quiet --offline --locked --release --manifest-path "$folder/Cargo.toml" --target-dir "$build/review" --bin received --bin received_check
cargo test --quiet --offline --locked --release --manifest-path "$folder/Cargo.toml" --target-dir "$build/review" --bin received --bin received_check >&2
"$build/review/release/received_check"
