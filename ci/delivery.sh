set -eu
d=$1
z=${ZYME:-target/release/wtn-zyme}
jq -ce '
    def costs: [.observed[]|[.ns[0],.ns[1],.rss_B[2],.wire_B]];
    .binary[1] as $exe | .v as $v | .rows[] |
    [67,.scope[2],costs],
    (if $v==2 then [67,.scope[2],(.holdout|costs)],[68,[([$exe]+.scope),costs,(.holdout|costs)]] else empty end)
' "$d/56.json" >"$d/queries"
"$z" 0 <"$d/queries" >"$d/choices"
jq -nce --slurpfile cpu "$d/21.json" --slurpfile spec "$d/binding" --slurpfile doc "$d/56.json" --slurpfile decisions "$d/choices" --slurpfile queries "$d/queries" '
    def matrix: [["--buyer","--ledger-buyer"][] as $who | [false,true][] as $rev |
        [[1,7,false],[17,7,false],[256,7,false],[256,256,false],[256,256,true]][]|[$who,$rev]+.];
    def pin: type=="string" and test("^[a-f0-9]{64}$");
    def series($n): (type=="array" and length==$n and .==sort and all(.[];type=="number" and .>0 and .==floor));
    def valid:
        .scope[2] as $n | .observed as $m |
        (.input|pin) and (.matched|pin) and .route[0]==67 and .route[3]==false and
        ($m|length)==4 and ([$m[].calls]==[$n,$n,$n,1]) and
        ([$m[:3][].reply]|unique|length)==1 and ([$m[:3][].request]|unique|length)==1 and
        all($m[]; (.ns|series(3)) and (.parse_ns|series(3)) and (.rss_B|series(3)) and (.request|pin) and (.reply|pin)) and
        .met==[["ns","rss_B"][] as $k|($m[0][$k][0] >= 1000*$m[3][$k][0])];
    def applied:
        .selection as $pick | .scope[2] as $n | .scope[3] as $w | .scope[4] as $repeat |
        .holdout.scope==.scope and (.holdout|valid) and .holdout.matched!=.matched and
        ([.input,.holdout.input,.run.input]|unique|length)==3 and
        $pick[0]==68 and ($pick[1]|pin) and $pick[4]==false and $pick[3]==[.route[2],.holdout.route[2]] and
        $pick[2]==(if $pick[3]==[0,0] then 3 else 1 end) and
        (.run | (.input|pin) and (.manifest|pin) and (.token|pin) and .checked==$n and .reject==2 and
          (if $pick[2]==3 then
            .calls==[$n,1] and .paged[0]==($w+4+16*(if $repeat then 2 else $w+3 end)) and
            .paged[1]>1 and .paged[1]<=$n and .paged[2]>=1 and .paged[2]<.paged[1] and
            (.paged[3]|pin) and .paged[3]!=.token
           else .calls==[$n,$n] and .paged==null end) and
          (.ns|length)==2 and all(.ns[];series(2)) and
          .faster==(.ns[1][0]*100<=.ns[0][0]*97 and .ns[1][1]*100<=.ns[0][1]*103) and
          .met==(.ns[0][0]>=1000*.ns[1][0]));
    $doc[0] as $s | $s.rows as $r | ($s.v==2) as $v2 |
    select(([$cpu,$spec,$doc]|all(length==1)) and
        ($cpu[0][1]=="aarch64-apple-darwin" or $cpu[0][1]=="aarch64-unknown-linux-gnu") and
        ($s.v==1 or $v2) and $s.peer==$spec[0].delivery and
        $s.graph==([547,549,550,551,552]+if $v2 then [553,554,555] else [] end) and
        ($s.binary|length)==2 and all($s.binary[];pin) and $s.binary[0]!=$s.binary[1] and
        $s.paths==["base.serial","new.serial","base.pipeline","new.batch"] and
        $s.protocol==["2025-11-25","2026-07-28"] and $s.allowance==0 and $s.dispatch==false and $s.retry==false and $s.consumed==false and
        $s.samples==[31,3] and $s.warmup==5 and ($r|map(.scope))==matrix and
        [$r[]|.route,(if $v2 then .holdout.route,.selection else empty end)]==$decisions and
        all($r|group_by(.scope[2:])[]; (map(.matched)|unique|length)==1 and (map(.input)|unique|length)==1) and
        all($r[];valid) and
        (if $v2 then
            $s.application=={clock:"warm_request_to_digest",paths:["base.serial","zyme.stdio+new.selected"],samples:11,warmup:3,rss:null,budget_timed:false} and
            all($r|group_by(.scope[2:])[]; (map([.holdout.input,.holdout.matched,.run.input,.run.manifest])|unique|length)==1) and
            all($r[];applied)
         else true end)) |
    {v:$s.v,graph:$s.graph,peer:$s.peer,host:$cpu[0],binary:$s.binary,paths:$s.paths,
        samples:$s.samples,units:$s.units,clock:$s.clock,rss:$s.rss,
        preferred:[$r[]|[.scope,.route[1],.route[2],.met]],
        short:[$r[]|select(.scope[2:]==[256,7,false])|[.scope[:2],[.observed[]|[.wire_B,.ns,.parse_ns,.rss_B]]]],
        dispatch:false,retry:false,consumed:false} +
    (if $v2 then {
        application:$s.application,
        executed:[$r[]|[.scope,.selection[2],.selection[3],.run.calls,.run.ns,.run.faster,.run.met,.run.paged[:3]]],
        profiles:[range($r|length) as $i | $r[$i] | select(.selection[2]==3 and .run.faster) |
            {pin:.selection[1],profile:$queries[3*$i+2][1]}]
    } else {} end)'
