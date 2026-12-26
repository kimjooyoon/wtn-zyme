set -eu
if [ "$#" -ne 0 ]; then
    [ "$#" -eq 1 ] && [ "$1" = 1 ] || exit 1
    : >&3
fi
umask 077
export CARGO_ENCODED_RUSTFLAGS='' RUSTFLAGS=''
src="$PWD/ecosystem/equivalence"
spec="$src/current.json"
mkdir -p "$src/target"
stage=$(mktemp -d "$src/target/current.XXXXXXXX")
trap 'rm -R "$stage"' EXIT
trap 'exit 1' HUP INT TERM
digest(){
    openssl dgst -sha256 -r "$1" | awk '{print $1}'
}
origin(){
    git --no-optional-locks --no-replace-objects -C "$1" rev-parse "$2^{tree}"
}
snapshot(){
    repo=$1
    id=$2
    name=$3
    mkdir "$stage/$name"
    git --no-optional-locks --no-replace-objects -C "$repo" archive --format=tar --output="$stage/source.tar" "$id"
    tar -xf "$stage/source.tar" -C "$stage/$name"
}
jq -cSj --slurpfile cfg "$spec" '
    $cfg[0] as $c
    | select(($cfg|length)==1 and $c.v==1 and $c.argv==[25,1] and $c.sample==0 and $c.reference=="src/checks/confirmation.json")
    | map(select(.source==$c.source and .artifact==$c.artifact))
    | select(length==1) | .[0].batch
    | select(.[0]==62 and .[2][0]==3 and .[2][1]==$c.source[0] and .[2][3]==[25] and .[3]=="passed" and (.[4]|length)==1)
    | .[4][0] | select(.[0]==25 and .[1]==$c.link and .[2][2]==.[4].source)
    | {v:.[0],external_evidence:0,source:.[2],loaded:.[3],confirmation:.[4]}' src/checks/confirmation.json > "$stage/history"
[ "$(digest "$stage/history")" = "$(jq -er .link "$spec")" ]
sha=$(jq -er '.source[0]|select(test("^[a-f0-9]{40}$"))' "$spec")
wt=$(jq -er '.wtn.source|select(test("^[a-f0-9]{40}$"))' "$spec")
[ "$(origin . "$sha")" = "$(jq -er .tree "$spec")" ]
[ "$(origin ../wtn "$wt")" = "$(jq -er .wtn.tree "$spec")" ]
snapshot . "$sha" zyme
snapshot ../wtn "$wt" wtn
[ "$(digest "$stage/wtn/Cargo.lock")" = "$(jq -er .wtn.lock "$spec")" ]
order="$stage/zyme/ecosystem/equivalence/order"
peers="$stage/zyme/ci/peers.json"
for peer in lines deals needs; do
    pin=$(jq -er --arg key "$peer" '.[]|select(.[0]==$key)|.[2]|select(test("^[a-f0-9]{40}$"))' "$peers")
    [ "$pin" = "$(jq -er --arg key "$peer" '.[$key][0]' "$order/../settlement/sources.json")" ]
    snapshot "../$peer" "$pin" "$peer"
done
target=${CARGO_TARGET_DIR:-"$stage/build"}
mkdir -p "$target"
target=$(cd "$target" && pwd -P)
build(){
    cargo build --quiet --locked --offline --release --target-dir "$target" --manifest-path "$1" --bin "$2"
}
build "$stage/wtn/Cargo.toml" wtn
build "$order/Cargo.toml" received
for file in received_check.rs received/follow_check.rs received/route_check.rs received/current_check.rs; do
    cp "$src/order/src/bin/$file" "$order/src/bin/$file"
done
build "$order/Cargo.toml" received_check
bin="$target/release"
unset WTN_CANDIDATE WTN_CANDIDATE_SHA256 WTN_BOUND_NAMES
WTN="$bin/wtn"
WTN_BOUND="$WTN"
WTN_BOUND_SHA256=$(digest "$WTN")
export WTN WTN_BOUND WTN_BOUND_SHA256
host=$(digest "$bin/received")
tester=$(digest "$bin/received_check")
mkdir "$stage/local"
TMPDIR="$stage/local" "$bin/received_check" 25 1 > "$stage/sample"
[ "$(digest "$bin/received_check")" = "$tester" ]
[ "$(digest "$bin/received")" = "$host" ]
[ "$(digest "$WTN")" = "$WTN_BOUND_SHA256" ]
jq -Rsc '
    [split("\n")[] | select(startswith("source = \"git+"))
     | capture("^source = \"git\\+https://github.com/kimjooyoon/(?<key>[a-z]+)#(?<value>[a-f0-9]{40})\"$")]
    | from_entries | select(keys==["deals","formal","lines","needs"])' "$stage/wtn/Cargo.lock" > "$stage/links"
jq -erj '.open|select(type=="string")' "$stage/sample" > "$stage/open"
jq -cse --arg opening "$(digest "$stage/open")" --slurpfile cfg "$spec" --slurpfile history "$stage/history" --slurpfile wt "$stage/links" \
    --slurpfile peers "$peers" --slurpfile plan "$order/received.sequence.cases.json" \
    --arg policy "$(digest "$order/received.sequence.json")" --arg wtn "$WTN_BOUND_SHA256" --arg zyme "$host" \
    -f "$src/current.jq" "$stage/sample" > "$stage/receipt"
[ "$(wc -c < "$stage/receipt")" -le 2048 ]
if ! jq -e '.ok==true' "$stage/receipt" > /dev/null; then
    cat "$stage/receipt" >&2
    exit 1
fi
if [ "$#" -eq 1 ]; then
    cat "$stage/open" >&3
fi
cat "$stage/receipt"
