set -eu
umask 077
here=proof/induction/repack
spec="$here/scope.json"
level=${1:-1}
pick=${2:-}
case "$level" in 0|1) ;; *) exit 2 ;; esac
case "$level/$pick" in 0/|0/3|0/4|0/13|0/14|1/|1/[0-9]|1/1[0-5]) ;; *) exit 2 ;; esac
test "$#" -le 2 || exit 2
out=$(mktemp -d "${TMPDIR:-/tmp}/zyme-repack.XXXXXXXX")
trap 'rm -r "$out"' EXIT
out=$(cd "$out" && pwd -P)
target=${CARGO_TARGET_DIR:-target}
if test -z "${ZYME:-}"; then
    cargo build --quiet --locked --offline --bin wtn-zyme --release --target-dir "$target"
    ZYME="$target/release/wtn-zyme"
fi
cargo build --quiet --locked --offline -p serde_json -p rmp-serde -p sha2 -p hex --target-dir "$target"
set -- --edition 2024 -Dwarnings -C opt-level=1 -L "dependency=$target/debug/deps"
for lib in serde_json rmp_serde sha2 hex; do
    set -- "$@" --extern "$lib=$target/debug/lib$lib.rlib"
done
rustc "$@" "$here/runner.rs" -o "$out/check"
run() {
    test -x "$1"
    case "$(file -Lb "$1")" in *Mach-O*|*ELF*) ;; *) exit 2 ;; esac
    host=$(cd "$(dirname "$1")" && pwd -P)/$(basename "$1")
    unset REPACK_TRACE
    if test "$level" = 1; then export REPACK_TRACE="$out/$3.lean"; fi
    if ! TMPDIR="$out" ZYME="$host" "$out/check" "$level" "$2" "$pick" >"$out/$3"; then
        cat "$out/$3" >&2
        exit 1
    fi
    jq -e --slurpfile spec "$spec" --slurpfile snapshot "$here/observed.json" --argjson level "$level" --arg key "$2" --arg pick "$pick" '
      $spec[0].differential as $d | $snapshot[0] as $s |
      $s.v==1 and $s.current==$spec[0].host.current and $s.prior==$spec[0].host.prior and
      $s.pins==$d.pins[1] and ($s.rows|length)==16 and
      $s.fields==($spec[0].select.schema+["prior_op","prior_B"]) and
      .rows==[$d.ids[$level][] as $i | $s.rows[$i] |
          if $key=="5" then .[0:12] else .[0:8]+.[12:14]+.[10:12] end] and
      del(.rows,.evidence)==($d.expected[$key][$level]+{pins:$d.pins[$level]}) and
      (.selection|add)==.cases and (.cases==($d.ids[$level]|length)) and
      (if $pick=="" then .evidence==null else .evidence[0]==(11+($pick|tonumber)%2)
        and .evidence[1]==(1048570+(($pick|tonumber)/2|floor)) end)' "$out/$3" >/dev/null
}
run "$ZYME" 5 Current
printf 'null\n' > "$out/Prior"
if test -n "${ZYME_PRIOR:-}"; then run "$ZYME_PRIOR" 0 Prior; fi
jq -c --slurpfile prior "$out/Prior" 'del(.rows)+{ok:true,prior:($prior[0]|if . then .selection else null end)}' "$out/Current" > "$out/report"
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
set -- Selection Witness Rebase
for unit in "$@"; do
    awk '/^theorem / {print $2}' "$here/$unit.lean" > "$out/names"
    jq -er --arg unit "$unit" '.kernel.static[$unit][]' "$spec" | cmp - "$out/names"
    grep -o '``Repack\.[a-zA-Z0-9_]*' "$here/$unit.lean" | cut -d. -f2 | cmp - "$out/names"
    cat "$out/names" >> "$out/static"
done
build proof/ledger Book Transitions Assets
build proof/induction/rewards Rewards
build proof/pattern Pattern
build "$here" "$@"
kernel() {
    lean "$toolchain" -j1 -DwarningAsError=true -R "$out" "$1"
}
for trial in Current Prior; do
    src="$out/$trial.lean"
    if test "$trial" = Prior && test -z "${ZYME_PRIOR:-}"; then continue; fi
    awk '/^theorem / {print $2}' "$src" > "$out/names"
    grep -o '``sample[0-9]*' "$src" | cut -c3- | cmp - "$out/names"
    jq -er '.differential.ids[1][] | "sample\(.)"' "$spec" | cmp - "$out/names"
    kernel "$src" >&2
    cat "$out/names" >> "$out/live"
done
awk '/^import |^open /{print} /^theorem sample5 /{sub(/measure 5 /,"measure 0 ");print}' \
    "$out/Current.lean" > "$out/Negative.lean"
if kernel "$out/Negative.lean" > "$out/log" 2>&1; then exit 1; fi
grep -q 'measure 0 12 1048572' "$out/log"
grep -q '^is false' "$out/log"
jq -c --argjson n "$(awk 'END {print NR}' "$out/static")" --argjson m "$(awk 'END {print NR}' "$out/live")" \
    '.+{kernel:{static:$n,live:$m,rejected:1}}' "$out/report"
