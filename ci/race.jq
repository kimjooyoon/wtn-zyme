def ensure($ok): if $ok then . else error("race mismatch \(.|tostring|.[:300])") end;
def key($k): [1,$k];
def cell($k;$r;$v): [key($k),$r,$v];
def state: [range(1;5) as $k|cell($k;7;10*$k)];
def bit($m;$b): ($m/$b|floor%2)==1;
def pin($m;$b): if bit($m;$b) then 6 else 7 end;
def op($id):
  if $id==1107 then "fair_age" elif $id==1100 then "fair_status"
  elif $id==1188 then "span_reconcile" else
    ["cas_manifest","cas_create","cas_edit","cas_refresh","cas_bundle","cas_split",
     "cas_once","cas_withdraw","cas_excerpt","cas_replay"][$id-1080] end;
def queue:
  range(1024) as $s | (1+$s%64) as $a | (1+($a+($s/64|floor))%64) as $b |
  ($s%4) as $p | ($s/4|floor%4) as $q | ($s/16|floor%8) as $t | ($s/128|floor) as $u |
  [1107,[$s,$a,$p,$t,$b,$q,$u],[[[$a,$p,$t],[$b,$q,$u]],7,6]];
def other($a;$b;$pick): if $pick==$a then $b else $a end;
def race($k):
  $k as [$s,$a,$p,$t,$b,$q,$u,$pick,$r] |
  other($a;$b;$pick) as $last |
  [range(64) as $i | 1+(17*$i+$s*13)%64 | select(.!=$a and .!=$b)] as $mid |
  ($s*7%63) as $cut |
  ([["compare",$a],["compare",$b]]+[$mid[:$cut][]|["compare",.]]+
   [["publish",$pick]]+[$mid[$cut:][]|["compare",.]]+
   [($mid|reverse)[]|["publish",.]]+[["publish",$last]]) as $trace |
  [cell(1;$r;90),$s,64,$trace,[$last,true,$r+1]];
def request:
  . as [$id,$k,$args] |
  (if $id==1089 and $args==null then race($k) else $args end) as $argv |
  [52,{call:"task",args:["run",op($id),$argv],remaining:4096,tokens:1024}];
def collect($cases):
  ensure(length==($cases|length) and length>0) | . as $rows |
  range($cases|length) as $i | $cases[$i] as [$id,$k] |
  $rows[$i] | ensure(type=="array" and .[0]==52) | .[1] |
  if ($k|type)=="string" then
    ensure(.fault=="shape" and .data==null and .next=={"q":"task"} and .dispatch!=true) |
    [$id,$k,null]
  else
    ensure(.fault==null and .next==null and .n==1 and (.data|length)==1 and
      .data[0].authority=="none" and .data[0].dispatch==false and (.data[0].preview|type)=="array") |
    [$id,$k,.data[0].preview]
  end;
def guarded($r;$p;$q;$a;$b;$mode):
  [$a,$a,key(1),$p,100+$a] as $left | [$b,$b,key(1),$q,100+$b] as $right |
  [$r,$p,$q,$a,$b,$mode] as $k | cell(1;$r;90) as $image |
  if $mode==0 then [1082,$k,[$image,[$left,$right]]]
  else
    ($left | if $mode==2 then .[2]=key(2) else .[$mode]+=1 end) as $collision |
    [1086,$k,[$image,[$left,$right,$left,$right,$collision,$left]]]
  end;
def races($scheduled):
  $scheduled[] | . as [$_,$k,$v] |
  $k as [$s,$a,$p,$t,$b,$q,$u] | $v[0] as $pick |
  ensure($pick==$a or $pick==$b) | (5+$s%11) as $r |
  [1089,$k+[$pick,$r],null],
  guarded($r;$r;$r;$pick;other($a;$b;$pick);0);
def bundles:
  (false,true) as $same | range(16) as $mask |
  [1,2,4,8] | map(pin($mask;.)) as [$a,$b,$c,$d] |
  (if $same then 2 else 4 end) as $k |
  [1084,[$same,$a,$b,$c,$d],[state,[
    [11,1,[cell(1;$a;101),cell(2;$b;102)]],
    [22,2,[cell(3;$c;103),cell($k;$d;104)]]]]];
def leases:
  (false,true) as $cancel | range(2;5) as $slot |
  [["reserve",1,11,cell(1;7;41)],["cancel",1,11],["reserve",2,22,cell(1;7;42)],
   [(if $cancel then "cancel" else "publish" end),2,22],["publish",2,22]] as $events |
  [1087,[$cancel,$slot],[cell(1;7;90),$events[:$slot]+[["publish",1,11]]+$events[$slot:]]];
def waiting:
  range(8) as $m | bit($m;1) as $same | bit($m;2) as $a | bit($m;4) as $b |
  [1100,[$same,$a,$b],[[[11,1,key(1)],[22,2,key(if $same then 1 else 2 end)],[33,3,key(1)]],
     [([[1,1],91]|select($a)),([[1,2],92]|select($b))]]];
def examples:
  ((false,true) as $a | (false,true) as $b |
    [1080,[$a,$b],[[[11,1,key(1),7,0],[22,2,key(if $a then 1 else 2 end),(if $b then 7 else 8 end),1]]]],
    [1081,[$a,$b],[key(1),(if $a then [key(1),3,33] else null end),
      [[11,1,11],[22,2,(if $b then 11 else 22 end)]]]]),
  (range(1;3) as $w | range(6;9) as $p | range(6;9) as $q |
    range(5) as $mode | guarded(7;$p;$q;$w;3-$w;$mode)),
  (range(3) as $i | [1083,[$i],[cell(1;7;90),[cell(1;7;90),cell(1;8;91),cell(1;9;90)][:$i+1]]]),
  bundles,
  (range(8) as $m | bit($m;1) as $same | bit($m;2) as $rw | bit($m;4) as $wr |
    [1085,[$same,$rw,$wr],[[[11,[key(2)|select($rw)],[key(1)]],
      [22,[key(1)|select($wr)],[key(if $same then 1 else 2 end)]]]]]),
  leases,
  (range(1;8) as $m | [1088,[$m],[state,[cell(1;pin($m;1);0),cell(2;pin($m;2);0),cell(3;pin($m;4);0)]]]),
  waiting,
  (range(2) as $round | range(4) as $copies | range(3) as $ack |
    [1188,[$copies,$ack,$round],["aa","bbcc",["aa","aabbcc","aabbccbbcc","aabb"][$copies],[null,"committed","refused"][$ack]]]);
def rejected:
  cell(1;7;90) as $img | [11,1,key(1),7,11] as $good |
  [["compare",1],["compare",2],["publish",2],["publish",1]] as $trace |
  [1080,"duplicate_intent",[[$good,$good]]],
  [1081,"foreign_owner",[key(1),[key(2),3,0],[[1,4,9]]]],
  [1082,"foreign_after_success",[$img,[$good,[12,2,key(2),8,90]]]],
  [1083,"skipped_head",[$img,[$img,cell(1;9;90)]]],
  [1084,"absent_key",[state,[[1,1,[$img,cell(5;7;0)]]]]],
  [1084,"mixed_scope",[[ $img,[[2,1],7,80]],[[1,1,[$img,[[2,1],7,0]]]]]],
  [1085,"duplicate_key",[[[11,[],[key(1),key(1)]]]]],
  [1086,"unknown_target",[$img,[[12,1,key(2),7,1]]]],
  [1087,"owner_change",[$img,[["reserve",1,11,$img],["publish",1,22]]]],
  [1088,"no_conflict",[state,[$img]]],
  [1089,"correct_report",[$img,0,2,$trace,[1,false,8]]],
  [1089,"double_publish",[$img,0,2,($trace|.[3]=.[2]),[1,true,8]]],
  [1100,"holder_waits",[[[11,1,key(1)]],[[key(1),11]]]],
  [1107,"duplicate_ticket",[[[1,0,2],[1,0,3]],7,6]];

def scalar: type=="boolean" or (type=="number" and .>=0 and .<=2000 and .==floor);
def compare($name;$args;$value):
  ensure(all($args[];scalar) and ($value|scalar)) |
  "(distinct (\($name) \($args|map(tostring)|join(" "))) \($value))";
def number_in($choices;$actual):
  [$choices|to_entries[]|select(.value==$actual)|.key] | ensure(length==1) | .[0];
def ticket($k;$v):
  $k as [$s,$a,$p,$t,$b,$q,$u] | $v as [$winner,$deadline,$expired] |
  (if $winner==$a then $t else $u end) as $when |
  ensure(($v|length)==3 and $deadline==($when+6) and ($expired|type)=="boolean") |
  compare("pick";$k[1:];$winner),compare("late";[$when];$expired);
def replay($k;$v):
  $k as [$seed,$a,$p,$t,$b,$q,$u,$winner,$r] |
  other($a;$b;$winner) as $last | $v[3][0][1] as $tip |
  ensure($v==[$seed,[$last,false,$tip],
     [["compare",$a],["compare",$b],["publish",$winner],["publish",$last]],
     [[$r,$tip,64,63],[$winner],[$winner]]]) |
  compare("pick";$k[1:7];$v[3][1][0]),compare("race-tip";[$r];$tip);
def edits($k;$v):
  $k as [$r,$p,$q,$a,$b,$mode] | $v as [$image,$responses,$log] |
  $responses as [$l,$h] |
  (number_in(["stale","commit"];$l[1])==1) as $x |
  (number_in(["stale","commit"];$h[1])==1) as $y |
  ensure(($v|length)==3 and ($image|length)==3 and $image[0]==key(1) and
     $l==[$a,$l[1],$l[2]] and $h==[$b,$h[1],$image[1]] and
     $log==[($a|select($x)),($b|select($y))] and
     $responses==(if $mode==0 then [$l,$h] else [$l,$h,$l,$h,[$a,"conflict",null],$l] end)) |
  compare("first";[$r,$p];$x),compare("second";[$r,$p,$q];$y),
  compare("after";[$r,$x];$l[2]),compare("tip";[$r,$p,$q];$image[1]),
  compare("result";[$r,$p,$q,90,100+$a,100+$b];$image[2]),
  (if $mode>0 then
     compare("once";[true,$image[1],$p];(($log|length)>($log|unique|length))),
     compare("receipt";[true,$x];number_in(["stale","commit"];$responses[2][1])),
     compare("receipt";[false,$x];number_in(["stale","commit","conflict"];$responses[4][1]))
   else empty end);
def bundle_checks($k;$v):
  $k as [$same,$a,$b,$c,$d] | (if $same then 2 else 4 end) as $key |
  $v[1] as [$first,$second] |
  number_in([[11,true,null],[11,false,[key(1),7]],[11,false,[key(2),7]]];$first) as $x |
  (if $same and $x==0 then 8 else 7 end) as $shared |
  number_in([[22,true,null],[22,false,[key(3),7]],[22,false,[key($key),$shared]]];$second) as $y |
  (state | if $x==0 then .[0]=cell(1;8;101)|.[1]=cell(2;8;102) else . end |
    if $y==0 then .[2]=cell(3;8;103)|.[$key-1]=cell($key;8;104) else . end) as $image |
  ensure($v==[$image,[$first,$second]]) |
  compare("failed";[7,7,$a,$b];$x),compare("next-failed";$k;$y),
  compare("after";[7,$x==0];$v[0][0][1]),compare("after";[7,$y==0];$v[0][2][1]);
def withdrawal($k;$v):
  $k as [$cancel,$slot] | ($v[1]==22) as $published |
  (if $published then "published" else "withdrawn" end) as $phase |
  [[1,"reserved"],[1,"withdrawn"],[2,"reserved"],[2,$phase],[2,$phase]] as $events |
  ensure($v==[(if $published then cell(1;8;42) else cell(1;7;90) end),
    (if $published then 22 else null end),$events[:$slot]+[[1,"withdrawn"]]+$events[$slot:]]) |
  compare("held";[true,true,$cancel];$published),
  compare("held";[false,true,false];$v[2][$slot][1]=="published");
def queue_checks($k;$v):
  $k as [$same,$a,$b] |
  (if $a then 91 else null end) as $first |
  (if $same then 11 elif $b then 92 else null end) as $second |
  ensure($v==[[[11,1,$first],[22,2,$second],[33,3,(if $same then 22 else 11 end)]],$v[1]]
    and ($v[1]==null or $v[1]==11 or $v[1]==22)) |
  compare("oldest";$k;($v[1]//0));
def guards($id;$k;$v):
  if $id==1080 then
    (if $k[0] then key(1) else key(2) end) as $other |
    ensure($v==(if $k[0] and $k[1] then [[key(1),7,[[11,1],[22,2]]]]
       else [[key(1),7,[[11,1]]],[$other,(if $k[1] then 7 else 8 end),[[22,2]]]] end)) |
    compare("clusters";$k;($v|length))
  elif $id==1081 then
    $v[0][1] as $owner |
    ensure($v==[[key(1),$owner,(if $owner==1 then 11 else 33 end)],
      [[11,$owner==1,$owner],[22,false,$owner]]]) |
    compare("creator";[$k[0]];$owner)
  elif $id==1083 then
    ensure(($v|length)==2 and $v[1]==7+$k[0]) | compare("reuse";[7,7+$k[0]];$v[0])
  elif $id==1085 then
    compare("overlap";$k;number_in([[[11,22],[]],[[],[[11,22]]]];$v)==1)
  elif $id==1088 then
    [range(1;4) as $i | [key($i),6,7]] as $all |
    [$v[0][] as $change|number_in($all;$change)] as $changed |
    ensure($changed==($changed|unique) and $v==[$v[0],[$v[0][]|.[0]]]) |
    compare("stale-set";[7,pin($k[0];1),pin($k[0];2),pin($k[0];4)];
       ([$changed[] as $i | [1,2,4][$i]] | add // 0))
  else error("unexpected guard") end;
def observations:
  . as [$id,$k,$v] |
  [if $v==null then empty
   elif $id==1107 then ticket($k;$v)
   elif $id==1089 then replay($k;$v)
   elif $id==1082 or $id==1086 then edits($k;$v)
   elif $id==1084 then bundle_checks($k;$v)
   elif $id==1087 then withdrawal($k;$v)
   elif $id==1100 then queue_checks($k;$v)
   elif $id==1188 then
     ensure(($v|length)==2 and $v[1]==false) |
     number_in(["missing","already_present","ambiguous"];$v[0]) as $code |
     compare("answer";$k[:2];$code),compare("retry";[$code];$v[1])
   else guards($id;$k;$v) end] |
  ensure(($v==null and length==0) or ($v!=null and length>0)) |
  {id:$id,k:$k,native:$v,tests:.};


def summary:
  (group_by(.id)|map([.[0].id,length,([.[]|select(.native==null)]|length)])) as $counts |
  ensure($counts==[[1080,5,1],[1081,5,1],[1082,1043,1],[1083,4,1],[1084,34,2],
    [1085,9,1],[1086,73,1],[1087,7,1],[1088,8,1],[1089,1026,2],[1100,9,1],[1107,1025,1],[1188,24,0]]) |
  [.[]|select(.native!=null)] as $ok |
  [$ok[]|select(.id==1089)] as $races |
  [$ok[]|select(.id==1082)] as $edits |
  [$ok[]|select(.id==1084)] as $bundles |
  [$ok[]|select(.id==1188)] as $lost |
  ensure(($races|map(.k[0]))==[range(1024)] and
    ($races|map([.k[1],.k[4]])|unique|length)==1024 and
    ($lost|group_by(.k[:2])|all(.[]; length==2 and .[0].native==.[1].native)) and
    ([$races[]|.native[3][1][0]]==[$edits[:1024][]|.native[2][0]])) |
  {ops:($counts|map(.[0])),counts:($counts|map(.[1])),refusals:($counts|map(.[2])),
   calls:length,comparisons:($ok|length),equalities:([.[].tests[]]|length),
   invalid:([.[]|select(.native==null)]|length),writers:64,schedules:($races|length),
   trace_events:(128*($races|length)),winners:([$races[]|.native[3][1][0]]|unique|length),
   ties:([$races[]|select(.k[2]==.k[5] and .k[3]==.k[6])]|length),
   commits:([$races[]|.native[3][2][]]|length),conflicts:([$races[]|.native[3][0][3]]|add),
   stale:([$edits[]|.native[1][]|select(.[1]=="stale")]|length),
   collisions:([$ok[]|select(.id==1086)|.native[1][]|select(.[1]=="conflict")]|length),
   independent:([$bundles[]|select(.k[0]==false)]|length),
   rejected_bundles:([$bundles[]|.native[1][]|select(.[1]==false)]|length),
   ambiguous:([$lost[]|select(.native[0]=="ambiguous")]|length)};
def changed_tip:
  first(.[]|select(.id==1089 and .native!=null)) |
  compare("race-tip";[.k[8]];(.native[3][0][1]+1));
