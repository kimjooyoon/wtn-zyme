set -eu
umask 077
d=$1
jq -ceS '[.tests,[.rows[]|[.writes,.wire,(.decision[0][2]|.[:3]+.[4:])]]]' "$d/claims" >"$d/claim-identity"
oracle=$(shasum -a 256 <"$d/claim-identity" | cut -d' ' -f1)
if [ "$2" = seal ]; then
    printf '%s\n' "$oracle"
    exit
fi
test "$oracle" = "$(jq -er '.selected.claims|select(.v==1)|.oracle' "$d/binding")"
jq -ce '.rows[]|.decision[0][2] as $s | $s[0],([64,81]+$s[0][2:]+[$s[1]]),.decision[0]' "$d/claims" >"$d/claim-requests"
"$2" 0 <"$d/claim-requests" >"$d/claim-replies"
jq -ce --slurpfile frames "$d/claim-replies" --slurpfile ref "$d/selected" --arg oracle "$oracle" '
    def pass($a;$b): all(range(4);100*$b[.]<=[97,103,103,97][.]*$a[.]);
    def readback: [.[0]|sort|.[10],.[18]]+[.[1]|max];
    def paired($bin;$k):
        .decision as [$q,$r] | $q[2] as [$request,$grant,$tag,$exe,$initial,$results] |
        $frames[3*$k] as $raw | $frames[3*$k+1] as $review | $r[5] as $pairs |
        .writes as $n |
        $q[:2]==[67,4] and $request==[64,80,$initial[1],[3,$n,[],[[8,2,[0,1],40]]],[2,3,[[2],[1],[2,9]]]] and
        $grant==[257,1,2,0,$n-1,0,0,40*$n,40,$n] and $raw[1]==[80,3,$initial[1],$tag] and
        $review==($raw[:3]+[$grant,0]) and $raw[2][:3]==[$n,40*$n,3] and
        $raw[2][3]+$initial[0]==$results[0][0][0] and .wire==[$raw[2][4],($raw[3]|utf8bytelength)] and
        $exe==$bin and $results[0]==$results[1] and $r==$frames[3*$k+2] and $r[:2]==[67,4] and
        $r[6]==false and .applied==[$r[2],$results[0]] and
        all(range(2); . as $p |
            all(range(2);. as $i| $pairs[$p][$i]==(($q[3][$p][$i]|readback)+[$bin[$i][0]])) and
            $r[3][$p]==(if pass($pairs[$p][0];$pairs[$p][1]) then 0 else 1 end)) and
        $r[2]==(if $r[3]==[0,0] then 1 else 0 end);
    .rows as $rows|.binary as $bin|
    select(.v==1 and .graph==[676,677,678,679] and .scope=="WTN_add_snapshot_fresh_ledger_warm_fs" and
        .processes==[2,1] and .samples==[2,20,5] and .fields==["p50_ns","p95_ns","peak_rss_B","exe_B"] and
        .dispatch==false and .retry==false and .tests.winner==1 and .tests.uncertain==21 and
        .tests.scope==9 and .tests.narrower==[2,3] and (.tests.unchanged|unique|length)==7 and
        $bin[0][1]==$ref[0].binary[1] and ($frames|length)==6 and ($rows|map(.writes))==[1,4096] and
        all(range(2);. as $k|$rows[$k]|paired($bin;$k)))|
    {graph,scope,fields,processes,samples,binary,dispatch,retry,oracle:$oracle,
     controls:(.tests|del(.unchanged)),rows:[$rows[]|.decision[1] as $r |
        {writes,wire,applied,pick:$r[2],flags:$r[3],seal:$r[4],pairs:$r[5],
        stdin_1000x:(.wire[0]>=1000*.wire[1]),
        met_1000x:[range(4) as $i|all($r[5][];.[0][$i]>=1000*.[1][$i])]}]}' "$d/claims"
