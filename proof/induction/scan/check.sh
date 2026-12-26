set -eu
umask 077
level=${1:-1}
case "$level" in 0|1) ;; *) exit 2 ;; esac
case "${2:-}" in ''|[0-9]|[1-9][0-9]|1[0-2][0-9]) ;; 13[0-9]) test "$level" = 1 || exit 2 ;; *) exit 2 ;; esac
test "$#" -le 2 || exit 2
here=proof/induction/scan
out=$(mktemp -d "${TMPDIR:-/tmp}/zyme-scan.XXXXXXXX")
trap 'rm -r "$out"' EXIT
out=$(cd "$out" && pwd -P)
cargo build --quiet --offline --locked --manifest-path "$here/../feedback/Cargo.toml" --bin direct-scan \
    --target-dir "${CARGO_TARGET_DIR:-target}" --message-format=json-render-diagnostics > "$out/build"
runner=$(jq -ser '[.[] | select(.reason=="compiler-artifact" and .target.name=="direct-scan") | .executable | strings] | unique | select(length==1) | .[0]' "$out/build")
test -x "$runner"
unset SCAN_TRACE
if test "$level" = 1; then export SCAN_TRACE="$out/ScanCases.lean"; fi
TMPDIR="$out" "$runner" "${2:-}" > "$out/report.json"
jq -e --arg level "$level" --slurpfile spec "$here/scope.json" '$spec[0].differential as $d | del(.evidence)==($d.expected + $d.levels[$level])' "$out/report.json" > /dev/null
if test "$level" = 0; then
    jq -c '.+{ok:true,kernel_cases:0}' "$out/report.json"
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
set -- Scan Refine Boundary First
for unit in "$@"; do
    awk '/^theorem / {print $2}' "$here/$unit.lean" >> "$out/static"
done
sort "$out/static" > "$out/sorted"
jq -er '.kernel[][]' "$here/scope.json" | sort | cmp - "$out/sorted"
grep -h -o '``Scan\.[a-zA-Z0-9_]*' "$here/Boundary.lean" "$here/First.lean" | cut -d. -f2 | sort | cmp - "$out/sorted"
awk '/^theorem / {print $2}' "$SCAN_TRACE" > "$out/live"
grep -o '``[a-zA-Z0-9_]*' "$SCAN_TRACE" | cut -c3- | cmp - "$out/live"
short=$(jq -er '.short_cases' "$out/report.json")
faults=$(jq -er '.short_faults-.empty' "$out/report.json")
pairs=$(jq -er '.boundary_cases/2' "$out/report.json")
packets=$(jq -er '.packets' "$out/report.json")
for name in valid hot; do
    test "$(grep -c "^$name[0-9]" "$out/live")" = "$packets"
done
for name in full cap capFault; do
    test "$(grep -c "^$name[0-9]" "$out/live")" = "$pairs"
done
test "$(grep -c '^result[0-9]' "$out/live")" = "$short"
test "$(grep -c '^failure[0-9]' "$out/live")" = "$faults"
build proof/ledger Book Transitions Assets Trace Bounds Frame Commit Compact Projection Incremental
build proof Machine Validation Wire Closure
build proof/induction Adaptive Publish Witness Simulation Guarded Compiler Audit
build proof/induction/direct Direct Credits Evidence
build proof/induction/rewards Rewards
build "$here" "$@"
check_lean() {
    lean "$toolchain" -j1 -DwarningAsError=true -R "$out" "$1"
}
check_lean "$SCAN_TRACE" >&2
awk '
    /^import |^open |^def q0 |^theorem valid0 |^theorem hot0 |^def observed110 |^def rows111 |^def sink111 /{print}
    /^def observed111 /{print "def observed111 : Scan.Trace := observed110"}
    /^theorem result111 /{print;exit}' "$SCAN_TRACE" > "$out/Swapped.lean"
if check_lean "$out/Swapped.lean" > "$out/mutation.log" 2>&1; then exit 1; fi
grep -q 'Scan.scan Book.step .* rows111 = observed111' "$out/mutation.log"
grep -q '^is false' "$out/mutation.log"
static=$(awk 'END {print NR}' "$out/static")
live=$(awk 'END {print NR}' "$out/live")
jq -c --argjson s "$static" --argjson l "$live" \
    '.+{ok:true,kernel_cases:(.short_cases+.boundary_cases),kernel:{theorems:$s,live:$l,rejected:1}}' "$out/report.json"
