set -eu
umask 077
d=$1
jq -cSe '[.tests,[.rows[]|[.case,.wire,.decision[0][2][0],.decision[0][2][3]]]]' "$d/quotes" >"$d/quote-identity"
oracle=$(shasum -a 256 <"$d/quote-identity" | cut -d' ' -f1)
if [ "$2" = seal ]; then
    printf '%s\n' "$oracle"
    exit
fi
test "$oracle" = "$(jq -er '.selected.quotes|select(.v==1)|.oracle' "$d/binding")"
jq -ce '.rows[]|.decision[0][2][0],.decision[0]' "$d/quotes" >"$d/quote-frames"
"$2" 0 <"$d/quote-frames" >"$d/quote-answers"
jq -ce --slurpfile answers "$d/quote-answers" --slurpfile ref "$d/selected" --arg oracle "$oracle" '
    def eligible($a;$b): all(range(4); 100*$b[.] <= [97,103,103,97][.]*$a[.]);
    def recompute: [.[0]|sort|.[10],.[18]] + [.[1]|max];
    def paired($binary;$k):
        .decision as [$q,$r] | $q[2] as [$req,$seal,$bins,$out] |
        $r[5] as $pairs | .plan as $p | $req[3] as $names |
        $bins==$binary and $q[:2]==[67,3] and $req[:2]==[65,3] and
        $out[0]==$out[1] and $r[:2]==[67,3] and $p[:3]==[65,3,$seal] and
        $p[6]==false and $r[6]==false and .applied==([$r[2]]+$out[0]) and
        ($p[3]|length)==[1,1,2,8,256][$k] and
        $p[7]==[($names|length),($p[3]|length)] and
        ($p[4]|length)==($names|length) and ($p[5]|add)==($names|length) and
        all(range($names|length); $names[.] == $names[$p[3][$p[4][.]]]) and
        (if $k<2 then $ref[0].rows[$k+2] as $orig |
            $req[2]==$orig.input and $out[0]==$orig.out[1] and $names==["n"]
        else ($names|length)==256 end) and
        all(range(2); . as $pass |
            all(range(2); . as $side |
                $pairs[$pass][$side]==(($q[3][$pass][$side]|recompute)+[$binary[$side][0]])) and
            $r[3][$pass]==(if eligible($pairs[$pass][0];$pairs[$pass][1]) then 0 else 1 end)) and
        $r[2]==(if $r[3]==[0,0] then 1 else 0 end);
    .binary as $b | .rows as $rows | .tests as $t |
    select(.v==1 and .graph==[650,651,652] and .scope=="immutable_WTN_quote_process_warm_fs" and
        .retry==false and .dispatch==false and .samples==[2,20,5] and
        .fields==["p50_ns","p95_ns","peak_rss_B","exe_B"] and
        $t.refused==15 and $t.limit[0]==25856 and $t.cap[1]==(1048576/$t.cap[0]|floor) and
        ($t.checks|map([.[0],.[1][0][0],.[1][1][0]]))==[[0,0,0],[1,0,0],[2,1,0],[3,1,0]] and
        ($rows|map(.case))==["ready","cycle","pair","repeat","distinct"] and
        $b[0][1]==$ref[0].binary[1] and
        ([$rows[]|.plan,.decision[1]]==$answers) and ($answers|length)==10 and
        all(range(5);. as $k |$rows[$k]|paired($b;$k))) |
    {graph,scope,dispatch,retry,fields,samples,binary,oracle:$oracle,refused:$t.refused,
        rows:[$rows[]|.decision[1] as $r|$r[5] as $pairs|
        {case,requests:(.plan[4]|length),slots:(.plan[3]|length),wire,applied,
        pick:$r[2],flags:$r[3],seal:$r[4],pairs:$pairs,
        met_1000x:[range(4) as $i | all($pairs[];.[0][$i]>=1000*.[1][$i])]}]}' "$d/quotes"
