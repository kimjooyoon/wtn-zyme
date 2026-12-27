set -eu
umask 077
tmp=$1
d=$2
mode=${3-}
cases=ci/vectors.jsonl
case "$mode" in
    emit)
        shift 3
        if [ "$#" -gt 0 ]; then
            jq -cse --slurpfile p "$d/plan.json" --slurpfile old "$cases" '
              ($old|length) as $start |
              sort_by(.[0]) |
              select(length>0 and map(.[0])==[range($start+1;$start+1+length)] and
                all(.[]; type=="array" and length==4 and (.[2]|type=="array"))) |
              $old[], (.[] as [$rank,$op,$args,$preview] |
                [$rank,$p[0].sequence[$rank-1],$op,$args,[{authority:"none",dispatch:false,preview:$preview}]])' "$@" >"$tmp/ranked"
            cases="$tmp/ranked"
        fi ;;
    '') test "$#" = 2 ;;
    *) exit 2 ;;
esac
sh ci/vectors.sh "$tmp" "$cases" >"$tmp/results"
sh ci/crash.sh >"$tmp/crash"
sh ci/spans.sh >"$tmp/spans"
sh ci/race.sh >"$tmp/race"
jq -nce --slurpfile checkpoint "$tmp/checkpoint.json" --slurpfile vectors "$tmp/results" \
    --slurpfile race "$tmp/race" --slurpfile crash "$tmp/crash" --slurpfile spans "$tmp/spans" --slurpfile original "$d/original.json" '
    select(([$checkpoint,$vectors,$crash,$spans,$original,$race]|all(length==1)) and $spans[0].refinement=="unsat" and
       $vectors[0].source==$checkpoint[0].source and
       $race[0].refinement=="unsat" and $race[0].safety=="unsat" and
       $original[0].source==$original[0].append.source and $original[0].source!=null and $original[0].authority=="none" and
       $crash[0].safety=="unsat" and $crash[0].refinement=="unsat") |
    {v:3,race:$race[0],vectors:($vectors[0]|del(.source)),crash:$crash[0],original:$original[0],spans:$spans[0]}' >"$tmp/bulk"
if [ "$mode" = emit ]; then
    "$ZYME" 20 rows ci/bulk.json <"$tmp/bulk"
    if [ "$cases" = "$tmp/ranked" ]; then
        chmod 644 "$cases"
        mv "$cases" ci/vectors.jsonl
    fi
    exit 0
fi
jq -ce --slurpfile expected ci/bulk.json --slurpfile actual "$tmp/bulk" \
    --slurpfile g "$d/62.json" '
    select($actual==$expected and $actual[0].original.source==$g[0].repo.wtn[0] and
        .models[-3:]==[["proof/ledger/crash.smt2",$actual[0].crash.model],["proof/ledger/spans.smt2",$actual[0].spans.model],["proof/ledger/race.smt2",$actual[0].race.model]]) |
    .v=6 | .execution=$actual[0]' "$tmp/checkpoint.json"
