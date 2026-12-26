set -eu
case "${1:-0}" in
    0|1) mode=${1:-0} ;;
    *) exit 2 ;;
esac
test "$#" -le 1
out=$(mktemp -d "${TMPDIR:-/tmp}/zyme-induction.XXXXXXXX")
trap 'rm -r "$out"' EXIT
if test -z "${ZYME:-}"; then
    if test "$mode" = 1; then
        cargo build --quiet --locked --release --target-dir "$out/rust" --bin wtn-zyme
        ZYME="$out/rust/release/wtn-zyme"
    else
        cargo build --quiet --locked --target-dir "$out/rust" --bin wtn-zyme
        ZYME="$out/rust/debug/wtn-zyme"
    fi
fi
test -x "$ZYME"
export ZYME
check_unit() {
    name=$1
    shift
    sh "proof/induction/$name/check.sh" "$@" >"$out/$name.json"
    jq -ces --arg name "$name" '
        if (length==1 and (.[0]|type)=="object" and
            (if $name=="scan" or $name=="feedback" then .[0].ok==true and .[0].kernel_cases>0
             else .[0].v==1 and .[0].scope==$name end))
        then {($name):.[0]} else error($name) end
    ' "$out/$name.json" >>"$out/results"
}
for name in snapshot price bytes refine image scan feedback; do
    check_unit "$name"
done
check_unit lanes "$mode"
check_unit reuse "$mode"
jq -ces 'add | if length==9 then {v:1,scope:"induction",checks:.} else error("induction") end' "$out/results"
