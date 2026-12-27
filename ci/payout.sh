set -eu
umask 077
test "$#" = 1
model=proof/ledger/Payout.smt2
scratch=$(mktemp -d "${TMPDIR:-/tmp}/zyme-pay.XXXXXXXX")
trap 'rm -rf "$scratch"' EXIT
jq -cse '
  def natural: type=="number" and floor==. and .>=0 and .<=256000000000;
  select(length==1)|.[0]|
  select(.v==1 and .synthetic==true and .retry==false and .dispatch==false and
    (.views|length)==2 and (.cases|map(.[0]))==[1,2] and
    all(.views[];map(.[:2])==[[0,0],[1,1],[2,1]] and
      all(.[]; length==5 and (.[2]|length)==5 and (.[2]|all(natural)) and
        (.[3:]|all(natural and .>0)) and .[4]<.[3] and .[4]<=384)))|.views' "$1" >"$scratch/views"
cat "$model" >"$scratch/check"
jq -r '"(assert (or", (.[][] | .[0] as $k | .[2] as [$g,$fee,$net,$free,$earned] |
    "(not (and (sum-ok 2 \($g) \($fee) \($net) \($free) \($earned)) (= \($g) (* \($k) 5)) (= \($fee) (* \($k) (charge 5))) (= \($free) 0)))"),
    "))","(check-sat)"' "$scratch/views" >>"$scratch/check"
z3 -T:8 -smt2 "$scratch/check" >"$scratch/answer"
test "$(cat "$scratch/answer")" = "$(printf '%s\n' unsat unsat unsat sat sat unsat)"
jq -ce --arg proof "$(shasum -a 256 <"$model"|cut -d' ' -f1)" '
  {proof:$proof,graph:[761,762,763],scope:"observed_payouts",
   columns:["paid","unique","gross_fee_net_free_earned","source_B","summary_B"],
   views:.,authority:[],promote:false}' "$scratch/views"
