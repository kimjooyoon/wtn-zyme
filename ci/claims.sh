set -eu
umask 077
d=$1
jq -ceS '[.tests,[.rows[]|[.writes,.wire,(.decision[0][2]|.[:3]+.[4:6])]]]' "$d/claims" >"$d/claim-identity"
oracle=$(shasum -a 256 <"$d/claim-identity" | cut -d' ' -f1)
if [ "$2" = seal ]; then
    printf '%s\n' "$oracle"
    exit
fi
test "$oracle" = "$(jq -er '.selected.claims|select(.v==1)|.oracle' "$d/binding")"
if jq -e '.selected.claims|has("draft")' "$d/binding" >/dev/null; then
    jq -e '.selected.claims.draft==1' "$d/binding" >/dev/null
    jq -ce '.tests.draft | select(.v==1 and .graph==[693,694,695] and .dispatch==false and .retry==false and
        .refused.scope==11 and .refused.priority==18 and .refused.stale==19 and (.refused.excluded|unique|length)==7 and
        [.rows[]|.[:2]]==[[1,false],[3,true],[4096,false]]) |
        .rows[] | . as [$n,$mixed,$wire,$digests] |
        [64,82,$digests[0][1],2,if $mixed then [[2,12],[0,20],[1,68]] else [range($n)|[.,40]] end]' "$d/claims" >"$d/plan-requests"
    "$2" 0 <"$d/plan-requests" >"$d/plan-replies"
    jq -ces 'select(length==3)|.[]|[64,83,.,.[2][3],.[5]], [64,80,.[2][2],.[3],.[4]]' "$d/plan-replies" >"$d/plan-check"
    "$2" 0 <"$d/plan-check" >"$d/plan-outputs"
    jq -e --slurpfile drafts "$d/plan-replies" --slurpfile out "$d/plan-outputs" '
        .tests.draft.rows as $rows | ($out|length)==6 and all(range(3); . as $i |
        $rows[$i] as [$n,$mixed,$wire,$digests] | $drafts[$i] as $p | $out[2*$i] as $check | $out[2*$i+1] as $b |
        $p[:2]==[64,82] and $p[2]==$b[1] and $p[4]==[2,1,[[2]]] and $p[5][0]==257 and
        $check==($b[:3]+[$p[5],0]) and $b[0]==64 and $b[1][:3]==[80,3,$digests[0][1]] and
        $b[2][0]==$n and $b[2][2]==1 and $digests[2][0]==$wire[1] and $digests[0][0]+$b[2][3]==$digests[3][0] and
        $wire==[$digests[1][0],($p|tojson|utf8bytelength),($b[3]|utf8bytelength),$b[2][4]])' "$d/claims" >/dev/null
    for i in 0 1 2; do
        test "$(jq -cjs ".[$i]" "$d/plan-replies" | shasum -a 256 | cut -d' ' -f1)" = "$(jq -er ".tests.draft.rows[$i][3][2][1]" "$d/claims")"
    done
else
    jq -e '.tests|has("draft")|not' "$d/claims" >/dev/null
fi
if jq -e '.selected.claims|has("selection")' "$d/binding" >/dev/null; then
    jq -e '.selected.claims|.selection==1 and .draft==1' "$d/binding" >/dev/null
    jq -ce '.tests.selection as $t | .rows[2].decision[0][2] as $s |
        select($t.v==1 and $t.graph==[704,705,706,707,711] and $t.n==3500 and $t.dispatch==false and $t.retry==false and
            $t.refused=={scope:8,stale:19,uncertain:21,previous:4,duplicate:27,ordered:31,committed:$s[5][0][0][1]}) |
        [64,84,$s[4][1],65535,[range($t.n)|[((537*.+65280)%65536),4*(2+((.*.+347*.+703)%10819))]]]' "$d/claims" >"$d/select-request"
    "$2" 0 <"$d/select-request" >"$d/select-reply"
    jq -e --slurpfile reply "$d/select-reply" --slurpfile q "$d/select-request" '
        .tests.selection as $t | .rows[2].decision[0][2] as $s | $s[0][2] as $p |
        (.rows[3].decision[0][2][:6]==$s) and (.rows[3].decision[0][3]!=.rows[2].decision[0][3]) and
        $reply==[$p] and $t.terms==$p[4] and
        $t.wire==[([65535,($q[0][4]|map(.[0]))]|tojson|utf8bytelength),($p[3]|tojson|utf8bytelength),($p|tojson|utf8bytelength)]' "$d/claims" >/dev/null
else
    jq -e '.tests|has("selection")|not' "$d/claims" >/dev/null
fi
if jq -e '.selected.claims|has("direct")' "$d/binding" >/dev/null; then
    jq -e '.selected.claims|.direct==1 and .selection==1' "$d/binding" >/dev/null
    jq -e '.rows[4].decision[0] as $q | $q[2][:6]==.rows[2].decision[0][2] and
        ([.rows[2:5][]|.decision[0][3]]|unique|length)==3 and
        .tests.direct=={graph:[706,712,711],winner:1,refused:[31,18,31,31,27,4,19,19],applied:$q[2][5][0]}' "$d/claims" >/dev/null
else
    jq -e '.tests|has("direct")|not' "$d/claims" >/dev/null
fi
if jq -e '.selected.claims|has("market")' "$d/binding" >/dev/null; then
    sh ci/market.sh "$d" "$2"
else
    jq -e '.tests|has("market")|not' "$d/claims" >/dev/null
fi
if jq -e '.selected.claims|has("session")' "$d/binding" >/dev/null; then
    sh ci/session.sh "$d"
else
    jq -e '.tests|has("session")|not' "$d/claims" >/dev/null
fi
if jq -e '.selected.claims|has("preference")' "$d/binding" >/dev/null; then
    jq -e '.selected.claims|.preference==1 and .session==1' "$d/binding" >/dev/null
    sh ci/preference.sh "$d" "$2"
else
    jq -e 'has("preference")|not' "$d/claims" >/dev/null
fi
jq -ce '.rows[]|.decision[0][2] as $s | $s[0],
    (if $s[0][1]==95 then [63,["run","claim_seal",$s[0][2:]]]
     elif $s[0][1]==91 then [63,["run","claim_review",$s[0][2:]]]
     elif $s[0][1]==85 then [63,["run","claim_verify",$s[0][2:]]] else [64,81]+$s[0][2:]+[$s[1]] end),.decision[0]' "$d/claims" >"$d/claim-requests"
"$2" 0 <"$d/claim-requests" >"$d/claim-replies"
jq -ce --slurpfile frames "$d/claim-replies" --slurpfile ref "$d/selected" --arg oracle "$oracle" '
    def pass($a;$b): all(range(4);100*$b[.]<=[97,103,103,97][.]*$a[.]);
    def readback: [.[0]|sort|.[10],.[18]]+[.[1]|max];
    def paired($bin;$k):
        .decision as [$q,$r] | $q[2] as [$request,$grant,$tag,$exe,$initial,$results] |
        $frames[3*$k] as $raw | $frames[3*$k+1] as $review | $r[5] as $pairs |
        .writes as $n |
        ($raw[3]|utf8bytelength) as $len | $q[2][6] as $t |
        (if $k==3 then $t[1][0] else 0 end) as $extra |
        $q[:2]==[67,4] and (if $k==6 then
            $request[2] as $p | $request==[64,95,$p,$tag,$grant] and $review[1].data==$raw[2:4] and
            $raw[1]==$p[2] and $raw[2]==[$n,$grant[7],1,$p[3][3][4],($p[3][3][4]+11)] and
            $raw[3]==(([92,$tag,$grant]|tojson)+"\n") and $len==.wire[1]
        elif $k==5 then
            $request[2] as $p | $request==[64,91,$p,$tag,$grant] and $review[1].data==$raw[1:3] and
            $p[:3]==[64,90,[92,3,$initial[1],$tag]] and $raw[1]==$p[2] and $raw[3]==($p|tojson) and
            $raw[2]==[$n,$grant[7],1,$p[3][3][4],($p[3][3][4]+11)]
        elif $k>=2 then
            $request[2] as $p | $request==[64,85,$p,$tag,$grant] and $review[1].data==[$raw] and
            $p==[64,84,[86,3,$initial[1],$tag],[65535,65280,537,65536,$n],$p[4],$grant] and
            $grant==[259,65535,65535,17,65531,0,0,76372032,43280,$n] and $raw[1]==$p[2] and
            $raw[2][:3]==[$n,$grant[7],1] and $raw[3]==($p[3]|tojson)
        else $request==[64,80,$initial[1],[3,$n,[],[[8,2,[0,1],40]]],[2,3,[[2],[1],[2,9]]]] and
        $grant==[257,1,2,0,$n-1,0,0,40*$n,40,$n] and $raw[1]==[80,3,$initial[1],$tag] and
        $review==($raw[:3]+[$grant,0]) and $raw[2][:3]==[$n,40*$n,3] end) and
        $raw[2][3]+$initial[0]==$results[0][0][0] and
        (if $k==6 then $t[0]==96 elif $k==5 then $t[0]==90 elif $k>=3 then
            ($q[2]|length)==7 and
            (if $k==3 then $t[0]==84 and .wire==[$raw[2][4],(2*$len+1+($request|tojson|utf8bytelength))]
             else $t[0]==88 and .wire==[$raw[2][4],($len+($request[2]|tojson|utf8bytelength))] end) and
            all(range(2);. as $p| $q[3][$p][1]==[($t[-1][$p][:20]|map(add)),($t[-1][$p][20:]|map(max))])
        else ($q[2]|length)==6 and .wire==[$raw[2][4],$len] end) and
        $exe==$bin and $results[0]==$results[1] and $r==$frames[3*$k+2] and $r[:2]==[67,4] and
        $r[6]==false and .applied==[$r[2],$results[0]] and
        all(range(2); . as $p |
            all(range(2);. as $i| $pairs[$p][$i]==(($q[3][$p][$i]|readback)+[($bin[$i][0]+$i*$extra)])) and
            $r[3][$p]==(if pass($pairs[$p][0];$pairs[$p][1]) then 0 else 1 end)) and
        $r[2]==(if $r[3]==[0,0] then 1 else 0 end);
    .rows as $rows|.binary as $bin|
    (if .tests.session then [1,4096,3500,3500,3500,.tests.market.n,.tests.market.n] elif .tests.market then [1,4096,3500,3500,3500,.tests.market.n] elif .tests.direct then [1,4096,3500,3500,3500] elif .tests.selection then [1,4096,3500,3500] else [1,4096] end) as $counts |
    select(.v==1 and .graph==[676,677,678,679] and .scope=="WTN_add_snapshot_fresh_ledger_warm_fs" and
        .processes==[2,1] and .samples==[2,20,5] and .fields==["p50_ns","p95_ns","peak_rss_B","exe_B"] and
        .dispatch==false and .retry==false and .tests.winner==1 and .tests.uncertain==21 and
        .tests.scope==9 and .tests.narrower==[2,3] and (.tests.unchanged|unique|length)==7 and
        $bin[0][1]==$ref[0].binary[1] and ($frames|length)==3*($counts|length) and ($rows|map(.writes))==$counts and
        all(range($counts|length);. as $k|$rows[$k]|paired($bin;$k)))|
    {graph,scope,fields,processes,samples,binary,dispatch,retry,oracle:$oracle,
     controls:(.tests|del(.unchanged)),rows:[$rows[]|.decision[1] as $r |
        {writes,wire,applied,pick:$r[2],flags:$r[3],seal:$r[4],pairs:$r[5],
        stdin_1000x:(.wire[0]>=1000*.wire[1]),
        met_1000x:[range(4) as $i|all($r[5][];.[0][$i]>=1000*.[1][$i])]}+
        (if .decision[0][2][6] then .decision[0][2][6] as $t |
            (if $t[0]==96 then
                {graph:[727,678],processes:[3,1],scope:"dense_plain_snapshot_add_balance_retained_host_approval",
                 policy_argv_B:(.decision[0][2][0][2][3][0]|tojson|utf8bytelength),
                 stages:[$t[1:3][] as $side|[$side[] as $w|[range($w[0]|length) as $i |
                    [($w[:20]|map(.[$i])),($w[20:]|map(.[$i]))]|readback|if .[2]==null then .[:2] else . end]]],
                 session_peak_B:[$t[2][]|.[20:]|map(.[0])|max]}
             elif $t[0]==90 then
                {graph:[715,717,678],processes:[3,2],scope:"dense_plain_snapshot_add_balance_native_processes_external_approval",
                 stages:[$t[1:][] as $side|[$side[] as $w|[range($w[0]|length) as $i |
                    [($w[:20]|map(.[$i])),($w[20:]|map(.[$i]))]|readback]]]}
             else (if $t[0]==88 then {graph:[711,706,712,678],processes:[2,2],scope:"scan_direct_external_approval"}
             else {graph:[711,706,705,707,678],processes:[2,3],scope:"scan_verify_apply_external_approval",verifier:$t[1]} end) |
            .stages=[$t[-1][] as $w | [range($t|length) as $i | [($w[:20]|map(.[$i])),($w[20:]|map(.[$i]))]|readback]] end)
         elif .decision[0][2][0][1]==85 then {graph:[705,707,678],processes:[2,1],scope:"preverified_apply"}
         else {} end)]}+(if has("preference") then {preference} else {} end)' "$d/claims" >"$d/claim-summary"
if jq -e '.selected.claims|has("profile")' "$d/binding" >/dev/null; then
    jq -e '.selected.claims.preference==1' "$d/binding" >/dev/null
    sh ci/claim-profile.sh verify "$d" "$2" >"$d/profile-verified"
    jq -ce --slurpfile p "$d/profile-verified" 'select(($p|length)==1)|.profile=$p[0]' "$d/claim-summary"
else
    jq -e 'has("profile")|not' "$d/claims" >/dev/null
    cat "$d/claim-summary"
fi
