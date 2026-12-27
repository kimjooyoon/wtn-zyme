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
CARGO_PROFILE_DEV_DEBUG=0 cargo build -q --locked --manifest-path "$base/formal/Cargo.toml" --target-dir "$target" --bin formal
export ZYME_FORMAL="$target/debug/formal" ZYME_WTN_GIT="$stage/wtn"
"$tool" 13 78
