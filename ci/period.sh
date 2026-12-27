set -eu
d=$1
z=${ZYME:-target/release/wtn-zyme}
t=$(mktemp -d)
trap 'rm -r "$t"' EXIT
case "$2" in
    test)
        sh ci/period-proof.sh >"$t/proof"
        ZYME="$z" BRIDGE=${BRIDGE:-bridge/target/release/wtn-zyme-bridge} sh ci/period-check.sh >"$t/matrix"
        ;;
    replay)
        jq -ce '.proof' "$d/period.json" >"$t/proof"
        jq -ce '.matrix' "$d/period.json" >"$t/matrix"
        ;;
    *) exit 2 ;;
esac
jq -cse '
    select(length==1)|[62,18,.[0].cycle[0],.[0].period]|
    ., (.[2][0][1]+=1), (.[3][0][1][0]+=1), (.[3][0][2][1]="stale"),
    del(.[2][1][0]), del(.[3][1][30]), (.[2][1]|=reverse), (.[3][1][0][1]=1),
    (.[3][1][1][2][0][0]=0), (.[2][1][2][2][2][1]=-1), (.[3][1][3][2][1][1]=0),
    (.[3][1][4][2][0][0]=549755813887), (.[3][1][5][2]+=[[1,1]]),
    (.[2][1][6][2][1]+=[0]), (.[3]+=[null])' "$d/8.json" >"$t/in"
"$z" 0 <"$t/in" >"$t/res"
jq -cse --slurpfile data "$d/8.json" --slurpfile spec ci/period.json --slurpfile peer ci/peers.json \
    --slurpfile proof "$t/proof" --slurpfile matrix "$t/matrix" \
    --arg model "$(shasum -a 256 <proof/ledger/Period.smt2 | cut -d' ' -f1)" '
    select(length==15 and .[0][0]==62 and all(.[1:][];.[0]==-1)) |
    select($proof==[$spec[0].proof] and $proof[0].model==$model and $proof[0].safety=="unsat" and
      $matrix==[$spec[0].matrix] and $matrix[0].source==$peer[0][0][2] and $data[0].period[0]==$spec[0].witness) |
    $data[0].cycle[0] as $c | $data[0].period as $p |
    def stats: sort|[.[0],.[15],.[30],(((.[30]-.[0])*10000/.[0])|ceil)];
    def metrics: [([.[][0]]|stats),([.[][1]]|stats)];
    ([$p[1][]|.[2] | [.[0][0]+.[1][0],([.[0][1],.[1][1]]|max)]]|metrics) as $b |
    [ (0,2) as $j |
      ([$c[1][]|.[2][$j]]|metrics) as $a |
      [range(2) as $i| ([$a[$i][3],$b[$i][3]]|max)<=300] as $stable |
      [range(2) as $i| $b[$i][2]<=$a[$i][0]] as $safe |
      [range(2) as $i| $b[$i][2]*100<$a[$i][0]*97] as $gain |
      ($stable+$safe|all) as $ok |
      {op:(if $j==0 then "wtn.snapshot" else "bridge.77" end),mode:98,
       choice:(if $ok and ($gain|any) then 98 else 0 end),
       before:$a,after:$b,stable:$stable,no_loss:$safe,gains:$gain,
       median_1000x:[range(2) as $i| $a[$i][1]>=1000*$b[$i][1]],
       met_1000x:[range(2) as $i| $ok and $a[$i][0]>=1000*$b[$i][2]]}
    ] as $rows |
    [$p[0][2][0],$p[0][1][0]] as $bytes |
    select($bytes[0]>$bytes[1] and $bytes[1]>0 and $p[0][2]==$c[0][3][3]) |
    .[0][1] |
    select(.=={v:1,pairs:31,limit_bp:300,order:"rotate3_alternate_first_last",
        metrics:["serial_elapsed_ns","max_child_peak_rss_B"],rows:$rows,
        choice:(if all($rows[];.choice==98) then 98 else 0 end),
        wire_choice:98,bytes:$bytes,wire_1000x:($bytes[0]>=1000*$bytes[1]),
        dispatch:false,retry:false,promote:false}) |
    {proof:$proof[0],matrix:$matrix[0],controls:$c,trials:$p,score:.,rejected:14}' "$t/res"
