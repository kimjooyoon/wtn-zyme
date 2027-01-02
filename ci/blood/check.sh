set -eu
umask 077
export CARGO_BUILD_JOBS=1 CARGO_INCREMENTAL=0 LEAN_NUM_THREADS=1
export ELAN_TOOLCHAIN=leanprover/lean4:v4.34.1
unset LEAN_PATH LEAN_SRC_PATH
case "$#:${1:-}" in
    3:replay) scope=replay ;;
    1:replay|2:replay) exit 2 ;;
    1:ordered) scope=ordered; mode=one ;;
    2:ordered) test "$2" = suite; scope=ordered; mode=suite ;;
    3:ordered) test "$2" = replay; scope=ordered-replay; mode=one ;;
    2:portfolio) scope=all ;;
    1:portfolio) exit 2 ;;
    1:*|2:*) scope=$1 ;;
    *) exit 2 ;;
esac
stage=$(mktemp -d "${TMPDIR:-/tmp}/zyme-blood.XXXXXXXX")
stage=$(cd "$stage" && pwd -P)
trap 'rm -r "$stage"' EXIT
export ZYME_BLOOD_STAGE="$stage"
sh ci/blood/tools.sh "$stage" "$scope" "$1" >&2
if test "$scope" = ordered || test "$scope" = ordered-replay; then
    if test "$(uname -s)" = Darwin; then
        export CARGO_PROFILE_RELEASE_STRIP=${CARGO_PROFILE_RELEASE_STRIP:-none}
    fi
    if test "$scope" = ordered; then set --; else set -- "$3"; fi
    cargo run --offline --quiet --locked --release --example blood -- ordered "$mode" "$@"
    exit
fi
if test "$scope" = replay; then
    cargo run --offline --quiet --locked --example blood -- replay "$2" "$3"
    exit
fi
out=${2:-$stage/reports}
mkdir -- "$out"
case "$scope" in
    all|bytes)
        mkdir "$stage/bytes"
        sed -n '/^specialize!($/,/^);$/p' src/agent/packed.rs > "$stage/tables.rs"
        target=${CARGO_TARGET_DIR:-$PWD/target}
        case "$target" in /*) ;; *) target="$PWD/$target" ;; esac
        CARGO_BUILD_BUILD_DIR="$target" cargo build --locked --offline --target-dir "$target" \
            --bin wtn-zyme --message-format=json-render-diagnostics > "$stage/build"
        cargo run --offline --quiet --locked --example blood -- price >&2 ;;
esac
if test "$1" = portfolio; then
    if test "$(uname -s)" = Darwin; then
        export CARGO_PROFILE_RELEASE_STRIP=${CARGO_PROFILE_RELEASE_STRIP:-none}
    fi
    cargo test --quiet --offline --locked --example blood >&2
    cargo run --offline --quiet --locked --release --example blood -- verify all "$out" >"$out/verified.json"
    cargo run --offline --quiet --locked --release --example blood -- ordered suite "$out/floortrace"
    exit
fi
cargo run --offline --quiet --locked --example blood -- verify "$scope" "$out"
