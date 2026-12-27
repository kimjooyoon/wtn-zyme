set -eu
umask 077
test "$#" = 2
input=$1
wtn=$2
model=proof/ledger/Recovery.smt2
scratch=$(mktemp -d "${TMPDIR:-/tmp}/zyme-recovery.XXXXXXXX")
trap 'rm -rf "$scratch"' EXIT
jq -cse --arg wtn "$wtn" '
    def digest: type=="string" and test("^[0-9a-f]{64}$") and length==64;
    select(length==1) | .[0] |
    select(.v==1 and .wtn==$wtn and (.wtn|digest) and .synthetic==true and
      .dispatch==false and .retry==false and (.cases|map(.[0]))==[1,2] and
      all(.cases[]; length==4 and (.[1]|digest) and .[2]==79 and
        (.[3]|map(.[:2]))==[["not_paid",0],["not_paid",1],["paid",2]] and
        all(.[3][]; length==4 and all(.[2:][];digest)) and
        (.[3]|map(.[2])|unique|length)==3 and (.[3]|map(.[3])|unique|length)==3) and
      (.cases|map(.[1])|unique|length)==2 and
      .decisions.shape==[4,5,5,6,3] and (.decisions.trace|type=="string" and length==1800 and test("^[012]+$"))) |
    .decisions.trace' "$input" >"$scratch/codes"
cat "$model" >"$scratch/check"
jq -r '
    "(assert (or",
    (range(0;length) as $i |
        [($i/450|floor),($i/90|floor%5),($i/18|floor%5),($i/3|floor%6),($i%3)] as $k |
        "(not (= (select-read \($k|join(" "))) \(.[$i:$i+1])))"),
    "))","(check-sat)"' "$scratch/codes" >>"$scratch/check"
z3 -T:8 -smt2 "$scratch/check" >"$scratch/reply"
test "$(cat "$scratch/reply")" = "$(printf '%s\n' unsat sat sat sat unsat)"
jq -ce --arg proof "$(shasum -a 256 <"$model"|cut -d' ' -f1)" '
    {v,wtn,proof:$proof,graph:[750,751,752,753],cases,synthetic,dispatch,retry,
    scope:"read_selection",shape:.decisions.shape,
    counts:(.decisions.trace|explode|group_by(.)|map(length)),
    route:["hold","receipts","earnings"]}' "$input"
