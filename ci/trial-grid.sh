set -eu
umask 077
bin=$1
case "$bin" in /*) ;; *) bin="$PWD/$bin" ;; esac
catalog="$PWD/src/agent/context/tasks/catalog.json"
work=$(mktemp -d "${TMPDIR:-/tmp}/zyme-grid.XXXXXXXX")
trap 'rm -r "$work"' EXIT
cd "$work"
for version in 2025-03-26 2025-06-18 2025-11-25; do
    jq -r --arg version "$version" '
      def t($id;$a): {jsonrpc:"2.0",id:$id,method:"tools/call",params:{name:"zyme_trial",arguments:$a}};
      def exact:
        if .op=="feedback" then keys==["capability","op","ref","verdict"]
        elif .op=="next" then keys==["op","ref"] else keys==["op"] end;
      def grid:
        ["trial","choice","next","feedback","tally"][] as $op | [null,2][] as $ref |
        ([null]+.verdicts)[] as $v | ([null,0]+.capabilities)[] as $c |
        {op:$op,ref:$ref,verdict:$v,capability:$c}|with_entries(select(.value!=null));
      def negative:
        {}, {op:"other"}, {op:"Trial"}, {op:"trial",extra:true},
        {op:"next",ref:(null,0,-1,4294967296,"2",true,1.5)},
        {op:"feedback",ref:2,verdict:("other",1),capability:0},
        {op:"feedback",ref:2,verdict:"blocked",capability:(null,true,"0",1)};
      [grid] as $g |
      ({jsonrpc:"2.0",id:0,method:"initialize",params:{protocolVersion:$version}},
       {jsonrpc:"2.0",method:"notifications/initialized"},
       {jsonrpc:"2.0",id:1,method:"tools/list",params:{}},
       ($g[] | select(exact and .op!="feedback") | t("ok/"+.op;.)),
       ($g|map(select(exact|not))|to_entries[]|t("bad/"+(.key|tostring);.value)),
       ([negative]|to_entries[]|t("neg/"+(.key|tostring);.value)),
       (["2.0","2e0"][] as $n | t("lex/"+$n;{op:"next",ref:("raw"+$n)})),
       (["0.0","0e0"][] as $n | t("lex/"+$n;{op:"feedback",ref:2,verdict:"blocked",capability:("raw"+$n)})),
       t("after";{op:"tally"}), t("live";{op:"next",ref:2}),
       ($g|map(select(exact and .op=="feedback"))|to_entries[]|
         (.key|tostring) as $i | (7+4*.key) as $ref |
         t("choice/"+$i;{op:"choice"}),t("next/"+$i;{op:"next",ref:$ref}),
         t("ok/"+$i;.value+{ref:$ref}),t("done/"+$i;{op:"next",ref:$ref})),
       t("end";{op:"tally"}), t("stale";{op:"next",ref:4294967295}),t("last";{op:"tally"})) |
       tojson | sub("\"raw(?<n>[02][.e]0)\"";.n)' "$catalog" >in
    env -i "$bin" <in >out
    jq -ces --arg version "$version" --slurpfile req in '
      def value: .result.content[0].text|fromjson;
      def branch($s):
        if $s|has("if") then
          branch(if .op==$s.if.properties.op.const then $s.then else $s.else end)
        else $s end;
      def permits($s):
        . as $a | branch($s) as $b |
        (($s.required+($b.required//[])-keys)|length)==0 and
        (length<=($b.maxProperties//4)) and
        all(keys[]; . as $k | $a[$k] as $v | $s.properties[$k] as $p |
          if $p==null then false
          elif $p.type=="integer" then ($v|type)=="number" and ($v|floor)==$v and $p.minimum<=$v and $v<=$p.maximum
          else ($p.enum|index($v))!=null end);
      INDEX(.[];.id) as $r | .[1].result.tools[0].inputSchema as $s |
      .[1].result.tools[0]._meta as $meta |
      (.[1]|tojson|utf8bytelength) as $size |
      (.[1]|del(.result.tools[0]._meta)|tojson|utf8bytelength) as $base |
      [$req[]|select(.method=="tools/call")] as $calls |
      ($calls|group_by(.id|split("/")[0])|map({key:(.[0].id|split("/")[0]),value:length})|from_entries) as $n |
      select(.[0].result.protocolVersion==$version and (.[1].result.tools|map(.name))==["zyme_trial"] and
        $meta=={"io.github.kimjooyoon/trialFrames":[1,8192,65536]} and $size-$base==60 and
        ([$req[]|select(.method=="tools/list")]|length)==1 and
        (map(.id)==[$req[]|select(has("id"))|.id]) and ($r|length)==length and
        $s.type=="object" and $s.additionalProperties==false and $s.required==["op"] and
        $s.default=={op:"trial"} and ($s.default|permits($s)) and $r["ok/trial"].result.isError==false and
        $s.properties.op.enum==["trial","choice","next","feedback","tally"] and
        $s.properties.ref=={type:"integer",minimum:1,maximum:4294967295} and
        $n.ok==31 and $n.bad==369 and $n.neg==17 and $n.lex==4 and
        ([$calls[]|select(.id|test("^(ok|bad)/"))|.params.arguments|if has("ref") then .ref=2 else . end]|unique|length)==400 and
        all($calls[]; .id as $id | $r[$id] as $reply |
          ($id|test("^(bad|neg)/")) as $invalid |
          (.params.arguments|permits($s))==($invalid|not) and
          if $invalid or ($id|startswith("lex/")) then $reply.error.code== -32602
          elif $id=="stale" then $reply.result.isError==true and
            ($reply|value|.fault=="reference" and .next=={op:"trial"})
          else $reply.result.isError==false and ($reply|value|.ref>0) end) and
        ($r["ok/tally"]|value|.data)==($r.after|value|.data) and
        ($r.after|value|.ref)==5 and ($r.live|value|.data)==($r["ok/next"]|value|.data) and
        ($r.live|value|.data[0][0])=="feedback" and
        ($r.end|value|.data)==($r.last|value|.data) and ($r.end|value|.data[0][2:4])==[27,3]) |
      {protocol:$version,accepted:$n.ok,rejected:$n.bad,negative:$n.neg,lexical:$n.lex,session:$n.stale,
       verdict_only:($r.end|value|.data[0][3]),schema_B:($s|tojson|utf8bytelength),list_B:$size,
       live:{extra_B:($size-$base),extra_calls:0,tag:($meta|.[])}}' out >>checks
done
jq -ces 'select(length==3 and (map(del(.protocol))|unique|length)==1) | {v:1,protocols:map(.protocol),each:(.[0]|del(.protocol))}' checks
