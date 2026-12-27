set -eu
umask 077
d=$1
ref=$(jq -er '[.[] | select(.[:2]==["wtn","wtn"]) | .[2]] | select(length==1) | .[0]' ci/source.json)
test "$(git -C "$d/wtn" --no-replace-objects rev-parse HEAD)" = "$ref"
src="$d/subject"
mkdir "$src"
git -C "$d/wtn" --no-replace-objects archive -o "$d/wtn.tar" "$ref"
tar -xf "$d/wtn.tar" -C "$src"
lock=$(git -C "$d/wtn" --no-replace-objects rev-parse "$ref:Cargo.lock")
test "$(git hash-object --no-filters "$src/Cargo.lock")" = "$lock"
target=${CARGO_TARGET_DIR:-"$PWD/target"}
CARGO_PROFILE_DEV_OPT_LEVEL=0 cargo build -q --locked --manifest-path "$src/Cargo.toml" --target-dir "$target" --bin wtn
test "$(git hash-object --no-filters "$src/Cargo.lock")" = "$lock"
sh ci/arm.sh bin "$target/debug/wtn"
WTN="$target/debug/wtn" sh ci/octets.sh
