set -eu
umask 077
level=${1:-1}
case "$level" in 0|1) ;; *) exit 2 ;; esac
case "${2:-}" in ''|[0-9]|[1-4][0-9]) ;; *) exit 2 ;; esac
test "$#" -le 2 || exit 2
here=proof/induction/feedback
out=$(mktemp -d "${TMPDIR:-/tmp}/zyme-feedback.XXXXXXXX")
trap 'rm -r "$out"' EXIT
out=$(cd "$out" && pwd -P)
cargo build --quiet --offline --locked --manifest-path "$here/Cargo.toml" --bin feedback \
    --target-dir "${CARGO_TARGET_DIR:-target}" --message-format=json-render-diagnostics > "$out/build"
runner=$(jq -ser '[.[] | select(.reason=="compiler-artifact" and .target.name=="feedback") | .executable | strings] | unique | select(length==1) | .[0]' "$out/build")
test -x "$runner"
unset FEEDBACK_TRACE
if test "$level" = 1; then export FEEDBACK_TRACE="$out/FeedbackCases.lean"; fi
TMPDIR="$out" "$runner" "${2:-}" > "$out/report.json"
jq -e --slurpfile spec "$here/scope.json" 'del(.evidence)==$spec[0].differential.expected' "$out/report.json" > /dev/null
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
set -- Buffer Stream Preserve Engines Cut
for unit in "$@"; do
    awk '/^theorem / {print $2}' "$here/$unit.lean" >> "$out/static"
done
sort "$out/static" > "$out/sorted"
jq -er '.kernel[][]' "$here/scope.json" | sort | cmp - "$out/sorted"
grep -h -o '``Feedback\.[a-zA-Z0-9_]*' "$here/Engines.lean" "$here/Cut.lean" | cut -d. -f2 | sort | cmp - "$out/sorted"
awk '/^theorem / {print $2}' "$FEEDBACK_TRACE" > "$out/live"
grep -o '``[a-zA-Z0-9_]*' "$FEEDBACK_TRACE" | cut -c3- | cmp - "$out/live"
cases=$(jq -er '.cases' "$out/report.json")
decisive=$(jq -er '.decisive' "$out/report.json")
packets=$(jq -er '.packets' "$out/report.json")
for name in valid config indirect; do
    test "$(grep -c "^$name[0-9]" "$out/live")" = "$packets"
done
test "$(grep -c '^result[0-9]' "$out/live")" = "$cases"
test "$(grep -c '^decisive[0-9]' "$out/live")" = "$decisive"
build proof/ledger Book Transitions Assets Trace Bounds Frame Commit Compact Projection Incremental
build proof Machine Validation Wire Closure
build proof/induction Adaptive Publish Witness Simulation Guarded Compiler Audit
build proof/induction/direct Direct Credits Evidence
build proof/induction/scan Scan Refine
build proof/induction/rewards Rewards
build "$here" "$@"
check_lean() {
    lean "$toolchain" -j1 -DwarningAsError=true -R "$out" "$1"
}
check_lean "$FEEDBACK_TRACE" >&2
awk '/^def rows0 /{drop=1} /^def rows1 /{drop=0} !drop{print} /^theorem result1 /{exit}' "$FEEDBACK_TRACE" |
    sed 's/⟨19,⟨3,/⟨19,⟨14,/' > "$out/Rejected.lean"
if check_lean "$out/Rejected.lean" > "$out/rejection" 2>&1; then exit 1; fi
grep -q 'Feedback.execute .* rows1 = r1' "$out/rejection"
grep -q '^is false' "$out/rejection"
static=$(awk 'END {print NR}' "$out/static")
live=$(awk 'END {print NR}' "$out/live")
jq -c --argjson s "$static" --argjson l "$live" \
    '.+{ok:true,kernel_cases:.cases,kernel:{theorems:$s,live:$l,rejected:1}}' "$out/report.json"
