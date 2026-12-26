set -eu
umask 077
src=ecosystem/equivalence
case "$1" in
    26)
        spec=$src/order/received.approved.cases.json
        code=$(jq -er .base "$spec")
        wtn=$(jq -er .source "$spec")
        check=approved ;;
    25)
        spec=$src/current.json
        code=$(jq -er '.source[0]' "$spec")
        wtn=$(jq -er .wtn.source "$spec")
        check=current ;;
    *) exit 2 ;;
esac
ensure_commit() {
    printf '%s\n' "$3" | grep -Eq '^[0-9a-f]{40}$'
    if ! git -C "$1" --no-replace-objects cat-file -e "$3^{commit}" 2>/dev/null; then
        git -C "$1" fetch -q --no-tags --no-write-fetch-head --depth=1 "https://github.com/kimjooyoon/$2.git" "$3"
    fi
    test "$(git -C "$1" --no-replace-objects rev-parse --verify "$3^{commit}")" = "$3"
}
ensure_commit . wtn-zyme "$code"
ensure_commit ../wtn wtn "$wtn"
tmp=$(mktemp -d "$PWD/target/pair.XXXXXXXX")
trap 'rm -r "$tmp"' EXIT
git -C ../wtn --no-replace-objects archive --format=tar --output="$tmp/pin.tar" "$wtn"
tar -xf "$tmp/pin.tar" -C "$tmp"
cargo fetch --quiet --locked --target "$(sh ci/arm.sh target)" --manifest-path "$tmp/Cargo.toml"
unset ZYME_RECEIPT
if [ "${GITHUB_ACTIONS:-}" = true ] && [ -z "${CARGO_TARGET_DIR:-}" ]; then
    export ZYME_RECEIPT=1
fi
if [ "$1" = 26 ]; then
    sh "$src/$check.sh" >"$tmp/observed"
    jq -c '. as $v | range(520;524) | [62,9,.,$v]' "$tmp/observed" >"$tmp/eval"
    "${ZYME:-target/release/wtn-zyme}" 0 <"$tmp/eval" >"$tmp/decisions"
    jq -ces 'select(length==4 and all(.[];.[0]==62 and .[1][0][0]==26 and
        .[1][1][4]==false and .[1][2][0]=="input") and
        (map(.[1][0][1])==[520,521,522,523]) and (map(.[1][1][1])|unique|length)==1) |
        [.[0][1][1:7],map(.[1][0])]' "$tmp/decisions" >target/evidence/52.json
    cat "$tmp/observed"
else
    sh "$src/$check.sh" >"$tmp/observed"
    if [ "${ZYME_RECEIPT:-}" = 1 ]; then
        jq -cse --slurpfile v2 "$src/order/received.approved.cases.json" --slurpfile v1 "$spec" \
            -f ci/receipt.jq target/evidence/47.json "$tmp/observed" target/evidence/60.json target/evidence/61.json >"$tmp/pair"
    fi
    cat "$tmp/observed"
fi
