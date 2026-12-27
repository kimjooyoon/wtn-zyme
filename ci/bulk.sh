set -eu
umask 077
tmp=$1
d=$2
sh ci/vectors.sh "$tmp" >"$tmp/results"
sh ci/crash.sh >"$tmp/crash"
jq -nce --slurpfile checkpoint "$tmp/checkpoint.json" --slurpfile vectors "$tmp/results" \
    --slurpfile crash "$tmp/crash" --slurpfile original "$d/original.json" '
    select(([$checkpoint,$vectors,$crash,$original]|all(length==1)) and
       $vectors[0].source==$checkpoint[0].source and
       $original[0].source!=null and $original[0].authority=="none" and
       $crash[0].safety=="unsat" and $crash[0].refinement=="unsat") |
    {v:1,vectors:($vectors[0]|del(.source)),crash:$crash[0],original:$original[0]}' >"$tmp/bulk"
if [ "${3-}" = emit ]; then
    exec "$ZYME" 20 rows ci/bulk.json <"$tmp/bulk"
fi
jq -ce --slurpfile expected ci/bulk.json --slurpfile actual "$tmp/bulk" \
    --slurpfile g "$d/62.json" '
    select($actual==$expected and $actual[0].original.source==$g[0].repo.wtn[0] and
        $actual[0].crash.model==.models[-1][1] and .models[-1][0]=="proof/ledger/crash.smt2") |
    .v=4 | .execution=$actual[0]' "$tmp/checkpoint.json"
