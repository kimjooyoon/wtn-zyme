set -eu
umask 077
d=$1
z=${ZYME:-target/release/wtn-zyme}
tmp=$(mktemp -d "${TMPDIR:-/tmp}/zyme-paired.XXXXXXXX")
trap 'rm -r "$tmp"' EXIT
model=proof/ledger/paired.smt2
if [ "${2-}" = test ]; then
    test "$(z3 -T:5 -smt2 "$model")" = "$(printf '%s\n' unsat sat sat)"
fi
jq -nce --slurpfile g "$d/7.json" --slurpfile r "$d/8.json" '
  select(($g|length)==1 and ($r|length)==1) |
  [62,10,$g[0],$r[0],7] |
  ., (del(.[3].paired)),
  (.[3].paired.pairs|=.[1:]),
  (.[3].paired.pairs[2][1]=1),
  (.[3].paired.pairs[30][2][0][1][0]=0),
  (.[3].paired.pairs[0][2][1][0][1]=null),
  (.[3].paired.modes[0]=0),
  (.[3].paired.witness[2][1]=""),
  (.[3].paired.dispatch=true),
  (.[3].paired.pairs|=reverse)' >"$tmp/requests"
"$z" 0 <"$tmp/requests" >"$tmp/replies"
jq -cse --arg model "$(shasum -a 256 <"$model" |cut -d' ' -f1)" --slurpfile raw "$d/8.json" '
    def stats:
      sort | [.[0],.[15],.[30],(((.[30]-.[0])*10000/.[0])|ceil)];
    def judge($p;$k):
      [$p.pairs[]|.[2][$k]] as $cost |
      [range(2) as $s | [range(2) as $m | [$cost[]|.[$s][$m]]|stats]] as [$a,$b] |
      [range(2) as $m|([$a[$m][3],$b[$m][3]]|max)<=300] as $stable |
      [range(2) as $m|$b[$m][2]<=$a[$m][0]] as $safe |
      [range(2) as $m|$b[$m][2]*100<$a[$m][0]*97] as $gain |
      ($stable+$safe|all) as $ok |
      {op:["wtn.add","wtn.snapshot"][$k],mode:$p.modes[$k],
       choice:(if $ok and ($gain|any) then $p.modes[$k] else 0 end),
       before:$a,after:$b,stable:$stable,no_loss:$safe,gains:$gain,
       median_1000x:[range(2) as $m| $a[$m][1]>=1000*$b[$m][1]],
       met_1000x:[range(2) as $m| $ok and $a[$m][0]>=1000*$b[$m][2]]};
    $raw[0].paired as $p |
    select(length==10 and all(.[1:][];.[0]==-1) and .[0][0]==62 and
      all($p.pairs[][2] | flatten[]; .>0 and .<549755813888)) |
    .[0][1] | select(.v==1 and .pairs==31 and .dispatch==false and .retry==false and
      .metrics==["elapsed_ns","peak_rss_B"] and .fields==["min","p50","max","spread_bp"] and
      .limit_bp==300 and .scope=="matched.witness.1" and .rows==[judge($p;0),judge($p;1)]) |
    .+{model:$model,rejected:9,order:"alternating_first_wtn",profile:"new_process_separate_rss",work:[1028,66]}' "$tmp/replies"
