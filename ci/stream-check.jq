include "bundle-check";

def require($ok;$why): if $ok then . else error($why) end;
def packet($name;$text;$expected): {name:$name,text:$text,want:$expected};
def batch_line: "[71,["+join(",")+"]]";
def saved: ((["save_review",[null,0]]|tojson)[:-3])+.+"]]";
def group($values): [$values[]|saved]|batch_line;
def copies($name;$values;$n):
  packet($name;group($values);[71,$n,[$values[]|[null]]]);

def scope: ["reader_scope",[[1,2,3,4]]];
def scope_data: wrapped(3);
def session($req;$body): packet("session";([52,$req]|tojson);[52,$body]);
def read($id): session({get:$id,tokens:4096};{ref:$id,n:1,data:scope_data});
def run_scope($id):
  session({call:"task",args:(["run"]+scope),tokens:4096};{ref:$id,n:1,data:scope_data});

def fields:
  "{"+(map((.[0]|tojson)+":"+(.[1]|tojson))|join(","))+"}";

def identity:
  (scope|tojson) as $s |
  ($s|split("reader_scope")|join("reader\\u005fscope")) as $escaped |
  ("]], [\"\\/\n\r\t\u0000\u20ac\ud83d\ude80"|tojson) as $text |
  ($text|split("/")|join("\\/")|split("\u20ac\ud83d\ude80")|join("\\u20ac\\ud83d\\ude80")) as $unicode |
  ([["a",1],["z",{"v":[2,3]}]]) as $keys |
  packet("space";"[71,[ \t"+$escaped+"\r, "+$s+" \t]]\r";[71,1,[scope_data,scope_data]]),
  packet("between";"[71, [ "+$s+" ]] ";[71,1,[scope_data]]),
  copies("escaped";[$text,$unicode,"null",$text];2),
  copies("order";[($keys|fields),($keys|reverse|fields)];1),
  copies("last_key";[(($keys+[["a",2]])|fields),([["a",2],$keys[1]]|fields)];1),
  copies("zero";["-0","0","-0.0","0.0","0e0","-0E+1","0"];3),
  copies("exponent";["1","1.0","1e0","1.00E+00","1"];2),
  (["q_flight",[[[1,1,0,1,0]]]]|tojson) as $zero |
  packet("typed_zero";([$zero,$zero]|batch_line);[71,1,[wrapped([[1,1]]),wrapped([[1,1]])]]),
  packet("typed_negative";([$zero,($zero|sub(",0,";",-0,"))]|batch_line);[-1,27,1]);

def invalid_stream:
  (scope|tojson) as $s |
  ([$s,$s]|batch_line) as $ok |
  (["[71,[","[71,["+ $s+",", $ok[:-1],$ok+"x",$ok+$ok,
    "[71,["+ $s+",]]","[71,[,"+$s+"]]","[71,["+ $s+" "+$s+"]]",
    group(["01"]),group(["1e9999"]),group(["\"\\x41\""]),group(["\"\\ud800\""]),
    group(["\"\\udc00\""]),group(["\"a\u0001b\""]),group(["\"unterminated"]),
    "[71,[null,"+$s+",}]",("[71,[null,"+$s+"]] trailing")][] |
    packet("parse";.;[-1,13,0])),
  packet("extra_arg";$ok[:-1]+",true]";[-1,12,0]),
  packet("reference";([$s,$s,("{\"2\":0,\"\\u0032\":[1,0]}"|saved)]|batch_line);[-1,36,2]),
  packet("earliest";([$s,"null",(["missing",[]]|tojson)]|batch_line);[-1,27,1]),
  packet("unknown";([$s,$s,$s,(["missing",[]]|tojson)]|batch_line);[-1,36,3]),
  packet("empty";([]|batch_line);[-1,4,1]);

def nested($depth): ("["*$depth)+"0"+("]"*$depth);
def limits($c):
  ("null"|saved) as $short |
  ([range(513)|$short]|batch_line) as $over |
  copies("depth_at";[nested(123)];1),
  packet("depth_over";group([nested(124)]);[-1,13,0]),
  packet("object_depth";group([("{\"k\":"*124)+"0"+("}"*124)]);[-1,13,0]),
  packet("rows_at";([range(512)|$short]|batch_line);[71,1,[range(512)|[null]]]),
  packet("rows_over";$over;[-1,4,1]),
  packet("syntax_before_count";$over+"x";[-1,13,0]),
  packet("arity_before_count";$over[:-1]+",false]";[-1,12,0]),
  packet("count_before_shape";($over|sub("save_review";"missing"));[-1,4,1]),
  packet("final";(([range(511)|$short]+["null"])|batch_line);[-1,27,511]),
  (edge($c;"input_at";[range(63)|222]+[223];true;262144) |
    packet(.label;(.request|tojson|split("body_compare")|join("body\\u005fcompare"));answer($c|map(.[4])))),
  (edge($c;"input_over";[range(64)|222];true;262145) |
    packet(.label;(.request|tojson);[-1,4,63])),
  (edge($c;"output_at";[range(127)|224]+[225];false;262144) |
    packet(.label;(.request|tojson);answer($c|map(.[4])))),
  (edge($c;"output_over";[range(127)|224]+[226];false;262145) |
    packet(.label;(.request|tojson);[-1,4,127]));

def packets:
  cases as $c |
  (. + reverse) as $both |
  run_scope(1),
  packet("vectors";([71,($both|map(.[2:4]))]|tojson);[71,220,($both|map(.[4]))]),
  identity,
  read(1),
  invalid_stream,
  session({get:2,tokens:4096};{at:0,fault:"reference"}),
  limits($c),
  read(1),run_scope(2),
  session({call:"task",args:["recent"],tokens:4096};
    {ref:3,n:2,data:[[2,"task",1,1,[1]],[1,"task",1,0,[]]]}),
  packet("recovery";([71,[scope,scope]]|tojson);[71,1,[scope_data,scope_data]]);

def suite:
  [packets] |
  require(length<=64 and all(.[];
    (.text|contains("\n")|not) and
    (if .name=="session" then .text|startswith("[52,")
     elif .name=="between" then .text|startswith("[71, [")
     else .text|startswith("[71,[") end));"invalid stream fixture") |
  .[];

def wire($pad):
  (if $pad and .name!="session" then " " else "" end)+.text+
  (if .name=="recovery" then "" else "\n" end);

def result($spec;$alone):
  (.[:-1]|split("\n")) as $raw |
  responses as $got |
  require(($got|length)==($spec|length);"reply count") |
  [$spec|to_entries[]|select(.value.name=="session")|$raw[.key]] as $controls |
  require(($controls|length)==6 and (($controls|join("\n"))+"\n")==$alone;"session state changed") |
  [$spec|to_entries[]|.key as $i|.value as $p|
    ($got[$i] | if $p.name=="session" then del(.[1].left) else . end) |
    require(.==$p.want;"unexpected reply \($i+1) \($p.name)")|.[0]] as $ops |
  ($spec|map(select(.text|startswith("[71,[")))|length) as $fast |
  ($ops|map(select(.==71))|length) as $accepted |
  ($ops|map(select(.== -1))|length) as $rejected |
  require($fast+7==($got|length) and $accepted+$rejected==$fast+1 and $rejected>0;
    "stream coverage") |
  {v:1,tasks:220,frames:($got|length),prefix:$fast,accepted:$accepted,rejected:$rejected,
   interleaved:($controls|length),dispatch:false,retry:false,promote:false};
