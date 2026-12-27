def insist($ok): if $ok then . else error("crash refinement rejected \(.)") end;
def operation($id):
  ["crash_prefix","crash_gap","crash_reply","crash_frontier","crash_group",
   "crash_checkpoint","crash_suffix","crash_rebuild","crash_diff","crash_open"][$id-880];
def request:
  . as [$id,$k,$argv] |
  [52,{call:"task",args:["run",operation($id),$argv],tokens:1024,remaining:4096}];
def collect($cases):
  insist(length==($cases|length) and length>0) | . as $replies |
  range($cases|length) as $i | $cases[$i] as [$id,$k] |
  $replies[$i] | insist(type=="array" and .[0]==52) | .[1] |
  if $id==887 and .fault=="shape" then
    insist(.data==null and .next=={"q":"task"}) | [$id,$k,"shape"]
  else
    insist(.n==1 and .next==null and .fault==null and (.data|length)==1 and .data[0].authority=="none"
       and .data[0].dispatch==false and (.data[0].preview|type)=="array") |
    [$id,$k,.data[0].preview]
  end;
def bit($m;$w): ($m/$w|floor%2)==1;
def lineage: "a"*64;
def valid_digest: type=="string" and length==64 and test("^[a-f0-9]+$");
def log($seen;$cut;$fault):
  [[9,30,1,"aa"],[9,0,2,"0001"],[9,30,1,"aa"],[9,0,2,"0001"],
   [2,6,1,"bb"],[2,7,1,"cc"],[2,8,1,"dd"],[2,0,2,"0003"],[1,10,1,"ee"],[1,0,2,"0001"]] |
  if $fault==1 then .[2][3]="ff"
  elif $fault==2 then .[5][2]=65535
  elif $fault==3 then .[7][3]="0002"
  elif $fault==4 then .[8][1]=7
  else . end | [$seen,$cut,.];
def sample_cuts: 0,14,15,29,30,43,44,51,58,59,66,73,74;
def ids: [30,6,7,8,10];
def offsets: [range(5) as $i|[ids[$i],$i+1]];
def images: ["","aa","aabbccdd","aabbccddee"];
def diff_case($mask;$n;$extra):
  (["aa","bb","cc","dd","ee"] |
    [range($n) as $i|if bit($mask;[1,2,4,8,16][$i]) then "00" else .[$i] end] |
    join("") + (if $extra then "ff" else "" end)) as $reopened |
  ([range(5) as $i |
     if $i>=$n or bit($mask;[1,2,4,8,16][$i]) then 0 else [170,187,204,221,238][$i] end]+[$extra]) as $k |
  [888,$k,[images[3],$reopened,offsets]];
def write_cases:
  (range(75) as $f |
    ([74,$f]|unique[]) as $seen | [880,[$seen,$f],[log($seen;$f;0)]]),
  (range(75) as $f | range(5) as $d | [881,[$f,$d],[log(74;$f;$d)]]),
  (sample_cuts as $f | range(6) as $q |
    [[9,7],[9,30],[2,6],[2,7],[2,8],[1,10]][$q] as $query |
    [882,[$f,0,$q],[log(74;$f;0),$query]]),
  (range(1;5) as $d | [882,[74,$d,5],[log(74;74;$d),[1,10]]]),
  (sample_cuts as $f | ([],[7],[40],[7,40],[40,7]) as $ack |
    [883,[$f,($ack|index(7)!=null),($ack|index(40)!=null)],
      [log(74;$f;0),$ack,([ids[]|[.,"effect",[]]]+[[40,"read",[7]],[41,"pure",[40]]])]]),
  (range(75) as $f | [884,[$f],[log(74;$f;0),lineage]]),
  (range(32) as $m | diff_case($m;5;false)),
  (range(5) as $n | diff_case(0;$n;false)), diff_case(0;5;true);
def one($rows;$id;$params):
  [$rows[]|select(.[0]==$id and .[1]==$params)|.[2]] | insist(length==1) | .[0];
def roots($writes):
  [(0,15,59,74) as $offset | one($writes;884;[$offset])[3] |
    insist(length==3 and .[0]==lineage and .[1]==$offset and (.[2]|valid_digest))] |
  insist((map(.[2])|unique|length)==4);
def select_cases($roots):
  (sample_cuts as $f | range(8) as $mask |
   [bit($mask;1),bit($mask;2),bit($mask;4)] as $flags |
   [885,([$f]+$flags),[log(74;$f;0),lineage,
    [[$roots[3],$flags[2]],[["b"*64,74,$roots[3][2]],true],
     [$roots[1],$flags[0]],[[lineage,74,$roots[1][2]],true],[$roots[2],$flags[1]]]]]),
  (sample_cuts as $f | range(4) as $start |
    [886,[$f,$start],[log(74;$f;0),lineage,$roots[$start]]]),
  ((66,74) as $f | (1,2,3,4,64) as $budget |
    [887,[$f,0,$budget,true,true,true],[log(74;$f;0),lineage,$roots[1],null,$budget]]);
def resume_cases($roots;$selected):
  one($selected;885;[74,true,false,false]) as $root |
  insist($root==$roots[1]) |
  (range(1;4) as $used | one($selected;887;[74,0,$used,true,true,true])[2] as $cursor |
    (1,2,3,4,64) as $budget |
    [887,[74,$used,$budget,true,true,true],[log(74;74;0),lineage,$root,$cursor,$budget]]),
  (one($selected;887;[74,0,1,true,true,true])[2] as $cursor |
    [887,[74,1,3,false,true,true],[(log(74;74;0)|.[2][8][3]="fe"),lineage,$root,$cursor,3]],
    [887,[74,1,3,true,false,true],[log(74;74;0),lineage,$root,($cursor|.[1]=2),3]],
    [887,[74,1,3,true,true,false],[log(74;74;0),lineage,$roots[0],$cursor,3]]);
def open_cases($writes;$selected;$resumed):
  one($selected;885;[74,true,false,false]) as $root |
  one($writes;884;[74])[0] as $serial |
  one($selected;887;[74,0,64,true,true,true])[1] as $first |
  one($selected;887;[74,0,4,true,true,true])[1] as $second |
  one($resumed;887;[74,1,3,true,true,true]) as $done |
  (range(8) as $mask |
    [889,[true,true,false,bit($mask;1),bit($mask;2),bit($mask;4)],
      [log(74;74;0),lineage,$root,$done,
       (if bit($mask;1) then $serial else "aabbccdd" end),
       (if bit($mask;2) then $first else "aabbcc00ee" end),
       (if bit($mask;4) then $second else "aabbccddef" end)]]),
  (range(1;4) as $i | one($selected;887;[74,0,$i,true,true,true]) as $paused |
    [889,[false,true,false,true,true,true],[log(74;74;0),lineage,$root,$paused,$serial,$first,$second]]),
  (one($selected;887;[66,0,64,true,true,true]) as $partial |
    [889,[true,true,true,true,true,true],[log(74;66;0),lineage,$root,$partial,images[2],images[2],images[2]]]),
  [889,[true,false,false,true,true,true],[log(74;74;0),lineage,$root,($done|.[3]="0"*64),$serial,$first,$second]];

def code($choices;$value):
  [$choices|to_entries[]|select(.value==$value)|.key] | insist(length==1) | .[0];
def scalar: type=="boolean" or (type=="number" and .>=0 and .<=999 and .==floor);
def compare($fn;$args;$actual):
  insist(all($args[];scalar) and ($actual|scalar)) |
  "(distinct (\($fn) \($args|map(tostring)|join(" "))) \($actual))";
def damaged($v):
  [15,37,51,59][code([[15,"conflict"],[37,"length"],[51,"marker"],[59,"intent"]];$v[1:])];
def gap_checks($k;$v):
  if $v[0]=="clean" then
    insist(($v|length)==2) |
    compare("damage";$k;0),compare("prefix";$k[:1];$v[1])
  else
    insist($v[0]=="quarantine") | compare("damage";$k;damaged($v))
  end;
def reply_checks($k;$v):
  if $v[0]=="quarantine" then
    compare("lookup";$k;7),compare("damage";$k[:2];damaged($v))
  else
    insist(($v|length)==3 and ($v[2]|type)=="boolean") |
    code([["hold",null],["recorded","aa"],["recorded","bb"],["recorded","cc"],
      ["recorded","dd"],["recorded","ee"]];$v[:2]) as $choice |
    compare("lookup";$k;$choice),compare("retried";$k;$v[2])
  end;
def frontier_checks($k;$v):
  if $v==["hold","missing_commit",7] then
    compare("ready";$k;3),compare("accepted";$k[:2];4)
  else
    code([ids,ids[1:],ids[4:],[]];$v[4]) as $groups |
    [0,1,4,5][$groups] as $n |
    ((ids[:$n]+if $k[2] then [40] else [] end)|sort) as $acked |
    insist(($v|length)==5 and $v[0]=="frontier" and $v[1]==$acked) |
    code([[[],[[40,[7]],[41,[40]]]],[[40],[[41,[40]]]],[[41],[]]];$v[2:4]) as $mode |
    compare("ready";$k;$mode),compare("accepted";$k[:2];$groups)
  end;
def group_checks($k;$v;$roots):
  code(images;$v[0]) as $groups |
  insist(($v|length)==4 and $v[1]==offsets[:($v[0]|length/2)] and $v[3]==$roots[$groups]) |
  compare("groups";$k;$groups),
  compare("withheld";$k;code([[],[30],[6],[6,7],[6,7,8],[10]];$v[2]));
def suffix_code($v):
  [0,9,92,921,2,21,1,999][code([[],[9],[9,2],[9,2,1],[2],[2,1],[1],["quarantine","checkpoint"]];$v)];
def rebuild_checks($k;$v):
  compare("bound-cursor";$k[3:];$v!="shape"),
  (if $v!="shape" then
    insist(($v|length)==4 and ($v[3]|valid_digest)) |
    (if $v[0]=="done" and $v[2]==null then 0
     else insist($v[0]=="more" and ($v[2]|length)==3 and $v[2][2]==$v[3]) |
       code([[1,1],[1,2],[2,0]];$v[2][:2])+1 end) as $next |
    compare("visible";$k[:3];code(images;$v[1])),
    compare("cursor";$k[:3];$next)
  else empty end);
def diff_code($v):
  ([range(5) as $i|[ids[$i],$i,$i+1]]+[[null,5,6]]) as $ranges |
  [$v[] as $diff|code($ranges;$diff)] | insist(.==unique) |
  map(. as $i | [1,2,4,8,16,32][$i]) | add // 0;
def decision_code($v):
  code([["stable",images[3]],["hold","incomplete"],["hold","uncommitted"],
    ["quarantine","rebuild"],["quarantine","serial"],["quarantine","first"],["quarantine","second"]];$v);
def measure($roots):
  . as [$id,$k,$v] |
  [if $id==880 then
    insist(($v|length)==3 and $v[0]=="prefix") |
    compare("prefix";$k[1:];$v[1]),compare("tail";$k;$v[2])
   elif $id==881 then gap_checks($k;$v)
   elif $id==882 then reply_checks($k;$v)
   elif $id==883 then frontier_checks($k;$v)
   elif $id==884 then group_checks($k;$v;$roots)
   elif $id==885 then compare("anchor";$k;code($roots;$v))
   elif $id==886 then compare("suffix";$k;suffix_code($v))
   elif $id==887 then rebuild_checks($k;$v)
   elif $id==888 then compare("difference";$k;diff_code($v))
   elif $id==889 then compare("reopen";$k;decision_code($v))
   else error("unknown crash operation") end] |
  insist(length>0) |
  {id:$id,tests:.,out:(if $v=="shape" then "refused" else $v[0] end)};
def summary:
  (group_by(.id)|map([.[0].id,length])) as $counts |
  insist($counts==[[880,149],[881,375],[882,82],[883,65],[884,75],
    [885,104],[886,52],[887,28],[888,38],[889,13]]) |
  {ops:($counts|map(.[0])),counts:($counts|map(.[1])),comparisons:length,
   equalities:([.[].tests[]]|length),quarantines:([.[]|select(.out=="quarantine")]|length),
   holds:([.[]|select(.out=="hold")]|length),stale_cursors:([.[]|select(.out=="refused")]|length)};
