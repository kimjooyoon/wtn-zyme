set -eu
umask 077
export CARGO_BUILD_JOBS=1 CARGO_INCREMENTAL=0 LEAN_NUM_THREADS=1
export ELAN_TOOLCHAIN=leanprover/lean4:v4.34.1
unset LEAN_PATH LEAN_SRC_PATH
case "$#:${1:-}" in
    1:edits)
        exec cargo run --offline --quiet --locked --example blood -- edits ;;
    2:edits) scope=edits ;;
    3:replay) scope=replay ;;
    1:replay|2:replay) exit 2 ;;
    1:receipt) scope=receipt; mode=one ;;
    1:history) scope=history ;;
    2:history) exit 2 ;;
    2:receipt) test "$2" = suite; scope=receipt; mode=suite ;;
    1:ordered) scope=ordered; mode=one ;;
    2:ordered) test "$2" = suite; scope=ordered; mode=suite ;;
    3:ordered) test "$2" = replay; scope=ordered-replay; mode=one ;;
    2:portfolio|3:portfolio) scope=all ;;
    1:portfolio) exit 2 ;;
    3:capture) exec sh ci/blood/live.sh "$2" emit "$3" ;;
    3:ledger) scope=ledger ;;
    1:*|2:*) scope=$1 ;;
    *) exit 2 ;;
esac
stage=$(mktemp -d "${TMPDIR:-/tmp}/zyme-blood.XXXXXXXX")
stage=$(cd "$stage" && pwd -P)
trap 'rm -r "$stage"' EXIT
export ZYME_BLOOD_STAGE="$stage"
if test "$scope" = edits; then
    cargo run --offline --quiet --locked --example blood -- edits "$2"
    exit
fi
sh ci/blood/tools.sh "$stage" "$scope" "$1" >&2
if test "$scope" = history; then
    cargo run --offline --quiet --locked --example blood -- receipt history
    exit
fi
if test "$scope" = ordered || test "$scope" = ordered-replay || test "$scope" = receipt; then
    if test "$(uname -s)" = Darwin; then
        export CARGO_PROFILE_RELEASE_STRIP=${CARGO_PROFILE_RELEASE_STRIP:-none}
    fi
    if test "$scope" = receipt; then
        cargo run --offline --quiet --locked --release --example blood -- receipt "$mode"
        exit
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
        cargo run --offline --quiet --locked --example blood -- price >&2 ;;
esac
if test "$1" = portfolio; then
    if test "$(uname -s)" = Darwin; then
        export CARGO_PROFILE_RELEASE_STRIP=${CARGO_PROFILE_RELEASE_STRIP:-none}
    fi
    cargo test --quiet --offline --locked --example blood >&2
    cargo run --offline --quiet --locked --release --example blood -- ordered portfolio "$out"
else
    cargo run --offline --quiet --locked --example blood -- verify "$scope" "$out"
fi
if test "$#" = 3; then
    LEAN_PATH="$stage/objects/proof/ledger" "$ZYME_EVIDENCE" 6 "$3" >"$out/ledger.json"
fi
