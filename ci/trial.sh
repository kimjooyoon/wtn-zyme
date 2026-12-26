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
    (2+3*(9*$a+$b)) as $id |
    t({op:"choice"}),t({op:"feedback",ref:$id,verdict:$v,capability:$k}),t({op:"next",ref:$id})),
  t({op:"tally"}),
  call("zyme";{call:"ledger"}),t({op:"claim_issue"}),t({op:"daemon"}),t({op:"choice",args:["path"]}),
  t({op:"feedback",ref:80,verdict:"useful",capability:null}),t({op:"feedback",ref:80,verdict:"useful",capability:"0"}),
  t({op:"feedback",ref:80,verdict:"useful",capability:false}),t({op:"feedback",ref:80,verdict:"useful"}),
  t({op:"feedback",ref:80,verdict:"useful",capability:0}),t({op:"tally"})' >in
env -i "$bin" <in >out
test "$(find . -mindepth 1 | wc -l)" -eq 2
jq -ces '
  def value: .result.content[0].text|fromjson;
  . as $r | select(length==95 and (.[1].result.tools|map(.name))==["zyme_trial"] and
    ([.[2]|value|.data[]|select(.[0]=="lookup" and .[1]=="GET" and .[-1]=="network_off")]|length)==2 and
    all(range(27); . as $i | (3+3*$i) as $n |
      [0,43,55,56,516,517,519,525,527][$i%9] as $cap |
      ($r[$n]|value|.data[0][0])=="verified" and
      ($r[$n+1]|value|.data[0])==[(if $cap==0 then 2 else 1 end),"choice",["blocked","partial","useful"][($i/9|floor)],$cap] and
      ($r[$n+2]|value|.data[0])==(if $cap==0 then ["done",$n-1] else {call:"find",args:["show",$cap]} end)) and
    all(.[85:93][];has("error")) and .[93].result.isError==true and
    (.[84]|value|.data)==(.[94]|value|.data)) |
    .[94]|value|.data[0]|select(.[2:4]==[27,3] and .[5]==[3,3,3,3,3,3,3,3])' out
