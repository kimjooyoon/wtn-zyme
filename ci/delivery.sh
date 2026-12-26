set -eu
d=$1
z=${ZYME:-target/release/wtn-zyme}
jq -ce '.rows[]|[67,.scope[2],[.observed[]|[.ns[0],.ns[1],.rss_B[2],.wire_B]]]' "$d/56.json" >"$d/queries"
"$z" 0 <"$d/queries" >"$d/choices"
jq -nce --slurpfile cpu "$d/21.json" --slurpfile spec "$d/binding" --slurpfile doc "$d/56.json" --slurpfile decisions "$d/choices" '
    def matrix: [["--buyer","--ledger-buyer"][] as $who | [false,true][] as $rev |
        [[1,7,false],[17,7,false],[256,7,false],[256,256,false],[256,256,true]][]|[$who,$rev]+.];
    def series: (type=="array" and length==3 and .==sort and all(.[];type=="number" and .>0 and .==floor));
    $doc[0] as $s | $s.rows as $r |
    select(([$cpu,$spec,$doc]|all(length==1)) and
        ($cpu[0][1]=="aarch64-apple-darwin" or $cpu[0][1]=="aarch64-unknown-linux-gnu") and
        $s.v==1 and $s.peer==$spec[0].delivery and $s.graph==[547,549,550,551,552] and
        $s.paths==["base.serial","new.serial","base.pipeline","new.batch"] and
        $s.allowance==0 and $s.dispatch==false and $s.retry==false and $s.consumed==false and
        $s.samples==[31,3] and $s.warmup==5 and ($r|map(.scope))==matrix and
        ($r|map(.route))==$decisions and all($decisions[];.[0]==67 and .[3]==false) and
        all($r|group_by(.scope[2:])[]; (map(.matched)|unique|length)==1 and (map(.input)|unique|length)==1) and
        all($r[]; .scope[2] as $n | .observed as $m | (.matched|test("^[a-f0-9]{64}$")) and
            ($m|length)==4 and ([$m[].calls]==[$n,$n,$n,1]) and
            ([$m[:3][].reply]|unique|length)==1 and ([$m[:3][].request]|unique|length)==1 and
            all($m[]; (.ns|series) and (.parse_ns|series) and (.rss_B|series)) and
            .met==[["ns","rss_B"][] as $k|($m[0][$k][0] >= 1000*$m[3][$k][0])])) |
    {v:1,graph:$s.graph,peer:$s.peer,host:$cpu[0],binary:$s.binary,paths:$s.paths,
        samples:$s.samples,units:$s.units,clock:$s.clock,rss:$s.rss,
        preferred:[$r[]|[.scope,.route[1],.route[2],.met]],
        short:[$r[]|select(.scope[2:]==[256,7,false])|[.scope[:2],[.observed[]|[.wire_B,.ns,.parse_ns,.rss_B]]]],
        dispatch:false,retry:false,consumed:false}'
