set -eu
umask 077
d=$1
z=${ZYME:-target/debug/wtn-zyme}
tmp=$(mktemp -d "${TMPDIR:-/tmp}/zyme-checkpoint.XXXXXXXX")
trap 'rm -r "$tmp"' EXIT
ZYME="$z" sh ci/resume.sh >"$tmp/resume"
for name in octets recheck usage; do
    model="proof/ledger/$name.smt2"
    test "$(z3 -T:8 -smt2 "$model")" = unsat
    shasum -a 256 "$model" | awk '{ print $1, $2 }'
done >"$tmp/models"
shasum -a 256 proof/ledger/crash.smt2 proof/ledger/spans.smt2 proof/ledger/race.smt2 | awk '{ print $1, $2 }' >>"$tmp/models"
jq -L ci -ce --slurpfile graph "$d/62.json" --slurpfile gate "$d/gate.json" '
  include "batch";
  . as $plan | $graph[0] as $g | checkpoint_ids($plan;$gate[0]) as $ids | ($ids|length) as $n |
  select(.graph==$gate[0].graph and $gate[0].qualified and $gate[0].batch!=null) |
  ([$g.edges[]|select(.[1]=="task_name" or .[1]=="requires" or .[1]=="checked_by" or .[1]=="excludes")]
    |group_by(.[0])|map({key:.[0][0],value:.})|from_entries) as $links |
  (.backlog|map({key:.id,value:.after})|from_entries) as $prev |
  [$ids[] as $id | $links[$id] as $links |
    [$links[] | select(.[1]=="task_name") | .[2][5:]] as $names |
    [$links[] | select(.[1]=="checked_by") | .[2] as $path | select(($path|startswith("wtn-zyme/tests/")) and $g.files[$path]!=null) | $path] as $tests |
    select(($names|length)==1 and ($tests|length)>0 and
      ($plan.current|index($id))!=null and
      any($links[]; .[1:] == ["excludes","wtn-zyme#implicit_write"]) and
      any($links[]; .[1:] == ["requires","wtn-zyme#host_authority"]) and
      ($prev[$id]==null or any($links[]; .[1:] == ["requires",$prev[$id]]))) |
      [$id,$names[0],$tests]] |
  select(length==$n and (map(.[1])|unique|length)==$n)' "$d/plan.json" >"$tmp/tasks"
jq -c '
  def req($call;$op;$key): [52,{call:$call,args:[$op,$key],remaining:1024,tokens:768}];
  .[] | req("find";"show";.[0]),req("task";"needs";.[1])' "$tmp/tasks" |
  "$z" 0 | jq -cse --slurpfile map "$tmp/tasks" --slurpfile resume "$tmp/resume" --slurpfile g "$d/gate.json" --rawfile models "$tmp/models" '
  $map[0] as $tasks | . as $rows |
  select(length==2*($tasks|length) and all(.[]; .[0]==52 and .[1].n>0 and .[1].next==null and .[1].fault==null)) |
  [range($tasks|length) as $i | $tasks[$i] as [$id,$name,$tests] |
     $rows[$i*2][1].data as $find | $rows[$i*2+1][1].data as $needs | $find[1] as $spec |
     select(("wtn-zyme#"+$find[0][1])==$id and $spec.authority=="none" and $spec.dispatch==false and
       $spec.retry==false and $spec.call=="task" and $spec.args[:2]==["run",$name] and
       $needs[0][3]=="pure" and ($needs[1:]|map(.[2]))==$spec.args[2]) |
     [$id,$name,$needs[0][1],$tests]] |
  select(length==($tasks|length)) |
  {v:3,source:($g[0]|{graph,plan,run,attempt}),step:$g[0].next,linked:length,
   batch:$g[0].batch,checks:([.[][3][]]|unique),
   tasks:.,restart:$resume[0],models:($models|split("\n")|map(select(length>0)|split(" ")|reverse)),
   promote:false,authority:[]}' >"$tmp/checkpoint.json"
for name in 62 plan gate; do cp "$d/$name.json" "$tmp/"; done
shift
ZYME="$z" sh ci/bulk.sh "$tmp" "$d" "$@"
