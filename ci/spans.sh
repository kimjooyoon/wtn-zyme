set -eu
umask 077
tmp=$(mktemp -d "${TMPDIR:-/tmp}/zyme-spans.XXXXXXXX")
trap 'rm -r "$tmp"' EXIT
model=proof/ledger/spans.smt2
jq -nce '
  def row($op;$args;$key): [$op,$args,$key];
  (range(1;9) as $size | range(1;$size+1) as $part |
    range(0;$size+1) as $cut |
    (if $part==$size then [$part] else [$part,$size-$part] end) as $layout |
    row("span_torn";["fe","00"*$size,$layout,"fe"+("00"*$cut)];[$size,$part,$cut])),
  (["ff","00","6666","0d0a00"][] as $old |
   ["ff","0a","ff000a"][] as $body |
   range(4) as $n | range(3) as $ack |
    row("span_reconcile";[$old,$body,$old+($body*$n//""),[null,"committed","refused"][$ack]];[$n,$ack]))' >"$tmp/cases"
jq -ce '[52,{call:"task",args:["run",.[0],.[1]],remaining:8192,tokens:4096}]' "$tmp/cases" >"$tmp/in"
"$ZYME" 0 <"$tmp/in" >"$tmp/replies"
cat "$model" >"$tmp/proof"
jq -rse --slurpfile q "$tmp/cases" '
    select(length==($q|length) and length==384) |
    "(assert (or",
    (to_entries[] | .key as $i | .value as $v | $v[1].data[0] as $r |
    if $v[0]!=52 or $v[1].n!=1 or $r.authority!="none" or $r.dispatch!=false or $v[1].next!=null
        then error("response") else $r.preview end |
    if $q[$i][0]=="span_torn" then
        $q[$i][2] as [$size,$part,$cut] |
        if (.[1]|type)=="number" and .[2]==1+$cut-.[1] and
           (if $cut==$size then .[0]=="complete" and .[3]==null else .[0]=="torn" and .[3]==1+$cut end)
        then "(distinct (+ 1 (frontier (frontier 0 \($part) \($cut)) \($size) \($cut))) \(.[1]))"
        else error("torn") end
    else
        $q[$i][2] as [$n,$ack] | .[0] as $state |
        (["missing","already_present","ambiguous"]|index($state)) as $result |
        if .[1]==false and $result!=null then "(distinct (classify \($n) \($ack)) \($result))"
        else error("reply") end
    end),"))","(check-sat)"' "$tmp/replies" >>"$tmp/proof"
test "$(z3 -T:5 -smt2 "$tmp/proof")" = "$(printf '%s\n' unsat unsat unsat sat sat sat unsat)"
jq -nc --arg model "$(shasum -a 256 <"$model"|cut -d' ' -f1)" '
 {v:1,model:$model,scope:"octets.prefix+reply",cuts:240,replies:144,
  safety:3,mutants:3,refinement:"unsat",retry:false,dispatch:false,promote:false}'
