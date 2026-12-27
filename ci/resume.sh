set -eu
umask 077
z=${ZYME:-target/debug/wtn-zyme}
d=$(mktemp -d "${TMPDIR:-/tmp}/zyme-resume.XXXXXXXX")
trap 'rm -r "$d"' EXIT
jq -cn '
  def req($op;$args):[52,{"call":"task","args":["run",$op,$args],"remaining":512,"tokens":256}];
  def bit($i;$n): ($i/$n|floor%2==1);
  ["test",4,[["read",[]],["effect",[0]],["read",[1]],["pure",[]],["pure",[2,0]]]] as $graph |
  [[0,"verified"],[1,"issued"],[1,"committed"],[1,"verified"],[2,"verified"],[4,"verified"]] as $events |
  ["a"*64,"b"*64,"c"*64,"d"*64,9] as $stamp |
  (range(7) as $i | req("resume_cut";[$graph,$events[:$i]])),
  (range(32) as $i | req("resume_reads";[$stamp,
    ($stamp|.[2]=(if bit($i;1) then .[2] else "f"*64 end)|.[4]=(if bit($i;16) then 8 else 9 end)),
    (if bit($i;2) then [["read",7]] else [] end),
    (if bit($i;4) then [[(if bit($i;8) then "read" else "write" end),7]] else [] end)]))' |
  "$z" 0 | jq -cse '
    select(length==39 and all(.[];.[0]==52 and .[1].n==1 and .[1].next==null and
        .[1].data[0].authority=="none" and .[1].data[0].dispatch==false)) |
    map(.[1].data[0].preview) |
    select((.[:7]|map(.[1]))==[0,1,1,1,2,4,4] and all(.[7:][];.[1]==[] or .[1]==[7])) |
    {cuts:[.[:7][] | .[0] as $s | ["next","hold","verify","done"]|index($s)],
    reads:[.[7:][]|.[1]==[7]]} | select(all(.cuts[];type=="number"))' >"$d/results"
model=proof/ledger/resume.smt2
cat "$model" >"$d/cases"
jq -r '
  def bit($i;$n): ($i/$n|floor%2==1);
  "(assert (or",
  (range(7) as $i | [0,0,1,2,0,0,3][$i] as $s |
    "(distinct (action \($i>=1 and $i<=3) \($s) true) \(.cuts[$i]))"),
  (range(32) as $i |
    "(distinct (restore \(bit($i;1)) \(bit($i;2)) \(bit($i;4)) \(bit($i;8)) 9 \(if bit($i;16) then 8 else 9 end)) \(.reads[$i]))"),
  "))","(check-sat)"' "$d/results" >>"$d/cases"
test "$(z3 -T:5 -smt2 "$d/cases")" = "$(printf '%s\n' unsat unsat)"
jq -ce --arg key "$(shasum -a 256 <"$model"|cut -d' ' -f1)" '
  {model:$key,ops:[860,863],cuts,scopes:(.reads|length),retained:([.reads[]|select(.)]|length),dispatch:false,promote:false}' "$d/results"
