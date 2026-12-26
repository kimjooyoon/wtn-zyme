set -eu
level=${1:-0}
case "$level" in 0|1) ;; *) exit 2 ;; esac
case "${2:-}" in *[!0-9]*) exit 2 ;; esac
test "$#" -le 2 || exit 2
here=proof/induction/handles
out=$(mktemp -d "${TMPDIR:-/tmp}/zyme-handles.XXXXXXXX")
trap 'rm -r "$out"' EXIT
cp "$here/runner.rs" "$here/scope.json" "$out/"
cp -R "$here/runner" "$out/"
cargo build --quiet --locked --lib --message-format=json-render-diagnostics > "$out/artifacts"
artifact() {
    jq -ser --arg name "$1" '[.[]|select(.reason=="compiler-artifact" and .target.name==$name)|.filenames[]|select(endswith(".rlib"))]|unique|if length==1 then .[0] else error($name) end' "$out/artifacts"
}
serde_json=$(artifact serde_json)
zyme=$(artifact wtn_zyme)
selected=${2:-}
set --
if test "$level" = 1; then
    cp "$here/live.rs" "$out/"
    export HANDLE_CASES="$out/LiveHandles.lean"
    set -- --cfg kernel
fi
rustc --edition 2024 -Dwarnings -Coverflow-checks=yes -L "dependency=$(dirname "$serde_json")" \
    --extern "serde_json=$serde_json" --extern "wtn_zyme=$zyme" "$@" "$out/runner.rs" -o "$out/runner"
"$out/runner" "$selected" > "$out/report.json"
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
set -- HandleStore HandleAge HandleProjection HandleIdentity HandleChecks
for unit in "$@"; do
    awk '/^theorem / {print $2}' "$here/$unit.lean" > "$out/names"
    jq -er --arg unit "$unit" '.kernel.theorems[$unit][]' "$out/scope.json" | cmp - "$out/names"
    cat "$out/names" >> "$out/all"
done
grep -o '``[a-zA-Z0-9_]*' "$here/HandleAudit.lean" | cut -c3- | cmp - "$out/all"
build proof Machine Validation Wire Closure Budget
build proof/induction/refine Review Progress Verified Window
build "$here" "$@" HandleAudit
lean "$toolchain" -j1 -DwarningAsError=true -R "$out" "$HANDLE_CASES" >&2
jq -c --argjson count "$(awk 'END {print NR}' "$out/all")" '.kernel.theorems=$count' "$out/report.json"
