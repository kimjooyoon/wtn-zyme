set -eu
umask 077
bin=$1
work=$(mktemp -d "${TMPDIR:-/tmp}/zyme-trial.XXXXXXXX")
trap 'rm -r "$work"' EXIT
case "$bin" in /*) ;; *) bin="$PWD/$bin" ;; esac
cd "$work"
jq -nc '
  def call($name;$args):{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":$name,"arguments":$args}};
  def t($args):call("zyme_trial";$args);
  {"jsonrpc":"2.0","id":0,"method":"initialize","params":{"protocolVersion":"2025-11-25"}},
  {"jsonrpc":"2.0","method":"notifications/initialized"},
  {"jsonrpc":"2.0","id":1,"method":"tools/list","params":{}},
  t({op:"trial"}),
  (["blocked","partial","useful"][] as $v | [0,43,55,56,516,517,519,525,527][] as $k |
    (["blocked","partial","useful"]|index($v)) as $a |
    ([0,43,55,56,516,517,519,525,527]|index($k)) as $b |
    (2+4*(9*$a+$b)) as $id |
    t({op:"choice"}),t({op:"next",ref:$id}),t({op:"feedback",ref:$id,verdict:$v,capability:$k}),t({op:"next",ref:$id})),
  t({op:"tally"}),
  call("zyme";{call:"ledger"}),t({op:"claim_issue"}),t({op:"daemon"}),t({op:"choice",args:["path"]}),
  t({op:"feedback",ref:106,verdict:"useful",capability:null}),t({op:"feedback",ref:106,verdict:"useful",capability:"0"}),
  t({op:"feedback",ref:106,verdict:"useful",capability:false}),t({op:"feedback",ref:106,verdict:"useful"}),
  t({op:"feedback",ref:106,verdict:"useful",capability:0}),t({op:"tally"}),
  t({op:"next",ref:106}),t({op:"next",ref:4294967295}),t({op:"trial"}),t({op:"tally"})' >in
env -i "$bin" <in >out
if [ "${2-}" = isolated ]; then
    env -i /usr/bin/sandbox-exec -p '(version 1)(allow default)(deny network*)(deny file-write*)(deny process-fork)' "$bin" <in >restricted
    cmp out restricted
    rm restricted
fi
test "$(find . -mindepth 1 | wc -l)" -eq 2
jq -ces '
  def value: .result.content[0].text|fromjson;
  . as $r | ($r[1].result.tools[0].inputSchema.properties) as $schema |
  (.[4]|value|.data[0][3]) as $menu |
  select(length==126 and (.[1].result.tools|map(.name))==["zyme_trial"] and
    $schema.capability.enum==([0]+($menu|map(.[0]))) and
    $schema.verdict.enum==["blocked","partial","useful"] and
    ($menu|length)==8 and ($menu|map(.[1])|unique|length)==8 and
    ($menu|index([[519,"task_graph"]]))!=null and
    (.[2]|value|.data|map(.[0]))==["scope","lookup","lookup","claim","entry","routes"] and
    (.[2]|value|.data[-2][1])=={op:"choice"} and
    (.[2]|value|.data[-1][1]|map(.[0]))==[520,521,522,523] and
    ([.[2]|value|.data[]|select(.[0]=="lookup" and .[1]=="GET" and .[-1]=="network_off")]|length)==2 and
    all(range(27); . as $i | (3+4*$i) as $n |
      [0,43,55,56,516,517,519,525,527][$i%9] as $cap |
      ($r[$n]|value|.data[0][0])=="verified" and
      ($r[$n+1]|value|.data[0])==["feedback",$n-1,$schema.verdict.enum,$menu,[0,"none",2]] and
      ($r[$n+2]|value|.data[0])==[(if $cap==0 then 2 else 1 end),"choice",["blocked","partial","useful"][($i/9|floor)],$cap] and
      ($r[$n+3]|value|.data[0])==(if $cap==0 then ["done",$n-1] else ["done",$n-1,$menu[($i%9)-1]] end)) and
    all(.[112:120][];has("error")) and .[120].result.isError==true and
    (.[120]|value|.next)=={op:"next",ref:106} and
    (.[122]|value|.data[0])==["done",106,[527,"resume_read"]] and
    .[123].result.isError==true and (.[123]|value|.next)=={op:"trial"} and
    (.[124]|value|.data)==(.[2]|value|.data) and
    (.[111]|value|.data)==(.[121]|value|.data) and
    (.[111]|value|.data)==(.[125]|value|.data)) |
    .[125]|value|.data[0]|select(.[2:4]==[27,3] and .[5]==[3,3,3,3,3,3,3,3])' out
