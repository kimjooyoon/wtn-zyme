set -eu
previous=0
for mode do
    case "$mode" in
        18|19|20|21) [ "$mode" -gt "$previous" ] ;;
        *) exit 1 ;;
    esac
    previous=$mode
done
umask 077
export CARGO_ENCODED_RUSTFLAGS='' RUSTFLAGS=''
src="$PWD/ecosystem/equivalence"
spec="$src/order/received.held.json"
bound=$(jq -er '.source|select(test("^[0-9a-f]{40}$"))' "$spec")
tree=$(git --no-optional-locks --no-replace-objects -C ../wtn rev-parse "$bound^{tree}")
[ "$tree" = "$(jq -er .tree "$spec")" ]
mkdir -p "$src/target"
stage=$(mktemp -d "$src/target/held.XXXXXXXX")
trap 'rm -R "$stage"' EXIT
trap 'exit 1' HUP INT TERM
digest() {
    openssl dgst -sha256 -r "$1" | awk '{print $1}'
}
git --no-optional-locks --no-replace-objects -C ../wtn archive --format=tar --output="$stage/source.tar" "$bound"
mkdir "$stage/wtn"
tar -xf "$stage/source.tar" -C "$stage/wtn"
[ "$(digest "$stage/wtn/Cargo.lock")" = "$(jq -er .lock "$spec")" ]
cargo build --quiet --offline --locked --release --manifest-path "$stage/wtn/Cargo.toml" --target-dir "$stage/bin" --bin wtn
unset WTN_BOUND_NAMES
WTN_BOUND="$stage/bin/release/wtn"
WTN_BOUND_SHA256=$(digest "$WTN_BOUND")
export WTN_BOUND WTN_BOUND_SHA256
sh "$src/inspect.sh" > "$stage/1.json"
origin=$(jq -er '.wtn[0]' "$src/settlement/sources.json")
WTN_INSPECT_PIN=$(jq -er '.source' "$src/order/received.direct.json")
WTN_CANDIDATE="$src/target/received-public-$WTN_INSPECT_PIN/release/wtn"
WTN_CANDIDATE_SHA256=$(digest "$WTN_CANDIDATE")
if [ -z "${WTN:-}" ]; then WTN="$src/target/received-origin-$origin/release/wtn"; fi
export WTN WTN_CANDIDATE WTN_CANDIDATE_SHA256 WTN_INSPECT_PIN
checker="$src/target/review/release/received_check"
checker_hash=$(digest "$checker")
jq -e --arg src "$WTN_INSPECT_PIN" --arg hash "$WTN_CANDIDATE_SHA256" --arg pin "$WTN_BOUND_SHA256" --arg old "$origin" --arg a "$(digest "$WTN")" --arg b "$(digest "$src/target/review/release/received")" '.wtn==$old and .inspection.source==$src and .candidate==$hash and .loaded==[$a,$b] and .inspection.repurchase.bound==$pin' "$stage/1.json" >/dev/null
if [ "$#" -gt 0 ]; then
    for mode do
        "$checker" "$mode" > "$stage/route"
        [ "$checker_hash" = "$(digest "$checker")" ]
        jq -ces --slurpfile ref "$stage/1.json" --arg pin "$bound" --argjson mode "$mode" '
            select(length==1 and ($ref|length)==1) | .[0] | $ref[0] as $p
            | select(.v==$mode and .external_evidence==0
                and .source==[$p.wtn,$p.inspection.source,$pin]
                and .loaded==[$p.loaded[0],$p.candidate,$p.inspection.repurchase.bound,$p.loaded[1]])
        ' "$stage/route" >> "$stage/routes"
    done
    cat "$stage/routes"
    exit
fi
count=$(jq -er '.trials|select(.==3)' "$spec")
i=2
while [ "$i" -le "$count" ]; do
    "$checker" > "$stage/$i.json"
    [ "$checker_hash" = "$(digest "$checker")" ]
    i=$((i + 1))
done
jq -ces --slurpfile spec "$spec" --slurpfile cases "$src/order/received.edge.cases.json" --arg hash "$checker_hash" -f "$src/order/received.held.jq" "$stage"/[1-3].json > "$stage/result"
[ "$(wc -c < "$stage/result")" -le 2048 ]
cat "$stage/result"
