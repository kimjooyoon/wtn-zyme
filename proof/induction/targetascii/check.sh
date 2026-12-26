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
base=$(jq -er '.source.prior|select(test("^[0-9a-f]{40}$"))' "$here/scope.json")
mkdir "$out/prior"
git --no-optional-locks --no-replace-objects archive --format=tar --output="$out/prior.tar" "$base"
tar -xf "$out/prior.tar" -C "$out/prior"
build_bin() {
    cargo build --quiet --locked --offline --manifest-path "$1" --bin wtn-zyme --target-dir "$2" \
        --message-format=json-render-diagnostics > "$out/exe"
    jq -ser '[.[] | select(.reason=="compiler-artifact" and .target.name=="wtn-zyme") | .executable | strings] | unique | select(length==1) | .[0]' "$out/exe"
}
Z_PRIOR=$(build_bin "$out/prior/Cargo.toml" "${CARGO_TARGET_DIR:-target}/proof-legacy-$base")
Z_CURRENT=$(build_bin Cargo.toml "${CARGO_TARGET_DIR:-target}")
test -x "$Z_PRIOR"
test -x "$Z_CURRENT"
export Z_PRIOR Z_CURRENT
cargo build --quiet --offline --locked --manifest-path "$here/../rewardrestart/Cargo.toml" --bin target-ascii --target-dir "${CARGO_TARGET_DIR:-target}" --message-format=json-render-diagnostics > "$out/build"
runner=$(jq -ser '[.[] | select(.reason=="compiler-artifact" and .target.name=="target-ascii") | .executable | strings] | unique | select(length==1) | .[0]' "$out/build")
test -x "$runner"
if test "$level" = 1; then export TARGET_TRACE="$out/LiveAscii.lean"; else unset TARGET_TRACE; fi
TMPDIR="$out" "$runner" "${2:-}" > "$out/report.json"
jq -e --slurpfile spec "$here/scope.json" '.rust==$spec[0].rust' "$out/report.json" > /dev/null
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
set -- Admission Emit Capture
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
