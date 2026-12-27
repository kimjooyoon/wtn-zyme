set -eu
umask 077
d=$1
tool=${ZYME_SOURCE:-target/debug/wtn-zyme-source}
ref=$("$tool" 13 62 wtn)
test "$(git -C "$d/wtn" --no-replace-objects rev-parse HEAD)" = "$ref"
src="$d/subject"
mkdir "$src"
git -C "$d/wtn" --no-replace-objects archive -o "$d/wtn.tar" "$ref"
tar -xf "$d/wtn.tar" -C "$src"
lock=$(git -C "$d/wtn" --no-replace-objects rev-parse "$ref:Cargo.lock")
test "$(git hash-object --no-filters "$src/Cargo.lock")" = "$lock"
target=${CARGO_TARGET_DIR:-"$PWD/target"}
case "$target" in /*) ;; *) target="$PWD/$target" ;; esac
case "$ZYME" in /*) ;; *) ZYME="$PWD/$ZYME" ;; esac
export ZYME
CARGO_PROFILE_DEV_OPT_LEVEL=0 cargo build -q --locked --manifest-path "$src/Cargo.toml" --target-dir "$target" --bin wtn --bin wtn-trial
test "$(git hash-object --no-filters "$src/Cargo.lock")" = "$lock"
sh ci/arm.sh bin "$target/debug/wtn"
sh ci/arm.sh bin "$target/debug/wtn-trial"
WTN_TRIAL="$target/debug/wtn-trial" sh ci/resale.sh >"$d/resale"
WTN="$target/debug/wtn" sh ci/octets.sh >"$d/octets"
WTN="$target/debug/wtn" sh ci/append-oracle.sh >"$d/append"
"$tool" 13 66 "$d/octets" "$d/append"
