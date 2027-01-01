set -eu
test "$#" = 1
root=$1/wtn-zyme
target=${CARGO_TARGET_DIR:-"$PWD/target"}
case "$target" in /*) ;; *) target="$PWD/$target" ;; esac
export CARGO_PROFILE_RELEASE_INCREMENTAL=false CARGO_PROFILE_RELEASE_STRIP=symbols
export RUSTFLAGS="-Ctarget-cpu=native"
if [ -f "$target/evidence/bridge-build.json" ]; then export CARGO_BUILD_BUILD_DIR="$target"; fi
stage=$1
set -- --quiet --release --locked --manifest-path "$root/bridge/Cargo.toml" --target-dir "$target" --example review-cost --config "$root/bridge/sparse.toml" --features sparse-phases
if [ "${GITHUB_ACTIONS:-}" = true ]; then
    test -d "$root/bridge" && test ! -L "$root/bridge" || exit 1
    for f in review.o review.bc review.d; do
        test ! -e "$root/bridge/$f" && test ! -L "$root/bridge/$f" || exit 1
    done
    cargo rustc "$@" -- --emit=obj=review.o,llvm-bc=review.bc,dep-info=review.d
else
    cargo build "$@"
fi
bin="$target/release/examples/review-cost"
sh ci/arm.sh bin "$bin"
if [ "${GITHUB_ACTIONS:-}" = true ]; then
    proof=$("${ZYME_SOURCE:-target/debug/wtn-zyme-source}" 13 85 2 "$stage" "$target")
    "$bin" "$(git rev-parse HEAD)" "$GITHUB_RUN_ID" "$GITHUB_RUN_ATTEMPT" "$proof"
else
    "$bin"
fi
