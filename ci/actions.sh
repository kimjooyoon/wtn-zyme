set -eu
umask 077
case "$1" in check|emit) ;; *) exit 2 ;; esac
z=${ZYME:-target/debug/wtn-zyme}
d=$(mktemp -d "${TMPDIR:-/tmp}/zyme-actions.XXXXXXXX")
trap 'rm -r "$d"' EXIT
printf '[30]\n[30,3]\n[30,1]\n[30,2]\n' | "$z" 0 >"$d/jobs"
jq -ces --slurpfile ops ci/ops.json 'select(length==4 and .[0]==[30,$ops[0]])|.[1:][]' "$d/jobs" >"$d/plans" || {
    jq -nc '["ci/ops.json",["cargo","build","--locked","--bin","wtn-zyme"]]' >&2
    exit 1
}
"$z" 0 <"$d/plans" >"$d/products"
jq -es 'length==3 and all(.[];.[0]==30 and (.[3].jobs|type=="object"))' "$d/products" >/dev/null
for i in 0 1 2; do
    jq -ces --argjson i "$i" '.[$i][3]' "$d/products" >"$d/$i"
done
tail -1 "$d/products" >"$d/checks"
jq -ce --arg kind held -f ci/held.jq "$d/checks" >"$d/4"
jq -ce --arg kind confirm -f ci/held.jq "$d/checks" >"$d/5"
jq -ce --slurpfile ops ci/ops.json -f ci/codec.jq "$d/checks" >"$d/6"
digest() { shasum -a 256 <"$1" | cut -d' ' -f1; }
for i in 0 1 2 4 5 6; do
    "$z" 20 render <"$d/$i" >"$d/$i.yml"
    f=".github/workflows/$i.yml"
    test ! -L "$f"
    if test "$1" = check; then
        if ! cmp -s "$d/$i.yml" "$f"; then
            jq -nc --arg path "$f" '[$path,["sh","ci/actions.sh","emit"]]' >&2
            exit 1
        fi
    fi
    jq -ceS . "$d/$i" >"$d/canonical"
    printf '%s %s %s\n' "$i" "$(digest "$d/canonical")" "$(digest "$d/$i.yml")" >>"$d/rows"
done
if test "$1" = emit; then
    for i in 0 1 2 4 5 6; do
        f=".github/workflows/$i.yml"
        if ! cmp -s "$d/$i.yml" "$f"; then
            chmod 644 "$d/$i.yml"
            mv "$d/$i.yml" "$f"
        fi
    done
fi
jq -Rnce --arg ops "$(digest ci/ops.json)" --arg held "$(digest ci/held.jq)" --arg codec "$(digest ci/codec.jq)" '
    {v:1,inputs:[$ops,$held,$codec],products:[inputs|split(" ")|[(.[0]|tonumber),.[1],.[2]]]}|select((.products|length)==6)' <"$d/rows"
