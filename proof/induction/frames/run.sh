case "$kind" in
    0) manifest=proof/induction/scope.json; file=Flows; count=witness ;;
    1) manifest=proof/induction/direct/scope.json; file=DirectCases; count=result ;;
    *) exit 2 ;;
esac
case "$selected" in ''|[0-9]|[12][0-9]|3[0-3]) ;; *) exit 2 ;; esac
if test -n "$selected" && test "$kind" = 0 && test "$selected" -ge 13; then exit 2; fi
if test -z "${ZYME:-}"; then
    cargo build --locked --quiet --offline --release --bin wtn-zyme --target-dir "${CARGO_TARGET_DIR:-target}" \
        --message-format=json-render-diagnostics > "$out/build"
    ZYME=$(jq -ser '[.[] | select(.reason=="compiler-artifact" and .target.name=="wtn-zyme") | .executable | strings] | unique | select(length==1) | .[0]' "$out/build")
fi
test -x "$ZYME"
export ZYME
cargo build --offline --locked --quiet -p serde_json --target-dir "$out/json"
deps="$out/json/debug/deps"
set -- "$deps"/libserde_json-*.rlib
test "$#" -eq 1
rustc --edition 2024 -Dwarnings -L "dependency=$deps" --extern "serde_json=$1" proof/induction/frames/runner.rs -o "$out/frames"
build proof/induction/rewards Rewards
source_file="$out/$file.lean"
TMPDIR="$out" "$out/frames" "$kind" "$source_file" "$selected" > "$out/report"
jq -e --slurpfile contract "$manifest" 'del(.evidence)==($contract[0].differential.expected // $contract[0].evidence.expected)' "$out/report" > /dev/null
awk '/^theorem / {print $2}' "$source_file" > "$out/names"
grep -o '``[a-zA-Z0-9_]*' "$source_file" | cut -c3- | cmp - "$out/names"
test "$(grep -c "^$count[0-9]" "$out/names")" = "$(jq -er '.kernel_cases' "$out/report")"
test "$(grep -c '^valid[0-9]' "$out/names")" = "$(jq -er '.packets' "$out/report")"
if test "$kind" = 1; then
    test "$(grep -c '^hot[0-9]' "$out/names")" = "$(jq -er '.direct' "$out/report")"
    test "$(grep -c '^any[0-9]' "$out/names")" = "$(jq -er '.direct' "$out/report")"
fi
lean "$toolchain" -j1 -DwarningAsError=true -R "$out" "$source_file" >&2
jq -c --argjson total "$(awk 'END {print NR}' "$out/names")" '.+{ok:true,live_theorems:$total}' "$out/report"
