set -eu
umask 077
export CARGO_INCREMENTAL=0
if test "${GITHUB_ACTIONS:-}" != true; then export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-1}"; fi
if test "$1" = rewardrevision; then export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-bridge/target}"; fi
out=$(mktemp -d "${TMPDIR:-/tmp}/zyme-live.XXXXXXXX")
trap 'rm -r "$out"' EXIT
ZYME_LIVE_STAGE=$(cd "$out" && pwd -P)
export ZYME_LIVE_STAGE
cargo run --quiet --offline --locked --example blood -- witness "$@"
