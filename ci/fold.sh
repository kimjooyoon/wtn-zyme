set -eu
d=$1
z=${ZYME:-target/release/wtn-zyme}
tmp=$(mktemp -d)
trap 'rm -r "$tmp"' EXIT
key=${3-fold}
printf 'null\n' >"$tmp/proof"
case "$key/$2" in
    fold/test)
        MATRIX_FOLD=1 BRIDGE=${BRIDGE:-bridge/target/release/wtn-zyme-bridge} sh ci/read-matrix.sh >"$tmp/matrix"
        test "$(z3 -T:5 -smt2 proof/ledger/fold.smt2)" = "$(printf '%s\n' unsat unsat sat sat sat)"
        ;;
    cycle/test)
        sh ci/cycle-proof.sh >"$tmp/proof"
        ZYME="$z" BRIDGE=${BRIDGE:-bridge/target/release/wtn-zyme-bridge} sh ci/cycle-check.sh >"$tmp/matrix"
        ;;
    fold/replay|cycle/replay)
        jq -ce '.matrix' "$d/$key.json" >"$tmp/matrix"
        if [ "$key" = cycle ]; then jq -ce '.proof' "$d/$key.json" >"$tmp/proof"; fi
        ;;
    *) exit 2 ;;
esac
jq -nce --arg k "$key" --slurpfile spec src/checks/graph.json --slurpfile g "$d/7.json" --slurpfile r "$d/8.json" '
    select(($g|length)==1 and ($r|length)==1) |
    [62,10,$g[0],$r[0],$spec[0][$k].wire[4]] |
    .,del(.[3][$k]), (.[3][$k]|=reverse), (.[3][$k][0][0][1]+=1),
    (.[3][$k][0][0][2]=1), (.[3][$k][1][0][3][3][1]="stale"),
    (.[3][$k][0][1]|=reverse), (.[3][$k][0][1][0][1]=1),
    (.[3][$k][0][1][1][2][1][0]=0), (.[3][$k][1][1][0][2][0][1]=(pow(2;39))),
    del(.[3][$k][1][1][30]), del(.[3][$k][0][1][30][2][0])' >"$tmp/req"
"$z" 0 <"$tmp/req" >"$tmp/res"
jq -cse --slurpfile spec src/checks/graph.json --slurpfile raw "$d/8.json" --slurpfile matrix "$tmp/matrix" \
    --slurpfile proof "$tmp/proof" --arg k "$key" --arg model "$(shasum -a 256 <"proof/ledger/$key.smt2"|cut -d' ' -f1)" '
    $spec[0][$k] as $s | $s.arms[2] as $mode |
    def stats: sort|[.[0],.[15],.[30],(((.[30]-.[0])*10000/.[0])|ceil)];
    def compare($case;$peer):
      [($peer,2) as $s|[range(2) as $m|[$case[1][]|.[2][$s][$m]]|stats]] as [$a,$b]|
      [range(2) as $i| ([$a[$i][3],$b[$i][3]]|max)<=300] as $stable |
      [range(2) as $i| $b[$i][2]<=$a[$i][0]] as $safe |
      [range(2) as $i| $b[$i][2]*100<$a[$i][0]*97] as $gain |
      ($stable+$safe|all) as $ok |
      {op:["wtn.snapshot","bridge.\($s.arms[1])"][$peer],mode:$mode,choice:(if $ok and ($gain|any) then $mode else 0 end),
       before:$a,after:$b,stable:$stable,no_loss:$safe,gains:$gain,
       median_1000x:[range(2) as $i| $a[$i][1]>=1000*$b[$i][1]],
       met_1000x:[range(2) as $i| $ok and $a[$i][0]>=1000*$b[$i][2]]};
    $raw[0][$k] as $raw |
    select($proof==[$s.proof] and ($k=="fold" or $s.proof.model==$model)) |
    select(length==12 and .[0][0]==62 and all(.[1:][];.[0]==-1) and $matrix==[$s.controls] and
      ($raw|map(.[0]))==$s.profiles and all($raw[]; (.[1]|length)==31 and
        all(.[1]|to_entries[]; .value[0]==.key and .value[1]==(.key%3) and (.value[2]|length)==3 and
          all(.value[2][];length==2 and all(.[];type=="number" and .>0 and .<549755813888 and floor==.))))) |
    [$raw[] as $r | {subject:$r[0],rows:[compare($r;0),compare($r;1)]}] as $p |
    (if all($p[].rows[]; (.no_loss+.stable|all)) and all($p[0].rows[];.choice==$mode) then $mode else 0 end) as $winner |
    .[0][1] | select(.=={v:1,profiles:$p,choice:$winner,dispatch:false,retry:false,
        arms:$s.arms,pairs:31,limit_bp:300,order:"rotate3"}) |
    .+{model:$model,matrix:$matrix[0],rejected:11}+
        (if $k=="cycle" then {proof:$proof[0]} else {} end)' "$tmp/res"
