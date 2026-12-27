set -eu
umask 077
d=$1
jq -cSe '[.tests,[.rows[]|[.case,.wire,.decision[0][2][0],.decision[0][2][3]]]]' "$d/quotes" >"$d/quote-identity"
oracle=$(shasum -a 256 <"$d/quote-identity" | cut -d' ' -f1)
if [ "$2" = seal ]; then
    printf '%s\n' "$oracle"
    exit
fi
version=$(jq -er '.selected.quotes.v|select(.==1 or .==2)' "$d/binding")
test "$oracle" = "$(jq -er '.selected.quotes.oracle' "$d/binding")"
test "$version" = "$(jq -er '.v' "$d/quotes")"
jq -ce '.rows[]|.decision[0][2][0],.decision[0]' "$d/quotes" >"$d/quote-frames"
"$2" 0 <"$d/quote-frames" >"$d/quote-answers"
jq -ce --slurpfile answers "$d/quote-answers" --slurpfile ref "$d/selected" --arg oracle "$oracle" '
    def eligible($a;$b): all(range(4); 100*$b[.] <= [97,103,103,97][.]*$a[.]);
    def recompute: [.[0]|sort|.[10],.[18]] + [.[1]|max];
    def slot($req;$p;$out;$k):
        $req[3] as $names |
        $req[:2]==[65,3] and ($p[3]|length)==[1,1,2,8,256][$k] and
        $p[7]==[($names|length),($p[3]|length)] and
        ($p[4]|length)==($names|length) and ($p[5]|add)==($names|length) and
        all(range($names|length); $names[.] == $names[$p[3][$p[4][.]]]) and
        (if $k<2 then $ref[0].rows[$k+2] as $orig |
            $req[2]==$orig.input and $out[0]==$orig.out[1] and $names==["n"]
        else ($names|length)==256 end);
    def expanded($req;$p;$out;$trace;$original):
        $req[:2]==[65,4] and $req[3]==["n",0,31,256,256] and
        $p[3]==[256,256,true] and $p[4]==[.wire[1],(($req|tojson|utf8bytelength)+1)] and
        $p[4][1]<$p[4][0] and $p[5]==false and .wire==$original.wire and
        $original.decision[0][2][0][3]==[range(256)|"n\(. * 31 % 256)"] and
        $out==$original.decision[0][2][3] and
        $trace==[65,1,$p[2],256,("54"+("55"*63)),$out[0]];
    def paired($binary;$k;$original):
        .decision as [$q,$r] | $q[2] as [$req,$seal,$bins,$out] |
        $r[5] as $pairs | .plan as $p |
        $bins==$binary and $q[:2]==[67,3] and
        $out[0]==$out[1] and $r[:2]==[67,3] and $p[:3]==[65,$req[1],$seal] and
        $p[6]==false and $r[6]==false and .applied==([$r[2]]+$out[0]) and
        (if $k==5 then expanded($req;$p;$out;$q[2][4];$original)
        else slot($req;$p;$out;$k) end) and
        all(range(2); . as $pass |
            all(range(2); . as $side |
                $pairs[$pass][$side]==(($q[3][$pass][$side]|recompute)+[$binary[$side][0]])) and
            $r[3][$pass]==(if eligible($pairs[$pass][0];$pairs[$pass][1]) then 0 else 1 end)) and
        $r[2]==(if $r[3]==[0,0] then 1 else 0 end);
    .binary as $b | .rows as $rows | .tests as $t |
    select((if .v==1 then .graph==[650,651,652] and ($rows|length)==5
        else .graph==[650,651,652,666,667,668] and ($rows|length)==6 and
             $t.families.reject==24 and ($t.families.rows|map(.[0]))==[range(11)] and
             all($t.families.rows[]; .[1][3]==16 and (.[2]|add)==16) end) and
        .scope=="immutable_WTN_quote_process_warm_fs" and
        .retry==false and .dispatch==false and .samples==[2,20,5] and
        .fields==["p50_ns","p95_ns","peak_rss_B","exe_B"] and
        $t.refused==15 and $t.limit[0]==25856 and $t.cap[1]==(1048576/$t.cap[0]|floor) and
        ($t.checks|map([.[0],.[1][0][0],.[1][1][0]]))==[[0,0,0],[1,0,0],[2,1,0],[3,1,0]] and
        ($rows|map(.case))==["ready","cycle","pair","repeat","distinct","series"][:($rows|length)] and
        $b[0][1]==$ref[0].binary[1] and
        ([$rows[]|.plan,.decision[1]]==$answers) and ($answers|length)==(2*($rows|length)) and
        all(range($rows|length);. as $k |$rows[$k]|paired($b;$k;$rows[4]))) |
    {graph,scope,dispatch,retry,fields,samples,binary,oracle:$oracle,refused:$t.refused,
        rows:[$rows[]|.decision[1] as $r|$r[5] as $pairs|
        (if .plan[1]==4 then {requests:.plan[3][0],slots:.plan[3][1],request_B:.plan[4],trace:.decision[0][2][4]}
         else {requests:(.plan[4]|length),slots:(.plan[3]|length)} end)+
        {case,wire,applied,
        pick:$r[2],flags:$r[3],seal:$r[4],pairs:$pairs,
        met_1000x:[range(4) as $i | all($pairs[];.[0][$i]>=1000*.[1][$i])]}]}+
        (if .v==2 then {families:$t.families} else {} end)' "$d/quotes"
