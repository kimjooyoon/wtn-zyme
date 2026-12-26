set -eu
level=${1:-0}
case "$level" in 0|1) ;; *) exit 2 ;; esac
case "${2:-}" in *[!0-9]*) exit 2 ;; esac
test "$#" -le 2 || exit 2
here=proof/induction/comparison
out=$(mktemp -d "${TMPDIR:-/tmp}/zyme-comparison.XXXXXXXX")
trap 'rm -r "$out"' EXIT
cargo build --quiet --locked --lib --message-format=json-render-diagnostics --target-dir "${CARGO_TARGET_DIR:-target}" > "$out/artifacts"
artifact() {
    jq -ser --arg name "$1" '[.[]|select(.reason=="compiler-artifact" and .target.name==$name)|.filenames[]|select(endswith(".rlib"))]|unique|if length==1 then .[0] else error($name) end' "$out/artifacts"
}
serde_json=$(artifact serde_json)
zyme=$(artifact wtn_zyme)
sha2=$(artifact sha2)
awk '/^impl Flow /{exit} /^#\[derive/{copy=1} copy' src/flow/compare.rs > "$out/primitive.rs"
export COMPARATOR="$out/primitive.rs" COMPARE_CASES="$out/LiveCompare.lean"
rustc --edition 2024 -Dwarnings -Coverflow-checks=yes -L "dependency=$(dirname "$serde_json")" \
    --extern "serde_json=$serde_json" --extern "wtn_zyme=$zyme" --extern "sha2=$sha2" "$here/runner.rs" -o "$out/runner"
"$out/runner" "${2:-}" "$level" > "$out/report.json"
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
set -- Comparison
for unit in "$@"; do
    awk '/^theorem / {print $2}' "$here/$unit.lean" > "$out/names"
    jq -er --arg unit "$unit" '.kernel.theorems[$unit][]' "$here/scope.json" | cmp - "$out/names"
    cat "$out/names" >> "$out/static"
done
grep -o '``[a-zA-Z0-9_]*' "$here/ComparisonAudit.lean" | cut -c3- | cmp - "$out/static"
awk '/^theorem / {print $2}' "$COMPARE_CASES" > "$out/live"
jq -er '.kernel.live.theorems[]' "$here/scope.json" | cmp - "$out/live"
grep -o '``[a-zA-Z0-9_]*' "$COMPARE_CASES" | cut -c3- | cmp - "$out/live"
test "$(grep -c '^    Comparison.compare ' "$COMPARE_CASES")" = "$(jq -er '.kernel.live.cases' "$here/scope.json")"
build "$here" "$@" ComparisonAudit
lean "$toolchain" -j1 -DwarningAsError=true -R "$out" "$COMPARE_CASES" >&2
count() {
    awk 'END {print NR}' "$1"
}
jq -c --argjson n "$(count "$out/static")" --argjson m "$(count "$out/live")" '.kernel={theorems:$n,live:$m}' "$out/report.json"
