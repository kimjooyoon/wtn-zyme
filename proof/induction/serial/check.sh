set -eu
here=proof/induction/serial
out=$(mktemp -d "${TMPDIR:-/tmp}/zyme-serial.XXXXXXXX")
trap 'rm -r "$out"' EXIT
export LEAN_PATH="$out"
toolchain=+leanprover/lean4:v4.34.1
build() {
    dir=$1
    shift
    for unit in "$@"; do
        lean "$toolchain" -DwarningAsError=true -R "$dir" -o "$out/$unit.olean" "$dir/$unit.lean" >&2
    done
}
build proof Machine Validation Wire Closure Encoding Budget
build proof/induction/refine Review Progress Verified Window
build proof/induction/handles HandleStore HandleAge HandleProjection HandleIdentity HandleChecks HandleAudit
build "$here" SerialHistory
awk '/^theorem / {print $2}' "$here/SerialHistory.lean" > "$out/names"
grep -o '``[a-zA-Z0-9_]*' "$here/SerialHistory.lean" | cut -c3- | cmp - "$out/names"
jq -Rsc '{history:split("\n")|map(select(length>0))|length}' "$out/names"
