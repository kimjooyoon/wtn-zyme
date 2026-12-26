set -eu
umask 077
level=${1:-0}
case "$level" in 0|1) ;; *) exit 2 ;; esac
case "${2:-}" in ''|[0-9]|[12][0-9]|3[01]) ;; *) exit 2 ;; esac
test "$#" -le 2 || exit 2
here=proof/induction/rewardrestart
out=$(mktemp -d "${TMPDIR:-/tmp}/zyme-rewardrestart.XXXXXXXX")
trap 'rm -r "$out"' EXIT
out=$(cd "$out" && pwd -P)
pin=$(jq -er '.source.wtn | select(test("^[0-9a-f]{40}$"))' "$here/scope.json")
mkdir "$out/origin"
git -C ../wtn --no-optional-locks --no-replace-objects archive --format=tar --output="$out/origin.tar" "$pin"
tar -xf "$out/origin.tar" -C "$out/origin"
cargo build --quiet --offline --locked --profile agent --manifest-path "$out/origin/Cargo.toml" --bin wtn --target-dir "${CARGO_TARGET_DIR:-target}/proof-rewardread-$pin"
export READ_WTN="$(cd "${CARGO_TARGET_DIR:-target}/proof-rewardread-$pin/agent" && pwd)/wtn"
cargo build --quiet --locked --offline --manifest-path ecosystem/equivalence/order/Cargo.toml --bin received --message-format=json-render-diagnostics --target-dir "${CARGO_TARGET_DIR:-target}/proof-rewardread" > "$out/reader"
READ_ZYME=$(jq -ser '[.[]|select(.reason=="compiler-artifact" and .target.name=="received")|.executable|select(.!=null)]|unique|if length==1 then .[0] else error("received") end' "$out/reader")
test -x "$READ_ZYME"
export READ_ZYME
cargo build --quiet --locked --manifest-path "$here/Cargo.toml" --bin reward-restart --target-dir "${CARGO_TARGET_DIR:-target}" --message-format=json-render-diagnostics > "$out/build"
runner=$(jq -ser '[.[] | select(.reason=="compiler-artifact" and .target.name=="reward-restart") | .executable | strings] | unique | select(length==1) | .[0]' "$out/build")
test -x "$runner"
export READ_RESTART="$out/LiveRestart.lean"
TMPDIR="$out" "$runner" "${2:-}" "$level" > "$out/report.json"
jq -e --slurpfile spec "$here/scope.json" '.rust==$spec[0].rust' "$out/report.json" > /dev/null
if test "$level" = 0; then
    cat "$out/report.json"
    exit 0
fi
sh ci/rewards/build.sh "$out" --bin reward-read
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
set -- Origin Recorded
for unit in "$@"; do
    awk '/^theorem / {print $2}' "$here/$unit.lean" > "$out/names"
    jq -er --arg unit "$unit" '.kernel.theorems[$unit][]' "$here/scope.json" | cmp - "$out/names"
    cat "$out/names" >> "$out/static"
done
grep -o '``[a-zA-Z0-9_]*' "$here/RewardRestartAudit.lean" | cut -c3- | cmp - "$out/static"
awk '/^theorem / {print $2}' "$READ_RESTART" > "$out/live"
jq -er '.kernel.live.theorems[]' "$here/scope.json" | cmp - "$out/live"
grep -o '``[a-zA-Z0-9_]*' "$READ_RESTART" | cut -c3- | cmp - "$out/live"
test "$(grep -c '^  ⟨' "$READ_RESTART")" = "$(jq -er '.rust.cases' "$here/scope.json")"
build proof/ledger Book Transitions Assets
build proof/induction/rewards Rewards
build proof Machine Validation Wire Closure
build proof/induction/snapshot Slot Quote
build proof/induction/rewardread Policy Routing Circuit RewardReadAudit
lean "$toolchain" -j1 -DwarningAsError=true -R "$out" -o "$out/LiveRead.olean" "$out/LiveRead.lean" >&2
build "$here" "$@" RewardRestartAudit
lean "$toolchain" -j1 -DwarningAsError=true -R "$out" "$READ_RESTART" >&2
count() {
    awk 'END {print NR}' "$1"
}
awk -v n="$(count "$out/static")" -v m="$(count "$out/live")" '{sub(/}$/, ""); print $0 ",\"kernel\":{\"theorems\":" n ",\"live\":" m "}}"}' "$out/report.json"
