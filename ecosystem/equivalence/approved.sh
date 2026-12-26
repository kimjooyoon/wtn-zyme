set -eu
[ "$#" -eq 0 ]
umask 077
export CARGO_ENCODED_RUSTFLAGS='' RUSTFLAGS=''
src="$PWD/ecosystem/equivalence"
spec="$src/order/received.approved.cases.json"
mkdir -p "$src/target"
stage=$(mktemp -d "$src/target/approved.XXXXXXXX")
trap 'rm -R "$stage"' EXIT
trap 'exit 1' HUP INT TERM
. "$src/pinned.sh"
sha=$(jq -er '.base|select(test("^[a-f0-9]{40}$"))' "$spec")
wt=$(jq -er '.source|select(test("^[a-f0-9]{40}$"))' "$spec")
[ "$(origin . "$sha")" = "$(jq -er .base_tree "$spec")" ]
[ "$(origin ../wtn "$wt")" = "$(jq -er .tree "$spec")" ]
paired_receipts "$(jq -er .lock "$spec")" 26
[ "$(wc -c < "$stage/sample")" -le 4096 ]
jq -e --slurpfile host "$order/received.cases.json" -f "$src/order/received.follow.jq" "$stage/sample" > /dev/null
jq -cj '.confirmation|.metrics[0] as $m|[.session,.series,$m.pair,$m.size,$m.raw,$m.full]' "$stage/sample" > "$stage/pair"
jq -cse --slurpfile profile "$spec" --arg link "$(digest "$stage/pair")" \
    --arg policy "$(digest "$order/received.approved.json")" --arg cases "$(digest "$spec")" \
    --arg wtn "$WTN_BOUND_SHA256" --arg zyme "$host" -f "$src/approved.jq" "$stage/sample" > "$stage/receipt"
[ "$(wc -c < "$stage/receipt")" -le 4096 ]
cat "$stage/receipt"
