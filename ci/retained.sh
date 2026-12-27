set -eu
umask 077
z=${ZYME:-target/release/wtn-zyme}
t=$(mktemp -d)
trap 'rm -r "$t"' EXIT
case "$1" in
    test)
        test "$#" = 1
        sh ci/retained-proof.sh >"$t/proof"
        ZYME="$z" BRIDGE=${BRIDGE:-bridge/target/release/wtn-zyme-bridge} \
            PROGRAM=${PROGRAM:-bridge/target/release/wtn-zyme-program} sh ci/retained-check.sh >"$t/matrix"
        "${ZYME_EVIDENCE:-target/release/examples/evidence}" 8 retained >"$t/data"
        ;;
    replay)
        test "$#" = 2
        jq -ce '.proof' "$2" >"$t/proof"
        jq -ce '.matrix' "$2" >"$t/matrix"
        jq -ce '.samples' "$2" >"$t/data"
        ;;
    *) exit 2 ;;
esac
jq -cse '
    select(length==1)|[62,19,.[0]]|.,
    (.[2][0][0][1]+=1),(.[2][0][1]=""),(.[2][0][2]|=reverse),(.[2][0][3][5][0]+=1),
    (.[2][1]|=reverse),(.[2][1][0][1]=1),del(.[2][1][30]),
    del(.[2][1][1][2][2][1]),(.[2][1][2][2][1]+=[[1,1]]),
    (.[2][1][3][2][1][0][0]=0),(.[2][1][4][2][0][1][1]=-1),
    (.[2][1][5][2][2][1][0]=549755813887),(.[2][1][6][2][2][1][1]=549755813888),
    (.[2][1][7][2][2][0]+=[0]),(.[2][1][8][2][0][0][0]=1.5),(.[2]+=[false])' "$t/data" >"$t/req"
"$z" 0 <"$t/req" >"$t/answers"
jq -cse --slurpfile data "$t/data" --slurpfile spec ci/retained.json --slurpfile peer ci/peers.json \
    --slurpfile proof "$t/proof" --slurpfile matrix "$t/matrix" \
    --arg model "$(shasum -a 256 <proof/ledger/Retained.smt2|cut -d" " -f1)" '
    select(length==17 and .[0][0]==62 and all(.[1:][];.[0]==-1)) |
    select($data[0][0]==$spec[0].witness and $proof==[$spec[0].proof] and
      $proof[0].model==$model and $proof[0].safety=="unsat" and
      $matrix==[$spec[0].matrix] and $matrix[0].source==$peer[0][0][2] and
      $matrix[0].race_winners==1 and $matrix[0].output_fault==21 and $matrix[0].retry==false) |
    $data[0] as [$w,$r] |
    select(($r|length)==31 and all($r|to_entries[];.value[0]==.key and .value[1]==(.key%3)
      and (.value[2]|map(length))==[2,1,2] and all(.value[2][][];length==2 and
      all(.[];type=="number" and floor==. and .>0 and .<549755813888)))) |
    def stats: sort|[.[0],.[15],.[30],(((.[30]-.[0])*10000/.[0])|ceil)];
    def pair($a;$b;$op;$mode):
        [range(2) as $i|([$a[$i][3],$b[$i][3]]|max)<=300] as $stable |
        [range(2) as $i|$b[$i][2]<=$a[$i][0]] as $safe |
        [range(2) as $i|$b[$i][2]*100<$a[$i][0]*97] as $gain |
        ($safe+$stable|all) as $ok |
        {op:$op,mode:$mode,choice:(if $ok and ($gain|any) then $mode else 0 end),
         before:$a,after:$b,stable:$stable,no_loss:$safe,gains:$gain,
         median_1000x:[range(2) as $i|$a[$i][1]>=1000*$b[$i][1]],
         met_1000x:[range(2) as $i|$ok and $a[$i][0]>=1000*$b[$i][2]]};
    [range(3) as $j |
        [([$r[]|.[2][$j]|map(.[0])|add]|stats),([$r[]|.[2][$j]|map(.[1])|max]|stats)]
    ] as [$base,$plain,$packed] |
    [pair($base;$plain;"wtn.add+snapshot";78),pair($base;$packed;"wtn.add+snapshot";101),
     pair($plain;$packed;"program.78";101)] as $rows |
    (if $rows[1].choice==101 and $rows[2].choice==101 then 101 else $rows[0].choice end) as $choice |
    ($w[3]|map(.[0])) as $b |
    [$b[3]+$b[4],$b[3]+$b[5]] as $reply |
    .[0][1]|select(.=={v:1,pairs:31,order:"rotate3",limit_bp:300,work:$w[0],
        arms:["wtn.add+snapshot","program.78","program.101+99"],
        metrics:["serial_elapsed_ns","max_child_peak_rss_B"],rows:$rows,
        scope:"fresh_unsigned_separate_rss",compile_included:false,
        stdin_B:[$b[0]+$b[1],$b[2]],response_B:$reply,wire_choice:101,
        response_1000x:($reply[0]>=1000*$reply[1]),choice:$choice,promote:false,dispatch:false,retry:false}) |
    {proof:$proof[0],matrix:$matrix[0],samples:$data[0],score:.,rejected:16}' "$t/answers"
