set -eu
umask 077
level=${1:-0}
case "$level" in 0|1) ;; *) exit 2 ;; esac
case "${2:-}" in ''|[0-9]|[1-4][0-9]|5[0-8]) ;; *) exit 2 ;; esac
test "$#" -le 2 || exit 2
here=proof/induction/targetascii
out=$(mktemp -d "${TMPDIR:-/tmp}/zyme-targetascii.XXXXXXXX")
trap 'rm -r "$out"' EXIT
out=$(cd "$out" && pwd -P)
binary=target-ascii
. proof/induction/targetascii/binaries.sh
if test "$level" = 1; then export TARGET_TRACE="$out/LiveAscii.lean"; else unset TARGET_TRACE; fi
TMPDIR="$out" "$runner" "${2:-}" > "$out/report.json"
jq -e --slurpfile spec "$here/scope.json" '.rust==$spec[0].rust' "$out/report.json" > /dev/null
if test "$level" = 0; then
    cat "$out/report.json"
    exit 0
fi
jq -e --slurpfile spec "$here/scope.json" '.budget==$spec[0].budget and (.budget|length)==($spec[0].bounds|length)' "$out/report.json" > /dev/null
test "$(grep -c '^ ⟨' "$TARGET_TRACE")" = "$(jq -er '.bounds|length' "$here/scope.json")"
export LEAN_PATH="$out"
toolchain=+leanprover/lean4:v4.34.1
build() {
    dir=$1
    shift
    for unit in "$@"; do
        lean "$toolchain" -DwarningAsError=true -R "$dir" -o "$out/$unit.olean" "$dir/$unit.lean" >&2
    done
}
set -- Admission Emit Capture Bounds
for unit in "$@"; do
    awk '/^theorem / {print $2}' "$here/$unit.lean" > "$out/names"
    jq -er --arg unit "$unit" '.kernel.theorems[$unit][]' "$here/scope.json" | cmp - "$out/names"
    cat "$out/names" >> "$out/static"
done
grep -o '``[a-zA-Z0-9_]*' "$here/TargetAsciiAudit.lean" | cut -c3- | cmp - "$out/static"
awk '/^theorem / {print $2}' "$TARGET_TRACE" > "$out/live"
jq -er '.kernel.live.theorems[]' "$here/scope.json" | cmp - "$out/live"
grep -o '``[a-zA-Z0-9_]*' "$TARGET_TRACE" | cut -c3- | cmp - "$out/live"
test "$(grep -c '^  ⟨' "$TARGET_TRACE")" = "$(jq -er '.rust.cases' "$here/scope.json")"
build proof/ledger Book Transitions Assets
build proof/induction/rewards Rewards
build "$here" "$@" TargetAsciiAudit
lean "$toolchain" -j1 -DwarningAsError=true -R "$out" "$TARGET_TRACE" >&2
count() {
    awk 'END {print NR}' "$1"
}
awk -v n="$(count "$out/static")" -v m="$(count "$out/live")" '{sub(/}$/, ""); print $0 ",\"kernel\":{\"theorems\":" n ",\"live\":" m "}}"}' "$out/report.json"
