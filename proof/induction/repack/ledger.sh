set -eu
umask 077
here=proof/induction/repack
spec="$here/ledger.json"
pick=${1:-}
level=${2:-1}
test "$#" -le 2 || exit 2
case "$pick" in ''|[0-9]|1[0-8]) ;; *) exit 2 ;; esac
case "$level" in 0|1) ;; *) exit 2 ;; esac
out=$(mktemp -d "${TMPDIR:-/tmp}/zyme-settle.XXXXXXXX")
trap 'rm -r "$out"' EXIT
out=$(cd "$out" && pwd -P)
. "$here/adapters.sh"
if test -z "${ZYME:-}"; then
    cargo build --quiet --locked --offline --manifest-path "$frozen/Cargo.toml" \
        --bin wtn-zyme --target-dir "$adapter_target"
    ZYME="$adapter_target/debug/wtn-zyme"
fi
test -x "$ZYME"
case "$(file -Lb "$ZYME")" in *Mach-O*|*ELF*) ;; *) exit 2 ;; esac
ZYME=$(cd "$(dirname "$ZYME")" && pwd -P)/$(basename "$ZYME")
target=$adapter_target
cargo build --quiet --locked --offline --manifest-path "$frozen/Cargo.toml" \
    -p serde_json -p rmp-serde -p sha2 -p hex --target-dir "$target"
set -- --edition 2024 -Dwarnings -L "dependency=$target/debug/deps"
for lib in serde_json rmp_serde sha2 hex; do
    set -- "$@" --extern "$lib=$target/debug/lib$lib.rlib"
done
rustc "$@" "$here/ledger.rs" -o "$out/settle"
TMPDIR="$out" ZYME="$ZYME" LEDGER_TRACE="$out/Receipt.lean" "$out/settle" > "$out/result"
jq -ec --arg pick "$pick" --slurpfile spec "$spec" '
  select(.==$spec[0].observed and .cases==(.receipts|length) and
    (all(.receipts[];length==($spec[0].select.schema|length))) and
    [.receipts[][0]]==[range(.cases)]) |
  . + {ok:true,evidence:(if $pick=="" then null else .receipts[$pick|tonumber] end)}
  | del(.receipts)' "$out/result" > "$out/report"
if test "$level" = 0; then
    jq -c '.+{kernel:null}' "$out/report"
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
awk '/^theorem / {print $2}' "$here/Settlement.lean" > "$out/static"
jq -er '.kernel.static[]' "$spec" | cmp - "$out/static"
grep -o '``Repack\.[a-zA-Z0-9_]*' "$here/Settlement.lean" | cut -d. -f2 | cmp - "$out/static"
awk '/^theorem / {print $2}' "$out/Receipt.lean" > "$out/live"
jq -er 'range(.observed.cases) as $i | .kernel.live[] + ($i|tostring)' "$spec" | cmp - "$out/live"
grep -Eo '``(row|trace|flat)[0-9]+' "$out/Receipt.lean" | cut -c3- | cmp - "$out/live"
build proof/ledger Book Transitions Assets Trace Bounds Frame Commit
build proof/induction/rewards Rewards
build proof/pattern Pattern
build "$here" Selection Rebase Settlement
kernel "$out/Receipt.lean" >&2
awk '/^import |^open /{print} /^def observed1 /{print} /^theorem trace1 /{sub(/: Reply\) 6 /,": Reply) 7 ");print} /^theorem row17 /{sub(/= \(17,/,"= (16,");print}' "$out/Receipt.lean" > "$out/Negative.lean"
if kernel "$out/Negative.lean" >"$out/log" 2>&1; then exit 1; fi
test "$(grep -Fc 'error: (kernel) application type mismatch' "$out/log")" = 2
grep -Fq 'observed1)' "$out/log"
grep -Fq '0 190 8 = (16,' "$out/log"
jq -c --argjson n "$(awk 'END {print NR}' "$out/static")" --argjson m "$(awk 'END {print NR}' "$out/live")" \
    '.+{kernel:{static:$n,live:$m,rejected:2}}' "$out/report"
