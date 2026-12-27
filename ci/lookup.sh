set -eu
umask 077
stage=$1
target=$2
tool=$3
base=$stage/ledger-pair
test -d "$base/formal"
test -f "$base/pins"
if ! rustup which rust-analyzer >/dev/null 2>&1; then
    test "${GITHUB_ACTIONS:-}" = true
    rustup component add rust-analyzer >&2
fi
export CARGO_HOME=${CARGO_HOME:-"$HOME/.cargo"} RUSTUP_HOME=${RUSTUP_HOME:-"$HOME/.rustup"}
export PATH="$(dirname "$(rustup which rust-analyzer)"):$PATH"
export CARGO_PROFILE_DEV_DEBUG=0
sh ci/observe.sh 4 formal.build "$base/times" cargo build -q --locked --manifest-path "$base/formal/Cargo.toml" --target-dir "$target" --bin formal
export ZYME_FORMAL="$target/debug/formal" ZYME_WTN_GIT="$stage/wtn"
export ZYME_INDEX="$target/zyme-scip"
sh ci/observe.sh 5 formal.index "$base/times" "$tool" 13 78 1 >"$base/initial"
probe=$("$tool" 13 78 2 "$base/initial")
case "$probe" in
    true) sh ci/observe.sh 6 formal.reuse "$base/times" "$tool" 13 78 1 >"$base/reuse" ;;
    false) test ! -e "$base/reuse" ;;
    *) exit 1 ;;
esac
cat "$base/initial"
