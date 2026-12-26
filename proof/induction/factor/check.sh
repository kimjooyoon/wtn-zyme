set -eu
umask 077
here=proof/induction/factor
spec="$here/scope.json"
level=${1-1}
pick=${2-}
test "$#" -le 2 || exit 2
case "$level" in 0|1) ;; *) exit 2 ;; esac
case "$pick" in ''|[0-9]|1[0-9]|2[0-7]) ;; *) exit 2 ;; esac
out=$(mktemp -d "${TMPDIR:-/tmp}/zyme-factor.XXXXXXXX")
trap 'rm -r "$out"' EXIT
out=$(cd "$out" && pwd -P)
target=${CARGO_TARGET_DIR:-$out/rust}
if test -z "${ZYME:-}"; then
    ZYME=target/release/wtn-zyme
    if ! test -x "$ZYME"; then
        cargo build --quiet --locked --offline --target-dir "$target" --bin wtn-zyme
        ZYME="$target/debug/wtn-zyme"
    fi
fi
test -x "$ZYME"
case "$(file -Lb "$ZYME")" in *Mach-O*|*ELF*) ;; *) exit 2 ;; esac
ZYME=$(cd "$(dirname "$ZYME")" && pwd -P)/$(basename "$ZYME")
mkdir -p "$out/factor" "$out/ordered"
sed '/^\[\[example\]\]/,$d' Cargo.toml > "$out/Cargo.toml"
printf '\n[[bin]]\nname="zyme-factor"\npath="factor/runner.rs"\n' >> "$out/Cargo.toml"
cp Cargo.lock "$out/Cargo.lock"
cp "$here"/oracle.rs "$here"/runner.rs "$out/factor/"
cp proof/induction/ordered/wire.rs "$out/ordered/"
cp streams/target.json "$out/table.json"
export ZYME_FACTOR_BODY="$out/factor/extracted.rs"
awk '/^fn factor\(src: &Value, args: &Value\) -> Option<Value> \{/ {body=1; found++}
    body {print}
    body && /^}$/ {body=0; closed++}
    END {if (found!=1 || closed!=1) exit 1}' src/target/pattern/replay.rs > "$ZYME_FACTOR_BODY"
cargo rustc --locked --offline --quiet --manifest-path "$out/Cargo.toml" --target-dir "$target" --bin zyme-factor -- -Dwarnings
unset FACTOR_TRACE
if test "$level" = 1; then export FACTOR_TRACE="$out/Live.lean"; fi
ZYME="$ZYME" TMPDIR="$out" "$target/debug/zyme-factor" "$level" "$pick" > "$out/report"
jq -e --arg pick "$pick" --argjson level "$level" --slurpfile s "$spec" --slurpfile o "$here/observed.json" '
    $s[0] as $spec | $o[0] as $fixed |
    del(.rows,.digest,.evidence)==($spec.expected+$spec.counts[$level]) and
    .digest==$fixed.sha256 and .rows==$fixed.rows and (.rows|length)==.cases and
    ((.binary+.ternary)|add)==$spec.domain.enumerated[$level] and
    (.rows|map(.[0]))==[range(.cases)] and
    .rows[0][8]!=.rows[1][8] and .rows[0][9]==.rows[1][9] and
    .rows[0][5]==.rows[1][5] and .rows[0][7]==58 and .rows[1][7]==46 and
    (if $pick=="" then .evidence==null else .evidence==.rows[$pick|tonumber] end)' "$out/report" >/dev/null
if test "$level" = 0; then
    jq -c 'del(.rows)+{ok:true,kernel:null}' "$out/report"
    exit 0
fi
export LEAN_PATH="$out"
toolchain=+leanprover/lean4:v4.34.1
build() {
    dir=$1
    shift
    for unit in "$@"; do
        lean "$toolchain" -j1 -DwarningAsError=true -R "$dir" -o "$out/$unit.olean" "$dir/$unit.lean" >&2
    done
}
kernel() {
    lean "$toolchain" -j1 -DwarningAsError=true -R "$out" "$1"
}
set -- Border Period Search Decompose Source Replay Examples Liveness
printf '%s\n' "$@" > "$out/modules"
jq -er '.kernel.static|keys_unsorted[]' "$spec" | cmp - "$out/modules"
for unit in "$@"; do
    awk '/^theorem /{print $2}' "$here/$unit.lean" > "$out/names"
    jq -er --arg unit "$unit" '.kernel.static[$unit][]' "$spec" | cmp - "$out/names"
    grep -Eo '``Factor\.(Examples\.)?[a-zA-Z_][a-zA-Z0-9_]*' "$here/$unit.lean" |
        awk -F. '{print $NF}' | cmp - "$out/names"
    cat "$out/names" >> "$out/static"
done
awk '/^theorem /{print $2}' "$out/Live.lean" > "$out/live"
grep -Eo '``(search|reply|serial)[0-9]+' "$out/Live.lean" | cut -c3- | cmp - "$out/live"
jq -er --slurpfile s "$spec" '
    $s[0].kernel as $k |
    .rows[] | select(.[0]>=$k.cases[0] and .[0]<=$k.cases[1]) |
    .[0] as $id | ($k.live+(if .[1]==2 then [$k.v2] else [] end))[] + ($id|tostring)' "$out/report" |
    cmp - "$out/live"
build proof/ledger Book Transitions Assets
build proof/induction/rewards Rewards
build proof/pattern Pattern
build proof/induction/repack Selection Rebase
build "$here" "$@"
kernel "$out/Live.lean" >&2
cat > "$out/Invalid.lean" <<'LEAN'
import Examples
open Repack Factor Factor.Examples
theorem wrongAlias : measure true a = measure true b := by decide +kernel
theorem fractional : measure true [1,0,1,0,1] = [5,3,2,0,1,2] := by decide +kernel
theorem sourceSwap : source encode a = source encode b := by decide +kernel
LEAN
if kernel "$out/Invalid.lean" > "$out/negative" 2>&1; then exit 1; fi
awk '/^theorem /{print $2}' "$out/Invalid.lean" > "$out/reject"
jq -er '.kernel.reject[]' "$spec" | cmp - "$out/reject"
test "$(grep -Fc 'error:' "$out/negative")" = 3
test "$(grep -Fxc 'is false' "$out/negative")" = 2
grep -Fq 'measure true a = Examples.measure true b' "$out/negative"
grep -Fq 'measure true [1, 0, 1, 0, 1] = [5, 3, 2, 0, 1, 2]' "$out/negative"
grep -Fq 'Invalid.lean:5:61: error: (kernel) application type mismatch' "$out/negative"
grep -Fq 'source encode a = source encode b' "$out/negative"
jq -c --argjson n "$(awk 'END{print NR}' "$out/static")" \
    --argjson m "$(awk 'END{print NR}' "$out/live")" --argjson k "$(awk 'END{print NR}' "$out/reject")" \
    'del(.rows)+{ok:true,kernel:{static:$n,live:$m,rejected:$k}}' "$out/report"
