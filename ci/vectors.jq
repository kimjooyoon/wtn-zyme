def ensure($ok; $reason): if $ok then . else error($reason) end;

def single: ensure(length==1; "expected one source object") | .[0];

def natural: type=="number" and .>=0 and .==floor;

def origin($plan; $graph; $gate; $gh; $ph):
  .source as $s |
  ensure(.promote==false and .authority==[] and $graph.ok==true and $gate.qualified==true and
    $s.graph==$gh and $gate.graph==$gh and $plan.graph==$gh and $gate.plan==$ph and
    ($s|keys)==["attempt","graph","plan","run"] and ($s.plan|test("^[a-f0-9]{64}$")) and
    ($s.run|natural) and ($s.attempt|natural and .>0) and
    ($s==($gate|{graph,plan,run,attempt}) or ($gate.run==0 and $s.run>0));
    "inconsistent vector source") | $s;

def bound($plan; $graph):
  ensure(length==110 and map(.[0])==[range(1;111)] and
    all(.[]; type=="array" and length==5 and
      (.[1]|test("^wtn-zyme#[a-z0-9_]+[.][a-z0-9_]+$")) and
      (.[2]|test("^[a-z][a-z0-9_]{0,15}$")) and
      (.[3]|type=="array" and length>0 and length<=10) and
      (.[4]|type=="array" and length>0) and
      (.[0]<=10 or (.[4]|length==1 and (.[0]|keys)==["authority","dispatch","preview"] and
        .[0].authority=="none" and .[0].dispatch==false)));
    "invalid ranked vectors") |
  map(.[1]) as $ids | map("task/"+.[2]) as $tasks |
  ensure(($ids|unique|length)==110 and ($tasks|unique|length)==110 and
    $ids==$plan.sequence[:110] and ($ids-$plan.current)==[] and
    (($ids+$tasks)-$graph.nodes)==[]; "unbound vector ranks") |
  map([.[1],"task_name","task/"+.[2]]) as $expected |
  [$graph.edges[] | select(.[1]=="task_name") | . as [$id,$relation,$task] |
    select(($ids|index($id))!=null or ($tasks|index($task))!=null)] as $actual |
  ensure(($actual|sort)==($expected|sort); "ambiguous or missing task mapping");

def allowance($i): 8192+4096*$i;

def frames:
  .[] as [$rank,$id,$name,$args] |
  range(2) as $bad |
  [52,{call:"task",args:["run",$name,($args+(if $bad==1 then [null] else [] end))],
       tokens:4096,remaining:allowance(2*($rank-1)+$bad)}];

def matches($i; $expected):
  type=="array" and length==2 and .[0]==52 and
  (.[1] | type=="object" and
    (.left|natural and .>=allowance($i)-4096 and .<allowance($i)) and
    (if $i%2==0 then
       (.ref|natural and .>0) and (del(.ref,.left)=={n:($expected|length),data:$expected})
     else
       del(.left)=={at:0,fault:"shape",next:{q:"task"}}
     end));

def checked($cases):
  ensure(length==220 and ($cases|length)==110; "wrong frame count") |
  [to_entries[] | .key as $i | $cases[$i/2|floor] as $case |
    .value | ensure(matches($i; $case[4]); "unexpected vector reply \($i+1) for \($case[2])") |
    .[1] | del(.left,.ref)];

def rejects($cases): try (checked($cases) | false) catch true;

def regression($cases):
  checked($cases) as $result |
  ensure((.[0][1].data[0]=null | rejects($cases)) and
    (.[1][1].fault="other" | rejects($cases)) and
    (.[1]=.[3] | rejects($cases)) and
    (.[2:] | rejects($cases)) and
    (. + .[:1] | rejects($cases)); "vector negative control failed") |
  $result;
