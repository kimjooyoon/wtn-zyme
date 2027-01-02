set -eu
umask 077
export CARGO_BUILD_JOBS=1 CARGO_INCREMENTAL=0 LEAN_NUM_THREADS=1
export ELAN_TOOLCHAIN=leanprover/lean4:v4.34.1
unset LEAN_PATH LEAN_SRC_PATH
case "$#:${1:-}" in
    3:replay) scope=replay ;;
    1:replay|2:replay) exit 2 ;;
    1:*|2:*) scope=$1 ;;
    *) exit 2 ;;
esac
stage=$(mktemp -d "${TMPDIR:-/tmp}/zyme-blood.XXXXXXXX")
stage=$(cd "$stage" && pwd -P)
trap 'rm -r "$stage"' EXIT
export ZYME_BLOOD_STAGE="$stage"
sh ci/blood/tools.sh "$stage" "$scope" >&2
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
        cargo build --locked --offline --bin wtn-zyme --message-format=json-render-diagnostics > "$stage/build"
        cargo run --offline --quiet --locked --example blood -- price >&2 ;;
esac
cargo run --offline --quiet --locked --example blood -- verify "$scope" "$out"
