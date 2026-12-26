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
sh "$src/$check.sh"
