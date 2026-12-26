set -eu
umask 077
here=proof/induction/ordered
spec="$here/scope.json"
level=${1:-1}
pick=${2:-}
case "$level" in 0|1) ;; *) exit 2 ;; esac
case "$pick" in ''|[0-9]|[1-9][0-9]|[1-9][0-9][0-9]) ;; *) exit 2 ;; esac
test "$#" -le 2 || exit 2
if test -n "$pick"; then test "$pick" -lt "$(jq -er .differential.expected.cases "$spec")" || exit 2; fi
out=$(mktemp -d "${TMPDIR:-/tmp}/zyme-ordered.XXXXXXXX")
trap 'rm -r "$out"' EXIT
out=$(cd "$out" && pwd -P)
target=${CARGO_TARGET_DIR:-target}
if test -z "${ZYME:-}"; then
    cargo build --quiet --locked --offline --bin wtn-zyme --release --target-dir "$target"
    ZYME="$target/release/wtn-zyme"
fi
test -x "$ZYME"
case "$(file -Lb "$ZYME")" in *Mach-O*|*ELF*) ;; *) exit 2 ;; esac
ZYME=$(cd "$(dirname "$ZYME")" && pwd -P)/$(basename "$ZYME")
export ZYME
cargo build --quiet --locked --offline -p serde_json -p rmp-serde -p sha2 -p hex --target-dir "$target"
set -- --edition 2024 -Dwarnings -L "dependency=$target/debug/deps"
for lib in serde_json rmp_serde sha2 hex; do
    set -- "$@" --extern "$lib=$target/debug/lib$lib.rlib"
done
rustc "$@" "$here/runner.rs" -o "$out/check"
unset ORDERED_TRACE
if test "$level" = 1; then export ORDERED_TRACE="$out/Live.lean"; fi
TMPDIR="$out" "$out/check" "$pick" >"$out/report"
jq -e --slurpfile spec "$spec" --arg id "$pick" '
    del(.evidence)==$spec[0].differential.expected and
    (.direct|add)==.cases and (.query+.budget)==.cases and
    .rejected==($spec[0].replay.controls|length) and
    (if $id=="" then .evidence==null else .evidence[0]==($id|tonumber) end)' "$out/report" >/dev/null
if test "$level" = 0; then
    jq -c '.+{ok:true,kernel:null}' "$out/report"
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
set -- Ordered Replay Capacity Links
for unit in "$@"; do
    awk '/^theorem / {print $2}' "$here/$unit.lean" > "$out/names"
    jq -er --arg unit "$unit" '.kernel.static[$unit][]' "$spec" | cmp - "$out/names"
    grep -o '``Ordered\.[a-zA-Z0-9_]*' "$here/$unit.lean" | cut -d. -f2 | cmp - "$out/names"
    cat "$out/names" >> "$out/static"
done
awk '/^theorem / {print $2}' "$ORDERED_TRACE" > "$out/live"
grep -Eo '``(result|policy)[0-9]+' "$ORDERED_TRACE" | cut -c3- | cmp - "$out/live"
{
    jq -er 'range(.cases) | "result\(.)"' "$out/report"
    jq -er 'range(.kernel.policies) | "policy\(.)"' "$spec"
} | cmp - "$out/live"
build proof/ledger Book Transitions Assets
build proof/induction/rewards Rewards
build "$here" "$@"
kernel() {
    lean "$toolchain" -j1 -DwarningAsError=true -R "$out" "$1"
}
kernel "$ORDERED_TRACE" >&2
awk '
    /^import |^open / {print}
    /^theorem result0 / {sub(/1,1,1/,"1,0,2");print}
    /^theorem result197 / {sub(/31,4095/,"31,4094");print}
' "$ORDERED_TRACE" > "$out/Negative.lean"
if kernel "$out/Negative.lean" > "$out/negative.log" 2>&1; then exit 1; fi
grep -q 'Sum.inr { before := 1, atEnd := 0, after := 2 }' "$out/negative.log"
grep -q 'Sum.inl (31, 4094)' "$out/negative.log"
test "$(grep -c '^is false' "$out/negative.log")" = "$(jq -er '.kernel.negative|length' "$spec")"
jq -c --argjson count "$(awk 'END {print NR}' "$out/live")" --argjson n "$(awk 'END {print NR}' "$out/static")" --argjson bad "$(grep -c '^is false' "$out/negative.log")" \
    '.+{ok:true,kernel:{static:$n,live:$count,rejected:$bad}}' "$out/report"
