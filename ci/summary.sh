set -eu
out=target/evidence
history=target/history
mkdir -p "$out" "$history"
if [ ! -s "$out/22.jsonl" ]; then
    echo "### ${GITHUB_JOB} · no phase samples" >>"$GITHUB_STEP_SUMMARY"
    exit 0
fi
p=$(mktemp -d "${TMPDIR:-/tmp}/cost.XXXXXXXX")
trap 'rm -r "$p"' EXIT
maybe() {
    if [ -s "$1" ] && jq -e 'type=="array"' "$1" >/dev/null 2>&1; then
        cp "$1" "$2"
    else
        echo '[]' >"$2"
    fi
}
maybe "$out/21.json" "$p/cpu"
maybe "$out/12.json" "$p/score"
maybe "$out/24.json" "$p/daemon"
maybe "$history/last.json" "$p/previous"
jq -cs --arg run "$GITHUB_RUN_ID" --arg job "$GITHUB_JOB" --arg refs "${ZYME_REFS:-none}" --slurpfile cpu "$p/cpu" --slurpfile score "$p/score" --slurpfile daemon "$p/daemon" '
[1,$run,$job,$cpu[0],$refs,.,[($score[0][3]//[])[]|.[0:6]],$daemon[0]]' "$out/22.jsonl" >"$p/now"
jq -c --slurpfile old "$p/previous" '
. as $n | $old[0] as $o |
if ($o[0]==1 and $o[2]==$n[2] and ($n[3]|length)==7 and $o[3]==$n[3] and ($o[1]|type)=="string" and ($o[1]|test("^[0-9]+$")) and ($o[5]|type)=="array")
then [$o[1],$o[4],[$o[5][] as $b | $n[5][] | select(.[0]==$b[0] and .[1]==$b[1] and $b[2]==0)|[$b[0],$b[3],$b[4]]],$o[6]]
else [null,null,[],[]] end' "$p/now" >"$p/base"
jq -c --slurpfile b "$p/base" '[55,[.[5][]|[.[0],.[3],.[4]]],$b[0][2]]' "$p/now" >"$p/query"
echo '[]' >"$p/rank"
rc=0
if [ -x "$ZYME" ]; then
    "$ZYME" 0 <"$p/query" >"$p/rank" || rc=$?
    if ! jq -e '.[0]==55' "$p/rank" >/dev/null; then rc=1; echo '[]' >"$p/rank"; fi
fi
jq -cs '.' "$p/now" "$p/base" "$p/rank" >"$out/23.json"
jq -r --slurpfile schema perf/protocol.json -f ci/summary.jq "$out/23.json" >"$out/summary.txt"
cat "$out/summary.txt" >>"$GITHUB_STEP_SUMMARY"
cat "$out/summary.txt"
if [ "$rc" -eq 0 ] && jq -e 'all(.[5][]; .[2]==0) and (.[3]|length)==7' "$p/now" >/dev/null; then
    if [ -x "$ZYME" ]; then sh ci/impact.sh "$out"; fi
    cp "$p/now" "$history/last.json"
fi
exit "$rc"
