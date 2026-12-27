include "vectors";

def bytes: tojson|utf8bytelength;

def wrapped($v): [{authority:"none",dispatch:false,preview:$v}];

def display($rank;$width):
  .[23] as $c |
  [$c[2],[$c[3][0],$c[3][1],["display",""]]] as $empty |
  ($empty|.[1][2][1]=("x"*($width-($empty|bytes)))) as $row |
  [$rank,$c[1]]+$row+[wrapped([$c[3][0],"original_read_needed"])];

def text_case($rank;$width):
  .[24] as $c |
  ($width-(wrapped(["text",""])|bytes)) as $space |
  (("\u0000"*(($space/6)|floor)) + ("a"*($space%6))) as $s |
  [$rank,$c[1],$c[2],[[($s|explode),($s|length),true],"text"],wrapped(["text",$s])];

def cases:
  ensure(length==220 and map(.[0])==[range(1;221)] and
    (map(.[2])|unique|length)==220 and (.[4][4]|length)==4 and
    all(.[10:][]; .[4]==wrapped(.[4][0].preview)); "fixture coverage") |
  . + [
    (.[150]|.[0]=221|.[3][0][2][1]=3|.[4][0].preview[2][1]=12),
    display(222;4095),display(223;4094),
    text_case(224;2047),text_case(225;2039),text_case(226;2040)
  ];

def normal($i;$args):
  [52,{call:"task",args:$args,tokens:4096,remaining:allowance($i)}];

def path_to_body: [1,0,"preview",2];
def by_ref: ["body_review",[{"2":path_to_body},"auto"]];
def external: ["plan_reads",[2,[[17],[17,2]]]];

def probes($c):
  [normal(0;["run"]+$c[26][2:4]),
   normal(2;["scoped"]+by_ref+[[[0,path_to_body]]]),
   normal(4;["run"]+external)];

def oracle($c):
  ensure(.[0][1].ref==1 and (.[0]|matches(0;$c[26][4])) and
    .[1][1].ref==2 and (.[1]|matches(2;$c[24][4])) and
    .[2][1].ref==3 and (.[2]|matches(4;[[64,[2,2,13,19],[2,2,[[17],[17,2]]]]]));
    "retained task controls") |
  .[3:] | checked($c) | [.[]|select(has("data"))|.data];

def batch($c;$label;$ranks):
  {label:$label,ranks:$ranks,request:[71,[$ranks[] as $n | $c[$n-1][2:4]]]};
def denial($label;$rows): {label:$label,request:[71,$rows]};

def answer($data):
  [71,(.request[1]|unique|length),[.ranks[] as $n | $data[$n-1]]];

def edge($c;$label;$ranks;$input;$size):
  batch($c;$label;$ranks) |
  ensure((if $input then .request[1] else answer($c|map(.[4])) end|bytes)==$size and
    (if $input then answer($c|map(.[4])) else .request[1] end|bytes)<262144;
    "invalid boundary \($label)") |
  if $size>262144 then del(.ranks) else . end;

def bundles($c):
  $c[156][2:4] as $good |
  [range(512)|1+.%220] as $full |
  [5,151,4,221,5,6,222,151,223,221,4,5] as $mixed |
  [denial("retained";[$good,by_ref]),
   denial("host_scope";[by_ref+[[[0,path_to_body]]]]),
   denial("outside";[$good,external]),
   batch($c;"ordered";[range(1;221)]),
   batch($c;"mixed";$mixed),
   batch($c;"single";[5]),
   batch($c;"full";$full),
   denial("empty";[]),
   denial("overflow";([$full[] as $n|$c[$n-1][2:4]]+[$good])),
   denial("bad_last";([$full[:511][] as $n|$c[$n-1][2:4]]+[($c[150][2:4]|.[1][0][0][0]=0)])),
   denial("unknown";[$good,["missing_task",[]]]),
   denial("arguments";[[$good[0],{}]]),
   denial("row";[$good,null]),
   denial("retained_name";[[1,$c[26][3]]]),
   {label:"trailing",request:[71,[$good],true]},
   edge($c;"input_at";[range(63)|222]+[223];true;262144),
   edge($c;"input_over";[range(64)|222];true;262145),
   edge($c;"output_at";[range(127)|224]+[225];false;262144),
   edge($c;"output_over";[range(127)|224]+[226];false;262145),
   ($c[:220][] as $v |
     denial("extra";[$good,[$v[2],$v[3]+[null]]]),
     denial("missing";[[$v[2],$v[3][:-1]]])),
   batch($c;"repeat";$mixed)];

def program:
  . as $c | probes($c) as $p |
  $p[0], (bundles($c)[].request), $p[1], $p[2], frames;

def refusal:
  type=="array" and length==3 and .[0]==-1 and
  (.[1]|natural and .>0) and (.[2]|natural);

def responses:
  ensure(endswith("\n") and utf8bytelength<=1048576;"reply stream") |
  .[:-1] | split("\n") |
  map(ensure(utf8bytelength<=262144;"oversized reply") | fromjson);

def verify($c;$pin):
  . as $got | bundles($c) as $jobs | ($jobs|length) as $count |
  ensure(length==($count+3+2*($c|length));"wrong reply count") |
  ([.[0]]+.[1+$count:]|oracle($c)) as $data |
  [$jobs | to_entries[] | .key as $i | .value |
    $got[$i+1] as $result |
    if has("ranks") then
      ensure($result==answer($data);"bundle mismatch \(.label)") |
      {label,rows:(.ranks|length),unique:$result[1]}
    else
      ensure(($result|refusal);"expected rejection \(.label) at \($i)") | {label}
    end] as $checks |
  [$checks[]|select(has("rows"))] as $ok |
  ($checks|map(select(.label=="extra"))|length) as $extra |
  ($checks|map(select(.label=="missing"))|length) as $missing |
  ensure($extra==220 and $missing==220 and ($ok|length)==7 and
    ($ok|map(.unique))==[220,7,1,220,2,2,7];"bundle coverage") |
  {v:1,tasks:220,vectors:$pin,individual:($data|length),accepted:($ok|length),
   comparisons:($ok|map(.rows)|add),duplicates:($ok|map(.rows-.unique)|add),
   rejected:($count-($ok|length)),arity:{extra:$extra,missing:$missing},batches:$ok,
   max_rows:512,max_bytes:262144,authority:"none",dispatch:false,retry:false,promote:false};
