set -eu
umask 077
stage=$1
scope=$2
export GIT_NO_REPLACE_OBJECTS=1 GIT_TERMINAL_PROMPT=0
kernel=$(sed -n 's/^pub const BLOOD_LEAN_REVISION: &str = "\([0-9a-f]*\)";$/\1/p' src/lib.rs)
test "${#kernel}" = 40
blood=0.0.29
exporter=076e8e57707e813375e8f9da8bf989799ace9680
wtn=d4c2684c27a299b9b949efef13f4a07cfe0a5c04
case "$(uname -sm)" in
    "Darwin arm64")
        kit=macos-arm64
        hash=f9d08c66232ecf20ac9b57653e9556fd1f21e956e72cae2ba7cf829e303e7e86
        sdk=/Library/Developer/CommandLineTools/SDKs/MacOSX26.5.sdk
        if test -d "$sdk"; then export SDKROOT=$sdk; fi ;;
    "Linux aarch64"|"Linux arm64")
        kit=linux-arm64
        hash=7d89c373b932ae318c022644e7101fa9a2cd792ff293e76012c19abcc5b51025 ;;
    *) exit 2 ;;
esac
unpack() (
    dest=$stage/$1
    repo=$2
    commit=$3
    checkout=$4
    tree=$5
    if test "$repo" = kimjooyoon/wtn && test -d "$stage/wtn.git"; then
        checkout=$stage/wtn.git
    elif test "${BLOOD_FETCH:-0}" = 1; then
        checkout=$stage/$1.git
        git init -q --bare "$checkout"
        git -C "$checkout" fetch -q --depth 1 "https://github.com/$repo.git" "$commit"
    fi
    test "$(git -C "$checkout" rev-parse --verify "$commit^{commit}")" = "$commit"
    mkdir "$dest"
    git -C "$checkout" archive --format=tar "$commit$tree" >"$stage/$1.tar"
    tar -xf "$stage/$1.tar" -C "$dest"
)
credit() {
    if test "$scope" = receipt; then
        unpack credit kimjooyoon/wtn "$wtn" "${WTN_ROOT:-../wtn}" :src/bin/wtn-credit
        return
    fi
    unpack native kimjooyoon/wtn "$wtn" "${WTN_ROOT:-../wtn}" ""
    cp -R "$stage/native/src/bin/wtn-credit" "$stage/credit"
    manifest=$stage/native/Cargo.toml
    if test "${BLOOD_FETCH:-0}" = 1; then
        cargo fetch --quiet --locked --target "$(sh ci/arm.sh target)" --manifest-path "$manifest"
    fi
    cargo build --quiet --locked --offline --release --manifest-path "$manifest" \
        --target-dir "$stage/native-target" --bin wtn-credit
    mkdir "$stage/isolated"
    (
        cd "$stage/isolated"
        env -i HOME="$PWD" TMPDIR="$PWD" "$stage/native-target/release/wtn-credit" discovery history </dev/null
    ) >"$stage/wtn-history"
}
if test "$scope" = receipt || test "$scope" = history; then
    credit
    printf '%s\n' "$wtn" >"$stage/wtn-revision"
    exit
fi
src=${BLOOD_LEAN_ROOT:-../blood-lean}
unpack bl kimjooyoon/blood-lean "$kernel" "$src" ""
archive=${BLOOD_KIT:-$src/.tools/blood-$blood-$kit.tar.gz}
if test "${BLOOD_FETCH:-0}" = 1; then
    archive=$stage/blood.tar.gz
    curl --fail --silent --show-error --location --proto '=https' --proto-redir '=https' \
        "https://github.com/anomalyco/blood/releases/download/v$blood/blood-$blood-$kit.tar.gz" -o "$archive"
    (cd "$stage/bl" && sh scripts/kernel.sh)
else
    mkdir "$stage/bl/vendor"
    cp -R "$src/vendor/leaner" "$stage/bl/vendor/leaner"
fi
test "$(shasum -a 256 < "$archive" | cut -d ' ' -f1)" = "$hash"
mkdir "$stage/kit"
tar -xzf "$archive" -C "$stage/kit"
(
    cd "$stage/bl/vendor/leaner"
    export LC_ALL=C
    test -z "$(find . -type l -print)"
    test "$(shasum -a 256 LICENSE package.blood src/*.blood | shasum -a 256 | cut -d ' ' -f1)" = 0a82b4146501a4b9fe197a4409abdc646131bbd8f2d5b5a4b185eae9c897667e
)
(
    cd "$stage/bl"
    "$stage/kit/blood" build --release --opt 3 --lto full --offline -o "$stage/blood-lean"
)
case "$scope" in
    ordered|ordered-replay)
        unpack reference kimjooyoon/wtn "$wtn" "${WTN_ROOT:-../wtn}" :src/bin/wtn-asset/pq
        printf '%s\n' "$wtn" >"$stage/wtn-revision" ;;
esac
case "$scope" in replay|ordered-replay) exit 0 ;; esac
unpack export leanprover/lean4export "$exporter" "$src/.lake/packages/lean4export" ""
cp ci/blood/Roots.lean "$stage/export"
(
    cd "$stage/export"
    test "$(lean --githash)" = 5045d0056413266e57c625dcd7c365b10e377c52
    export LEAN_PATH=$PWD
    lean -j1 -R . -c Export.c -o Export.olean Export.lean
    lean -j1 -R . -c Roots.c -o Roots.olean Roots.lean
    leanc -O1 -o "$stage/roots" Export.c Roots.c
)
case "$scope" in
    all|wtn) unpack wtn kimjooyoon/wtn "$wtn" "${WTN_ROOT:-../wtn}" :spec/lean ;;
esac
if test "${3:-}" = portfolio; then
    credit
    unpack reference kimjooyoon/wtn "$wtn" "${WTN_ROOT:-../wtn}" :src/bin/wtn-asset/pq
    printf '%s\n' "$wtn" >"$stage/wtn-revision"
fi
case "$scope" in
    all|deals) unpack deals kimjooyoon/deals 9434e4ba4c52dd5166d0d13d4a7440be95879c92 "${DEALS_ROOT:-../deals}" :spec/lean ;;
esac
