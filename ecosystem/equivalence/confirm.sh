set -eu
if [ "$#" -eq 0 ]; then set -- 22; fi
previous=0
for mode do
    case "$mode" in
        22|23|24|25) [ "$mode" -gt "$previous" ] ;;
        *) exit 1 ;;
    esac
    previous=$mode
done
umask 077
export CARGO_ENCODED_RUSTFLAGS='' RUSTFLAGS=''
src="$PWD/ecosystem/equivalence"
spec="$src/order/received.confirm.cases.json"
source=$(jq -er '.source|select(test("^[0-9a-f]{40}$"))' "$spec")
tree=$(git --no-optional-locks --no-replace-objects -C ../wtn rev-parse "$source^{tree}")
[ "$tree" = "$(jq -er '.tree' "$spec")" ]
mkdir -p "$src/target"
stage=$(mktemp -d "$src/target/recovery.XXXXXXXX")
trap 'rm -R "$stage"' EXIT
trap 'exit 1' HUP INT TERM
digest() {
    openssl dgst -sha256 -r "$1" | awk '{print $1}'
}
git --no-optional-locks --no-replace-objects -C ../wtn archive --format=tar --output="$stage/source.tar" "$source"
mkdir "$stage/wtn"
tar -xf "$stage/source.tar" -C "$stage/wtn"
[ "$(digest "$stage/wtn/Cargo.lock")" = "$(jq -er '.lock' "$spec")" ]
target="$src/target/received-confirm-$source"
cargo build --quiet --locked --offline --release --manifest-path "$stage/wtn/Cargo.toml" --target-dir "$target" --bin wtn
unset WTN_BOUND WTN_BOUND_SHA256 WTN_BOUND_NAMES
sh "$src/inspect.sh" >"$stage/inspect"
WTN_INSPECT_PIN=$(jq -er '.source' "$src/order/received.direct.json")
WTN_CANDIDATE="$src/target/received-public-$WTN_INSPECT_PIN/release/wtn"
WTN_CANDIDATE_SHA256=$(digest "$WTN_CANDIDATE")
origin=$(jq -er '.wtn[0]' "$src/settlement/sources.json")
if [ -z "${WTN:-}" ]; then WTN="$src/target/received-origin-$origin/release/wtn"; fi
WTN_BOUND="$target/release/wtn"
WTN_BOUND_SHA256=$(digest "$WTN_BOUND")
export WTN WTN_CANDIDATE WTN_CANDIDATE_SHA256 WTN_INSPECT_PIN WTN_BOUND WTN_BOUND_SHA256
checker="$src/target/review/release/received_check"
before=$(digest "$checker")
for mode do
    case "$mode" in
        22) policy=confirm ;;
        23) policy=span ;;
        24) policy=follow ;;
        25) policy=sequence ;;
    esac
    cases="$src/order/received.$policy.cases.json"
    "$checker" "$mode" >"$stage/result"
    [ "$before" = "$(digest "$checker")" ]
    [ "$(wc -c < "$stage/result")" -le 4096 ]
    if [ "$mode" -ge 24 ]; then
        jq -ce --slurpfile host "$src/order/received.cases.json" -f "$src/order/received.follow.jq" "$stage/result" > /dev/null
        jq -cj '[.confirmation.metrics[]|[.pair,.size]]' "$stage/result" > "$stage/pairs"
        [ "$(digest "$stage/pairs")" = "$(jq -er .expected.series "$cases")" ]
    fi
    jq -ces --slurpfile cfg "$cases" --slurpfile prior "$stage/inspect" --arg old "$origin" --arg pair "$WTN_INSPECT_PIN" \
        --arg a "$(digest "$WTN")" --arg b "$WTN_CANDIDATE_SHA256" --arg c "$WTN_BOUND_SHA256" \
        --arg d "$(digest "$src/target/review/release/received")" --arg code "$(digest "$src/order/received.$policy.json")" \
        --arg sha "$source" --argjson mode "$mode" '
        select(length==1 and ($prior|length)==1 and ($cfg|length)==1) | .[0] | $prior[0] as $p | $cfg[0] as $s
        | select(.v==$mode and $s.v==$mode and .external_evidence==0 and $p.wtn==$old and $p.inspection.source==$pair
            and $p.loaded==[$a,$d] and $p.candidate==$b and .loaded==[$a,$b,$c,$d]
            and .source==[$old,$pair,$sha] and .confirmation.policy==$code
            and .confirmation.source==$sha and .confirmation.checks==$s.expected
            and (.confirmation.metrics|length)==($s.bench|length)
            and ($mode==22 or $s.source=="received.confirm.cases.json#source")
            and ($mode!=23 or .confirmation.metrics[2].met[2:]==[true,true])
            and ($mode<24 or (.confirmation.metrics|map(.raw))==$s.raw)
            and ($mode!=25 or ((.confirmation.metrics|all(.size[1]==1)) and .confirmation.metrics[0].met[2:]==[true,true])))
    ' "$stage/result" >>"$stage/results"
done
cat "$stage/results"
