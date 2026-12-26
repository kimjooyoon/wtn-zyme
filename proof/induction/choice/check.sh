set -eu
umask 077
here=proof/induction/choice
spec="$here/scope.json"
level=${1-1}
pick=${2-}
test "$#" -le 2 || exit 2
case "$level" in 0|1) ;; *) exit 2 ;; esac
case "$pick" in ''|[0-8]) ;; *) exit 2 ;; esac
out=$(mktemp -d "${TMPDIR:-/tmp}/zyme-choice.XXXXXXXX")
trap 'rm -r "$out"' EXIT
out=$(cd "$out" && pwd -P)
target=${CARGO_TARGET_DIR:-$out/rust}
if test -z "${ZYME:-}"; then
    ZYME=target/release/wtn-zyme
    if ! test -x "$ZYME"; then
        cargo build --locked --quiet --offline --target-dir "$target" --bin wtn-zyme
        ZYME="$target/debug/wtn-zyme"
    fi
fi
test -x "$ZYME"
case "$(file -Lb "$ZYME")" in *Mach-O*|*ELF*) ;; *) exit 2 ;; esac
ZYME=$(cd "$(dirname "$ZYME")" && pwd -P)/$(basename "$ZYME")
mkdir -p "$out/choice/checks" "$out/ordered"
sed '/^\[\[example\]\]/,$d' Cargo.toml > "$out/Cargo.toml"
printf '\n[[bin]]\nname="zyme-choice"\npath="choice/runner.rs"\n' >> "$out/Cargo.toml"
cp Cargo.lock "$out/"
cp proof/induction/ordered/wire.rs "$out/ordered/"
cp "$here/runner.rs" "$here/history.rs" "$here/packet.in" "$here/template.in" "$out/choice/"
cp src/checks/graph.json "$out/choice/checks/"
cp src/checks/confirmation.json "$out/choice/"
jq -c '.clock' ecosystem/equivalence/order/received.cases.json > "$out/choice/clock.json"
jq -cs 'map([.v,.bench,.terms[0]])' ecosystem/equivalence/order/received.purchase.cases.json \
    ecosystem/equivalence/order/received.confirm.cases.json ecosystem/equivalence/order/received.span.cases.json \
    ecosystem/equivalence/order/received.follow.cases.json ecosystem/equivalence/order/received.sequence.cases.json > "$out/choice/input.json"
awk '/^pub\(crate\) fn schema\(/ || /^fn (list|n|pin|positive|trace|resolved_peak|same_work)\(/ {body=1; found++}
    body {print}
    body && /^}$/ {body=0; closed++}
    END {if (found!=8 || closed!=8) exit 1}' src/checks.rs src/checks/choice.rs > "$out/choice/extracted.rs"
cargo rustc --locked --offline --quiet --manifest-path "$out/Cargo.toml" --target-dir "$target" --bin zyme-choice -- -Dwarnings
unset CHOICE_TRACE
if test "$level" = 1; then export CHOICE_TRACE="$out/Live.lean"; fi
ZYME="$ZYME" TMPDIR="$out" "$target/debug/zyme-choice" "$level" "$pick" > "$out/report"
jq -e --arg pick "$pick" --argjson level "$level" --slurpfile s "$spec" --slurpfile p "$here/observed.json" '
    $s[0] as $spec | $p[0] as $fixed |
    del(.rows,.evidence,.sources,.digest,.program)==($spec.expected+$spec.levels[$level]) and
    .program==$spec.program and .rows==$fixed.rows and .sources==$fixed.sources and .digest==$fixed.digest and
    (.rows|map(.[0]))==[range(9)] and .rows[8][4][0]==13 and .rows[8][7]==12 and
    (if $pick=="" then .evidence==null else .evidence==.rows[$pick|tonumber] end)' "$out/report" >/dev/null
if test "$level" = 0; then
    jq -c 'del(.rows,.sources)+{ok:true,kernel:null}' "$out/report"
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
set -- Circuit Metric Masks Policy Support Counterexample
printf '%s\n' "$@" > "$out/modules"
jq -er '.kernel.static|keys_unsorted[]' "$spec" | cmp - "$out/modules"
for unit in "$@"; do
    awk '/^theorem /{print $2}' "$here/$unit.lean" > "$out/names"
    jq -er --arg unit "$unit" '.kernel.static[$unit][]' "$spec" | cmp - "$out/names"
    grep -Eo '``Selector\.[a-zA-Z_][a-zA-Z0-9_]*' "$here/$unit.lean" |
        cut -d. -f2 | cmp - "$out/names"
    cat "$out/names" >> "$out/static"
done
awk '/^theorem /{print $2}' "$out/Live.lean" > "$out/live"
grep -Eo '``[a-zA-Z_][a-zA-Z0-9_]*' "$out/Live.lean" | cut -c3- | cmp - "$out/live"
jq -er --slurpfile s "$spec" '
    $s[0].kernel as $k |
    $k.packet[],(.rows[][0] as $id | $k.cases[] + ($id|tostring))' "$out/report" | cmp - "$out/live"
build proof Machine Validation Wire Closure Checks
build proof/ledger Book Transitions Assets
build proof/induction/rewards Rewards
build proof/induction/snapshot Slot Quote
build "$here" "$@"
kernel "$out/Live.lean" >&2
awk '/^import |^open |^set_option |^def fixture |^def check8 /{print}' "$out/Live.lean" > "$out/Invalid.lean"
cat >> "$out/Invalid.lean" <<'LEAN'
theorem wrongScope : check {fixture with sinks := []} = some () := by decide +kernel
theorem fractional : better ⟨100,97⟩ 300 = true := by decide +kernel
theorem marginal : robust [true,true,true,true,true,false,false,false,false] = true := by decide +kernel
theorem tie : peak [12,16] [11,12] = true := by decide +kernel
theorem wrongPoll : evidence check8 0 = true := by decide +kernel
LEAN
if kernel "$out/Invalid.lean" > "$out/negative" 2>&1; then exit 1; fi
awk '/^theorem /{print $2}' "$out/Invalid.lean" > "$out/reject"
jq -er '.kernel.reject[]' "$spec" | cmp - "$out/reject"
test "$(grep -Fc 'error:' "$out/negative")" = 5
test "$(grep -Fc 'error: Tactic `decide` proved that the proposition' "$out/negative")" = 5
test "$(grep -Fxc 'is false' "$out/negative")" = 5
awk '/^theorem /{print NR}' "$out/Invalid.lean" > "$out/lines"
grep 'error:' "$out/negative" | sed -E 's/^.*Invalid\.lean:([0-9]+):.*$/\1/' | cmp - "$out/lines"
jq -c --argjson n "$(awk 'END{print NR}' "$out/static")" \
    --argjson m "$(awk 'END{print NR}' "$out/live")" --argjson k "$(awk 'END{print NR}' "$out/reject")" \
    'del(.rows,.sources)+{ok:true,kernel:{static:$n,live:$m,rejected:$k}}' "$out/report"
