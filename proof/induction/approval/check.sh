set -eu
umask 077
here=proof/induction/approval
spec="$here/scope.json"
level=${1-1}
pick=${2-}
test "$#" -le 2 || exit 2
case "$level" in 0|1) ;; *) exit 2 ;; esac
case "$pick" in ''|[01]) ;; *) exit 2 ;; esac
out=$(mktemp -d "${TMPDIR:-/tmp}/zyme-approval.XXXXXXXX")
trap 'rm -r "$out"' EXIT
out=$(cd "$out" && pwd -P)
target=${CARGO_TARGET_DIR:-$out/rust}
fresh() {
    test -x "$1" && test "$1" -nt src/checks/choice/purchase.rs &&
        test "$1" -nt src/checks/choice.rs && test "$1" -nt src/checks/confirmation.json
}
if test -z "${ZYME:-}"; then
    if fresh target/release/wtn-zyme; then
        ZYME=target/release/wtn-zyme
    elif fresh target/debug/wtn-zyme; then
        ZYME=target/debug/wtn-zyme
    else
        cargo build --locked --quiet --offline --target-dir "$target" --bin wtn-zyme
        ZYME="$target/debug/wtn-zyme"
    fi
fi
test -x "$ZYME"
case "$(file -Lb "$ZYME")" in *Mach-O*|*ELF*) ;; *) exit 2 ;; esac
ZYME=$(cd "$(dirname "$ZYME")" && pwd -P)/$(basename "$ZYME")
mkdir -p "$out/approval/checks" "$out/ordered" "$out/ecosystem/equivalence/order"
sed '/^\[\[example\]\]/,$d' Cargo.toml > "$out/Cargo.toml"
printf '\n[[bin]]\nname="zyme-approval"\npath="approval/runner.rs"\n' >> "$out/Cargo.toml"
cp Cargo.lock "$out/"
cp proof/induction/ordered/wire.rs "$out/ordered/"
cp "$here/runner.rs" "$here/harness.rs" "$out/approval/"
cp src/checks/choice/purchase.rs "$out/approval/"
cp src/checks/graph.json "$out/approval/checks/"
cp fixtures/buyer-open-25.bin "$out/approval/opening.bin"
cp ecosystem/equivalence/order/received.span.json ecosystem/equivalence/order/received.sequence.json \
    ecosystem/equivalence/order/received.sequence.cases.json ecosystem/equivalence/order/received.purchase.cases.json "$out/ecosystem/equivalence/order/"
jq -ec '[.[] | select(.batch[2][3]==[25])] | select(length==1) | .[0]' src/checks/confirmation.json > "$out/approval/receipt.json"
jq -ec '[.rows[]|select(.[1]==25)]|select(length==2)' proof/induction/choice/observed.json > "$out/approval/choices.json"
awk '/^pub\(crate\) fn schema\(/ || /^fn (list|n|pin|parse|keys)\(/ || /^macro_rules! order / {body=1; found++}
    body {print}
    body && /^}$/ {body=0; closed++}
    END {if (found!=7 || closed!=7) exit 1}' src/checks.rs src/checks/choice.rs > "$out/approval/glue.rs"
choice=proof/induction/choice
cp "$here/fixture.in" "$choice/packet.in" "$choice/template.in" "$out/approval/"
awk '/^type Row = / || /^const LIMIT: / {print}
    /^fn sig\(/ || /^fn numbers\(/ {body=1; found++}
    /^fn grid\(/ || /^fn spec\(/ {body=0; closed++}
    body {print}
    END {if (found!=2 || closed!=2) exit 1}' "$choice/runner.rs" > "$out/approval/selector.rs"
sed '/^fn generated(/,$d' "$choice/history.rs" > "$out/approval/history.rs"
awk '/^pub\(crate\) fn schema\(/ || /^fn (list|n|pin|positive|trace|resolved_peak|same_work)\(/ {body=1; found++}
    body {print}
    body && /^}$/ {body=0; closed++}
    END {if (found!=8 || closed!=8) exit 1}' src/checks.rs src/checks/choice.rs > "$out/approval/extracted.rs"
jq -ec '.clock' ecosystem/equivalence/order/received.cases.json > "$out/approval/clock.json"
jq -ec '[.[]|.batch[4][]|select(.[0]==24)]|select(length==1)|.[0]' src/checks/confirmation.json > "$out/approval/prior.json"
jq -ec '.program' "$choice/scope.json" > "$out/approval/program.json"
cargo rustc --offline --locked --quiet --manifest-path "$out/Cargo.toml" --target-dir "$target" --bin zyme-approval -- -Dwarnings
unset CHOICE_TRACE
if test "$level" = 1; then export CHOICE_TRACE="$out/Live.lean"; fi
ZYME="$ZYME" TMPDIR="$out" "$target/debug/zyme-approval" "$level" "$pick" > "$out/report"
jq -es --arg pick "$pick" --argjson level "$level" --slurpfile s "$spec" '
    select(length==1) | .[0] | $s[0] as $spec |
    del(.evidence,.synthetic.faults)==($spec.expected+$spec.levels[$level]) and
    .synthetic.faults==$spec.synthetic_faults and .selected==[3,5] and
    (.cases|map(.[0:3]))==[[0,1,13],[1,0,12]] and
    (if $pick=="" then .evidence==null else .evidence==.cases[$pick|tonumber] end)' "$out/report" >/dev/null
emit() {
    jq -c --argjson kernel "$1" '
        {ok:true,paired,selected,digest,wtn,opening,mutations:(.faults|map(.[0])|add),
         effects:.synthetic.effects,rejected:(.synthetic.faults|length),traces:.synthetic.traces,
         evidence,kernel:$kernel}' "$out/report"
}
if test "$level" = 0; then
    emit null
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
set -- Opening Authorize Dispatch Link
printf '%s\n' "$@" | LC_ALL=C sort > "$out/modules"
jq -er '.kernel.static|keys[]' "$spec" | cmp - "$out/modules"
for unit in "$@"; do
    awk '/^theorem /{print $2}' "$here/$unit.lean" > "$out/names"
    jq -er --arg unit "$unit" '.kernel.static[$unit][]' "$spec" | cmp - "$out/names"
    grep -Eo '``Approval\.[a-zA-Z_][a-zA-Z0-9_]*' "$here/$unit.lean" |
        cut -d. -f2 | cmp - "$out/names"
    cat "$out/names" >> "$out/static"
done
awk '/^theorem /{print $2}' "$out/Live.lean" > "$out/live"
grep -Eo '``[a-zA-Z_][a-zA-Z0-9_]*' "$out/Live.lean" | cut -c3- | cmp - "$out/live"
jq -er '.kernel.live[]' "$spec" | cmp - "$out/live"
build proof Machine Validation Wire Encoding Closure Checks
build proof/ledger Book Transitions Assets
build proof/induction/rewards Rewards
build proof/induction/bytes Octets
build proof/induction/snapshot Slot Quote
build proof/induction/choice Circuit Metric Masks Policy Support
build "$here" "$@"
kernel "$out/Live.lean" >&2
awk '/^import |^open |^set_option |^def (original |oldPin |newPin |ledger |wire[01] |revision |request[01] |wirePin[01] |replyPin[01] |consent[01] |record[01] |bound[01] |policy |records |failing )/{print}' "$out/Live.lean" > "$out/Invalid.lean"
cat >> "$out/Invalid.lean" <<'LEAN'
theorem wrongStep : promote newPin 15 1 original = wire0 := by decide +kernel
theorem swapped : wire0 = wire1 := by decide +kernel
theorem dropped : restore oldPin wire1.dropLast = original := by decide +kernel
theorem wrongOrders : Shape oldPin ledger 18 original := by decide +kernel
theorem wrongBuyer : candidates records {consent0 with buyer := 3} = [record0] := by decide +kernel
theorem firstMatch : candidates (record0 :: records) consent0 = [record0] := by decide +kernel
theorem pollElapsed : Selector.enabled 0 record1.chosen = true := by decide +kernel
theorem rollback : (run (policy id) failing 0 (.ok (some bound0))).state = 0 := by decide +kernel
theorem globalOnce : let submit := fun n => (run (policy id) failing n (.ok (some bound0))).state; submit (submit 0) = 1 := by decide +kernel
LEAN
if kernel "$out/Invalid.lean" > "$out/negative" 2>&1; then exit 1; fi
awk '/^theorem /{print $2}' "$out/Invalid.lean" > "$out/reject"
jq -er '.kernel.reject[]' "$spec" | cmp - "$out/reject"
test "$(grep -Fc 'error:' "$out/negative")" = 9
test "$(grep -Fc 'error: Tactic `decide` proved that the proposition' "$out/negative")" = 9
test "$(grep -Fxc 'is false' "$out/negative")" = 9
awk '/^theorem /{print NR}' "$out/Invalid.lean" > "$out/lines"
grep 'error:' "$out/negative" | sed -E 's/^.*Invalid\.lean:([0-9]+):.*$/\1/' | cmp - "$out/lines"
summary=$(jq -cn --argjson n "$(awk 'END{print NR}' "$out/static")" \
    --argjson m "$(awk 'END{print NR}' "$out/live")" --argjson k "$(awk 'END{print NR}' "$out/reject")" \
    '{static:$n,live:$m,rejected:$k}')
emit "$summary"
