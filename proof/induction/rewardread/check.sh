set -eu
level=${1:-0}
case "$level" in 0|1) ;; *) exit 2 ;; esac
if test "$#" != 0; then shift; fi
case "$#" in 0|2) ;; *) exit 2 ;; esac
for arg in "$@"; do case "$arg" in ''|*[!0-9]*) exit 2 ;; esac; done
here=proof/induction/rewardread
out=$(mktemp -d "${TMPDIR:-/tmp}/zyme-rewardread.XXXXXXXX")
trap 'rm -r "$out"' EXIT
sh ci/rewards/build.sh "$out" --bin reward-read
export READ_CASES="$out/LiveRead.lean"
"$out/reward-read" "$@" > "$out/report.json"
jq -e --slurpfile scope "$here/scope.json" '.rust == $scope[0].rust' "$out/report.json" > /dev/null
if test "$level" = 0; then
    cat "$out/report.json"
    exit 0
fi
export LEAN_PATH="$out"
toolchain=+leanprover/lean4:v4.34.1
build() {
    dir=$1
    shift
    for unit in "$@"; do
        lean "$toolchain" -DwarningAsError=true -R "$dir" -o "$out/$unit.olean" "$dir/$unit.lean" >&2
    done
}
set -- Policy Routing Circuit
for unit in "$@"; do
    awk '/^theorem / {print $2}' "$here/$unit.lean" > "$out/names"
    jq -er --arg unit "$unit" '.kernel.theorems[$unit][]' "$here/scope.json" | cmp - "$out/names"
    cat "$out/names" >> "$out/static"
done
grep -o '``[a-zA-Z0-9_]*' "$here/RewardReadAudit.lean" | cut -c3- | cmp - "$out/static"
awk '/^theorem / {print $2}' "$READ_CASES" > "$out/live"
jq -er '.kernel.live.theorems[]' "$here/scope.json" | cmp - "$out/live"
grep -o '``[a-zA-Z0-9_]*' "$READ_CASES" | cut -c3- | cmp - "$out/live"
build proof/ledger Book Transitions Assets
build proof/induction/rewards Rewards
build proof Machine Validation Wire Closure
build proof/induction/snapshot Slot Quote
build "$here" "$@" RewardReadAudit
lean "$toolchain" -j1 -DwarningAsError=true -R "$out" "$READ_CASES" >&2
count() {
    awk 'END {print NR}' "$1"
}
awk -v n="$(count "$out/static")" -v m="$(count "$out/live")" '{sub(/}$/, ""); print $0 ",\"kernel\":{\"theorems\":" n ",\"live\":" m "}}"}' "$out/report.json"
