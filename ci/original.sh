set -eu
umask 077
d=$1
tool=${ZYME_SOURCE:-target/debug/wtn-zyme-source}
ref=$("$tool" 13 62 wtn)
test "$(git -C "$d/wtn" --no-replace-objects rev-parse HEAD)" = "$ref"
src="$d/ledger-pair/wtn"
if [ ! -d "$src" ]; then sh ci/ledger-pairs.sh "$d"; fi
lock=$(git -C "$d/wtn" --no-replace-objects rev-parse "$ref:Cargo.lock")
test "$(git hash-object --no-filters "$src/Cargo.lock")" = "$lock"
target="$d/ledger-pair/verified"
case "$ZYME" in /*) ;; *) ZYME="$PWD/$ZYME" ;; esac
export ZYME
sh ci/arm.sh bin "$target/wtn"
sh ci/arm.sh bin "$target/wtn-trial"
WTN_TRIAL="$target/wtn-trial" sh ci/resale.sh >"$d/resale"
if [ -n "${2-}" ]; then
    "$tool" 13 67 2 "$2" "${GITHUB_RUN_ID:-0}" "${GITHUB_RUN_ATTEMPT:-1}" "$d/ledger-pairs.json" >"$d/octets"
else
    WTN="$target/wtn" sh ci/octets.sh >"$d/octets"
fi
WTN="$target/wtn" sh ci/append-oracle.sh >"$d/append"
"$tool" 13 66 "$d/octets" "$d/append"
