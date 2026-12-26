set -eu
umask 077
level=${1:-0}
case "$level" in 0|1) ;; *) exit 2 ;; esac
case "${2:-}" in ''|[0-9]|[1-3][0-9]|4[0-7]) ;; *) exit 2 ;; esac
test "$#" -le 2 || exit 2
here=proof/induction/targethistory
out=$(mktemp -d "${TMPDIR:-/tmp}/zyme-targethistory.XXXXXXXX")
trap 'rm -r "$out"' EXIT
out=$(cd "$out" && pwd -P)
binary=target-history
. proof/induction/targetascii/binaries.sh
pin=$(jq -er '.source.wtn|select(test("^[0-9a-f]{40}$"))' "$here/scope.json")
mkdir "$out/wtn"
git -C ../wtn --no-optional-locks --no-replace-objects archive --format=tar --output="$out/wtn.tar" "$pin"
tar -xf "$out/wtn.tar" -C "$out/wtn"
cargo build --quiet --locked --offline --manifest-path "$out/wtn/Cargo.toml" --bin wtn --profile agent \
    --target-dir "${CARGO_TARGET_DIR:-target}/proof-rewardread-$pin"
READ_HISTORY=$(cd "${CARGO_TARGET_DIR:-target}/proof-rewardread-$pin/agent" && pwd -P)/wtn
test -x "$READ_HISTORY"
export READ_HISTORY
if test "$level" = 1; then export HISTORY_TRACE="$out/LiveHistory.lean"; else unset HISTORY_TRACE; fi
TMPDIR="$out" "$runner" "${2:-}" > "$out/report.json"
jq -e --slurpfile spec "$here/scope.json" '.rust==$spec[0].rust' "$out/report.json" > /dev/null
if test "$level" = 0; then
    cat "$out/report.json"
    exit 0
fi
CARGO_NET_OFFLINE=true sh ci/rewards/build.sh "$out" --bin reward-read
READ_CASES="$out/LiveRead.lean" "$out/reward-read" > "$out/receipt.json"
jq -e --slurpfile spec proof/induction/rewardread/scope.json '.rust==$spec[0].rust' "$out/receipt.json" > /dev/null
export LEAN_PATH="$out"
toolchain=+leanprover/lean4:v4.34.1
build() {
    dir=$1
    shift
    for unit in "$@"; do
        lean "$toolchain" -DwarningAsError=true -R "$dir" -o "$out/$unit.olean" "$dir/$unit.lean" >&2
    done
}
set -- Membership
for unit in "$@"; do
    awk '/^theorem / {print $2}' "$here/$unit.lean" > "$out/names"
    jq -er --arg unit "$unit" '.kernel.theorems[$unit][]' "$here/scope.json" | cmp - "$out/names"
    cat "$out/names" >> "$out/static"
done
grep -o '``[a-zA-Z0-9_]*' "$here/TargetHistoryAudit.lean" | cut -c3- | cmp - "$out/static"
awk '/^theorem / {print $2}' "$HISTORY_TRACE" > "$out/live"
jq -er '.kernel.live.theorems[]' "$here/scope.json" | cmp - "$out/live"
grep -o '``[a-zA-Z0-9_]*' "$HISTORY_TRACE" | cut -c3- | cmp - "$out/live"
test "$(grep -c '^  ⟨' "$HISTORY_TRACE")" = "$(jq -er '.rust.cases' "$here/scope.json")"
build proof/ledger Book Transitions Assets
build proof/induction/rewards Rewards
build proof Machine Validation Wire Closure
build proof/induction/snapshot Slot Quote
build proof/induction/rewardread Policy Routing Circuit RewardReadAudit
lean "$toolchain" -j1 -DwarningAsError=true -R "$out" -o "$out/LiveRead.olean" "$out/LiveRead.lean" >&2
build "$here" "$@" TargetHistoryAudit
lean "$toolchain" -j1 -DwarningAsError=true -R "$out" "$HISTORY_TRACE" >&2
count() {
    awk 'END {print NR}' "$1"
}
awk -v n="$(count "$out/static")" -v m="$(count "$out/live")" '{sub(/}$/, ""); print $0 ",\"kernel\":{\"theorems\":" n ",\"live\":" m "}}"}' "$out/report.json"
