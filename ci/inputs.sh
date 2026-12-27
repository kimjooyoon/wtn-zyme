set -eu
umask 077
d=$1
for n in 1 64 256; do
    expected=$(jq -cn --argjson n "$n" '[range($n)|true]' | shasum -a 256 | cut -d' ' -f1)
    jq -e --argjson n "$n" --arg digest "$expected" '.rows[]|select(.n==$n)|.same==$digest' "$d/inputs" >/dev/null
done
jq -ce '
    (.gate[][2][][0]),
    (.rows[]|(.trace[0]|.[4]=null),.trace[0],.decision[0])' "$d/inputs" >"$d/input-requests"
"$2" 0 <"$d/input-requests" >"$d/input-replies"
jq -ce --slurpfile reply "$d/input-replies" '
    def hash: type=="string" and test("^[a-f0-9]{64}$");
    def meter: type=="array" and length==3 and .==sort and all(.[]; type=="number" and .==floor and .>0);
    def pair: length==2 and all(.[];length==2 and all(.[];meter));
    def summary($n):
        if type=="array" and length==$n and all(.[];type=="number" and .==floor and .>0)
        then sort | [.[($n/2|floor)],.[($n*95/100|ceil)-1],.[-1]]
        else error("sample") end;
    def size: tojson|utf8bytelength+1;
    def probe:
        .[0] as $state | .[2] as $steps | $steps[-1][1] as $final |
        (.[1]|hash) and ($steps|length)==(if $state==1 or $state==2 then 2 else 1 end)
        and $steps[0][0][4]==null and $steps[0][0][3][0][0]=="n.part" and
        (if ($steps|length)==2 then
            $steps[0][1][4]==[0] and $steps[0][0][:4]==$steps[1][0][:4] and
            $steps[1][0][4]==[$steps[0][1][5],[[0,$state==1]]]
        else true end) and $final[3]==[$state] and $final[4]==[] and
        $final[2]==[($state<2),(if $state<2 then null else 0 end),false,false];
    def metrics:
        . as $r | [range(2) as $pass|
            [range(2) as $i | $r.ns[$pass][$i][:2]+[$r.wtn_rss_B[$pass][$i][2],($r.wire[$i][2:]|add)]]];
    def checked($binary):
        .trace as $t | $t[0] as $req | .wire as $w |
        (.same|hash) and (.ns|pair) and (.wtn_rss_B|pair) and
        (.raw|length)==2 and .ns==(.raw[0]|map(map(summary(20)))) and
        .wtn_rss_B==(.raw[1]|map(map(summary(5)))) and .cold_zyme_rss_B==(.cold|summary(5)) and
        $req[:2]==[66,2] and $req[3][:2]==[.n,"p"] and
        $req[3][5]==(if .n==1 then "01" else "ff"*(.n/8) end) and
        $req[4]==[$t[1][5],[[0,true]]] and $t[1][4]==[0] and $t[1][3]==4 and
        $t[2][2:5]==[[true,null,false,false],1,[]] and ($w|length)==2 and
        ($w|all(.[];length==5 and all(.[];type=="number" and .==floor and .>=0) and .[2]>0 and .[3]>0)) and
        $w[0][:2]==[.n,1] and $w[1][:2]==[1,1] and $w[0][4]==0 and
        $w[1][4]==([($req|.[4]=null),$req,$t[1],$t[2]]|map(size)|add) and
        .decision[0]==[67,2,[$binary,$req[2],.same,.n],metrics] and .decision[1][5]==false and
        .applied[:3]==[.decision[1][2],.same,$w[.decision[1][2]]] and
        (.applied[3]|type=="number" and .>0) and (.cold_zyme_rss_B|meter);
    .binary as $bin |
    select(.v==1 and .graph==[643,644,647,649] and ($bin|hash) and
        .paths==["wtn.same_text","zyme.plan+wtn.same_text+zyme.review"] and
        .scope=="known_authorized_origins_warm_zyme_cold_wtn_to_bool_vector" and
        .wire==["orders","body_hashes","wtn_in_B","wtn_out_B","zyme_in_out_B"] and
        .dispatch==false and .retry==false and .samples==[20,5] and .units==["p50","p95","max"] and
        (.gate|map(.[0]))==[0,1,2,3] and all(.gate[];probe) and
        (.rows|map(.n))==[1,64,256] and all(.rows[];checked($bin)) and
        ([.rows[].trace[0][2]]|unique|length)==3 and
        ([.gate[][2][][1]]+[.rows[]|.trace[1],.trace[2],.decision[1]])==$reply and ($reply|length)==15)|
    {graph,binary,scope,paths,wire,samples,units,dispatch,retry,gate:[.gate[]|.[0]],
     rows:[.rows[]|.decision[0][3] as $m |
        {n,same,wire,ns,wtn_rss_B,cold_zyme_rss_B,applied,pick:.decision[1][2],flags:.decision[1][3],seal:.decision[1][4],
         met_1000x:[range(4) as $i|all($m[];.[0][$i]>=1000*.[1][$i])]}],
     fields:["p50_ns","p95_ns","wtn_peak_B","total_wire_B"]}' "$d/inputs"
