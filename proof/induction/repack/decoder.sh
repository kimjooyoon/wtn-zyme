set -eu
umask 077
here=proof/induction/repack
spec="$here/decoder.json"
pick=${1:-}
level=${2:-1}
test "$#" -le 2 || exit 2
case "$pick" in ''|[0-9]|1[0-9]|2[0-2]) ;; *) exit 2 ;; esac
case "$level" in 0|1|2) ;; *) exit 2 ;; esac
out=$(mktemp -d "${TMPDIR:-/tmp}/zyme-decode.XXXXXXXX")
trap 'rm -r "$out"' EXIT
out=$(cd "$out" && pwd -P)
target=${CARGO_TARGET_DIR:-$out/target}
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
unset REPLAY DECODE_TRACE
if test "$level" = 2; then
    . "$here/adapters.sh"
    target=$adapter_target
fi
cargo build --quiet --locked --offline -p serde_json -p sha2 -p rmp-serde -p hex --target-dir "$target"
set -- --edition 2024 -Dwarnings -L "dependency=$target/debug/deps"
for lib in serde_json rmp_serde sha2 hex; do
    set -- "$@" --extern "$lib=$target/debug/lib$lib.rlib"
done
rustc "$@" "$here/decoder.rs" -o "$out/decoder"
if test "$level" != 0; then export DECODE_TRACE="$out/Linked.lean"; fi
ZYME="$ZYME" TMPDIR="$out" "$out/decoder" "$pick" > "$out/report"
jq -e --arg pick "$pick" --argjson level "$level" --slurpfile s "$spec" '
    del(.settled,.evidence)==$s[0].expected and
    .settled==(if $level==2 then $s[0].settled else null end) and
    (if $pick=="" then .evidence==null else
      .evidence[0]==($pick|tonumber) and (.evidence|length)==($s[0].select|length) end)' "$out/report" >/dev/null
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
        lean "$toolchain" -j1 -DwarningAsError=true -R "$dir" -o "$out/$unit.olean" "$dir/$unit.lean" >&2
    done
}
kernel() {
    lean "$toolchain" -j1 -DwarningAsError=true -R "$out" "$1"
}
awk '/^theorem /{print $2}' "$here/Settlement.lean" > "$out/static"
jq -er '.kernel.static[]' "$here/ledger.json" | cmp - "$out/static"
grep -o '``Repack\.[a-zA-Z0-9_]*' "$here/Settlement.lean" | cut -d. -f2 | cmp - "$out/static"
set -- Command Layout Bridge Mixed Threshold Refusal Payload
for unit in "$@"; do
    awk '/^theorem /{print $2}' "$here/$unit.lean" > "$out/names"
    jq -er --arg unit "$unit" '.kernel.static[$unit][]' "$spec" | cmp - "$out/names"
    grep -o '``Repack\.Codec\.[a-zA-Z0-9_]*' "$here/$unit.lean" | cut -d. -f3 | cmp - "$out/names"
    cat "$out/names" >> "$out/static"
done
awk '/^theorem /{print $2}' "$out/Linked.lean" > "$out/live"
grep -Eo '``(trace|flat|bytes|state|result|raw|receipt)[0-9]+' "$out/Linked.lean" | cut -c3- | cmp - "$out/live"
jq -er --argjson level "$level" '
    .kernel.order[] as $id | (if $level==2 then
      .kernel.repeat + .kernel.live + [.kernel.stores] else .kernel.live end)[] + ($id|tostring)' "$spec" | cmp - "$out/live"
build proof/ledger Book Transitions Assets Trace Bounds Frame Commit
build proof/induction/rewards Rewards
build proof/pattern Pattern
build "$here" Selection Rebase Settlement "$@"
kernel "$out/Linked.lean" >&2
awk '/^import |^open |^def observed1[67]? /{print}' "$out/Linked.lean" > "$out/Invalid.lean"
cat >> "$out/Invalid.lean" <<'LEAN'
theorem wrongPacket : fixture 188 = observed17 := by decide +kernel
theorem trailingByte : fixture 190 = {observed17 with data := observed17.data ++ [0]} := by decide +kernel
theorem wrongPosition : sample baseline 0 190 8 = (16,baseline) := by decide +kernel
theorem outerFault : recover false (1,none) = some 1 := by decide +kernel
LEAN
if test "$level" = 2; then
    awk '/^theorem trace1 /{sub(/: Reply\) 6 /,": Reply) 7 ");print}' "$out/Linked.lean" >> "$out/Invalid.lean"
else
    echo 'theorem wrongNode : repeatTail (emit accounts 0 (initial 0 144)) 7 (operations.map (line accounts)) 7 = observed1 := by decide +kernel' >> "$out/Invalid.lean"
fi
if kernel "$out/Invalid.lean" > "$out/negative" 2>&1; then exit 1; fi
rejects=$(jq -er '.kernel.reject|length' "$spec")
test "$(grep -Fc 'error: (kernel) application type mismatch' "$out/negative")" -eq 3
test "$(grep -Fxc 'is false' "$out/negative")" -eq 2
grep -Fq 'fixture 188 = observed17' "$out/negative"
grep -Fq 'recover false (1, none) = some 1' "$out/negative"
test "$(grep -Fc 'error:' "$out/negative")" -eq "$rejects"
jq -c --argjson n "$(awk 'END {print NR}' "$out/static")" --argjson m "$(awk 'END {print NR}' "$out/live")" \
    --argjson k "$rejects" '.+{ok:true,kernel:{static:$n,live:$m,rejected:$k}} |
    if .settled then .evidence[0] as $id |
      .settled |= (.+{cases:(.ids|length),location:(.locations|map(select(.[0]==$id))|first)} |
        del(.ids,.locations))
    else . end' "$out/report"
