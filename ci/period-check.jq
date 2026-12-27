include "cycle-check";

def period_jobs:
  plans + {flat:[3,plans.burst[1]],near:[4,plans.burst[1]],edge:[5,plans.burst[1]],
           single:[3,[[64]]],odd:[4099,[[1],[65,0],[65535,65535]]]};

def period_queries($key): period_jobs[$key]|queries;
def bad_requests: (invalid|[64,98]+.),[64,98],[64,98,[[1]]];
def requests: (period_jobs[] | ([64,77]+.),([64,98]+.)),bad_requests;

def frames:
  . as $out | (period_jobs|to_entries) as $jobs | (2*($jobs|length)) as $n |
  ([bad_requests]|length) as $bad |
  check(length==$n+$bad and all(.[$n:][];
    type=="array" and length==3 and .[0]==-1 and
    (.[1]|type=="number" and floor==. and .>0) and
    (.[2]|type=="number" and floor==. and .>=0));"compiler refusals") |
  [range($jobs|length) as $i | $jobs[$i] as $j |
    $j.value as [$rows,$pattern] | ($pattern|length) as $period |
    (if $rows-$period>=2 then 98 else 77 end) as $mode |
    ($j.value|octets|hex) as $hex |
    $out[2*$i+1] as $new |
    check($out[2*$i]==[64,77,$rows,$period,$hex] and
          $new==[64,98,$mode,$rows,$period,$hex,false];"compiler frame \($j.key)") |
    {key:$j.key,value:[$mode,$rows,$period,$new[5],([98,1,(($rows-1)|le),$period-1]|hex)]}]
  | {jobs:from_entries,compiler_rejected:$bad};

def bad_responses:
  [98,1,4,0,1] as $h | [123,125,10] as $a | [123,32,125,10] as $b |
  ($h+$a+$b) as $ok |
  ([], $h[:4], $h, $h+$a, $ok[:-1], $ok+[0], $ok+$a,
   ($ok|.[0]=77), ($ok|.[1]=0), ($ok|.[2]=0), ($ok|.[4]=0), ($ok|.[4]=2),
   ($ok|.[5]=32), ($ok|.[6]=32),
   ($h+$a+([10],[123,10],[32,125,10],[123,32,10],[123,125,13,10])),
   (range(32) as $c | $h+$a+[123,$c,125,10])) | hex;

def result($source;$rejected;$base):
  . as $rows | period_jobs as $jobs |
  check(map([.case,.stage])==([$jobs|keys_unsorted[]|[.,"initial"]]+
    [["pages","appended"],["pages","native"]]);"coverage") |
  check(all(.[];
    $jobs[.case] as [$n,$pattern] |
    .rows==$n and .period==($pattern|length) and .stdout_bytes>=3*$n and .stdout_bytes<=8388608 and
    ([.sha256,.wire_sha256]|all(test("^[0-9a-f]{64}\\z"))) and
    (if $n-.period>=2 then .mode==98 and .wire_bytes>=5+3*.period and
       .wire_bytes<=5+16384*.period and .stdout_bytes-.wire_bytes>=3*($n-.period)-5
     else .mode==77 and .wire_bytes==.stdout_bytes and .wire_sha256==.sha256 end));"wire size") |
  check($base.source==$source and ($base.cases|length)==6 and
    all($base.cases[]; . as $old |
      any($rows[]; .case==$old.case and .stage==$old.stage and .rows==$old.rows and
          .period==$old.period and .stdout_bytes==$old.stdout_bytes and .sha256==$old.sha256)) and
    ([.[]|select(.case=="pages")|.sha256]|unique|length)==3;"WTN baseline") |
  {v:1,source:$source,cases:$rows,rejected:$rejected,dispatch:false,promote:false};
