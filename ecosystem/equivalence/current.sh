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
. "$src/pinned.sh"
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
paired_receipts "$(jq -er .wtn.lock "$spec")" 25 1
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
