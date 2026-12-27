set -eu
umask 077
test "$#" = 1
model=proof/ledger/Visibility.smt2
d=$(mktemp -d "${TMPDIR:-/tmp}/zyme-visibility.XXXXXXXX")
trap 'rm -r "$d"' EXIT
jq -cse '
    select(length==1) | .[0] |
    select(.v==1 and .synthetic==true and .retry==false and .dispatch==false) |
    .visibility | select(type=="object" and keys==["pages","trace"] and
      (.trace|type=="string" and length==160 and test("^[01]+$")) and
      (.pages|type=="array" and map(.[:2])==[range(5) as $a | [$a,false],[$a,true]]) and
      all(.pages[];type=="array" and length==3 and (.[2]|type=="array" and length==3 and all(.[];
        type=="array" and length==3 and all(.[];.==null or .==0 or .==1 or .==2)))))' "$1" >"$d/views"
cat "$model" >"$d/check"
jq -r '
  def bit($i;$m): ($i/$m|floor%2==1);
  "(assert (or",
  (.pages[] | . as [$a,$p,$s] | range(3) as $i | range(3) as $k |
    "(distinct (slot \($a) \($p) \($i==0) \($k)) \($s[$i][$k]//"(- 1)"))"),
  (.trace | range(160) as $n | ($n%32) as $b |
    "(distinct (trial \($n/32|floor) \(bit($b;1)) \(bit($b;2)) \(bit($b;4)|not) \(bit($b;16)) \(bit($b;8))) \(.[$n:$n+1]=="1"))"),
  "))","(check-sat)"' "$d/views" >>"$d/check"
z3 -T:8 -smt2 "$d/check" >"$d/result"
test "$(cat "$d/result")" = "$(printf '%s\n' unsat sat sat unsat)"
jq -ce --arg proof "$(shasum -a 256 <"$model"|cut -d' ' -f1)" '
    {proof:$proof,graph:[range(780;790)],scope:"retained_text_visibility",pages:(.pages|length*3),
    slots:(.pages|length*9),decisions:(.trace|length),reads:(.trace|gsub("0";"")|length),
    writes:0,dispatch:false,authority:[],promote:false}' "$d/views"
