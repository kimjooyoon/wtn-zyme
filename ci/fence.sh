set -eu
umask 077
test "$#" = 1
model=proof/ledger/Fence.smt2
d=$(mktemp -d "${TMPDIR:-/tmp}/zyme-fence.XXXXXXXX")
trap 'rm -r "$d"' EXIT
jq -cse '
    def bit: .==0 or .==1;
    def nat: type=="number" and .>=0 and floor==. and .<=65536;
    select(length==1) | .[0] |
    select(.synthetic==true and .dispatch==false and .retry==false and .v==1 and
      (.cases|map(.[0]))==[1,2] and (.fences|length)==2 and
      all(.fences[]; length==3 and all(.[];
        length==4 and (.[0]|nat and .>0) and
        (.[1]|length==4 and all(.[];length==2 and (.[0]|nat) and (.[1]|nat)) and map(.[1])==[0,1,1,2]) and
        (.[2]|length==4 and all(.[];bit)) and
        .[0] as $n | (.[3]|length==4 and all(.[]; length==4 and all(.[];length==2 and (.[0]|bit)) and
          map(.[1])==[null,[0,($n-1)],[1,$n],[1,0]]))))) | .fences' "$1" >"$d/views"
cat "$model" >"$d/check"
jq -r '
  "(assert (or",
  (.[] as $version | range(3) as $p | $version[$p] as $v |
   range(4) as $i | [0,1,1,2][$i] as $prior |
   "(distinct (observe \($p) \($i)) \($v[1][$i][0]))",
   "(distinct (keep \($p) \($prior)) \($v[2][$i]))",
   $v[0] as $n | [[-1,-1],[($n-1),-1],[-1,$n],[$n,0]][$i] as [$a,$b] |
   ($v[3][] | .[$i] | "(distinct (permits \($a) \($b)) \(.[0]))", "(distinct (first \($a) \($b)) \(.[1][1]//-1))")),
  "))","(check-sat)"' "$d/views" >>"$d/check"
z3 -T:5 -smt2 "$d/check" >"$d/answer"
test "$(cat "$d/answer")" = "$(printf '%s\n' unsat sat sat sat unsat)"
jq -ce --arg proof "$(shasum -a 256 <"$model"|cut -d' ' -f1)" '
   {proof:$proof,graph:[768,769,770],scope:"checked_receipt_and_two_replays",
    diagnostics:([.[][][1][]]|length),confirmations:([.[][][2][]]|length),
    reads:([.[][][3][][]|select(.[0]==1)]|length),held:([.[][][3][][]|select(.[0]==0)]|length),
    retry:false,authority:[],promote:false}' "$d/views"
