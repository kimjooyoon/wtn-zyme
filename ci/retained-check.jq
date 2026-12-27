include "cycle-check";

def simple($n;$p):
  {writes:[3,1,[],[[2,0,0,100]]],lines:["deposit a0 100"],
   reads:[2,$n,[range($p)|[.]]],need:[5,0,$p-1,0,0,0,0,100,100,1]};

def jobs:
  [2,7,[[2],[10],[17,99]]] as $reads |
  {scope:{writes:[3,7,[[2,10,0,200],[3,11,0,80],[5,10,21,24],[6,10,21,0],[5,10,24,8],
                      [7,10,30,10]],[[7,11,32,6]]],
          lines:["deposit a10 200","grant a11 80","offer c21 a10 24","cancel c21 a10",
                 "offer c24 a10 8","pay a10 a30 10","pay a11 a32 6"],
          $reads,need:[237,2,17,21,24,30,32,328,200,7]},
   revision:{writes:[3,1,[],[[6,10,24,0]]],lines:["cancel c24 a10"],$reads,
             need:[65,2,17,24,24,0,0,0,0,1]},
   pages:{writes:[3,63,[[2,0,0,8000],[3,0,0,55]],[[5,0,[1,1],11]]],
          lines:["deposit a0 8000","grant a0 55",(range(1;62)|"offer c\(.) a0 11")],
          reads:[2,8,[[0],[0,5],[64]]],need:[45,0,64,1,61,0,0,8726,8000,63]},
   single:simple(3;1),wide:simple(258;256),flat:simple(3;3),near:simple(4;3),long:simple(259;257),
   rollback:{writes:[3,2,[],[[2,0,0,2],[4,0,0,4]]],lines:["deposit a0 2","withdraw a0 4"],
             reads:[2,3,[[0]]],need:[21,0,0,0,0,0,0,6,4,2]}}
  | with_entries(.key as $case | .value |= (
      .reads[1] as $rows | (.reads[2]|length) as $period |
      .+{$case,$rows,$period,mode:(if $period<=256 and $rows>=$period+2 then 101 else 78 end),
         frame:([.writes,.reads]|tojson)}));

def grants:
  .need as $need | range(10) as $i |
  $need | .[$i]+=(if ($i==1 or $i==3 or $i==5) then 1 else -1 end);

def invalid($rev):
  [64,101,$rev,.writes,.reads] |
  (.[2]="bad"),(.[3][1]=0),(.[3][1]=65537),(.[4][1]=65537),(.[4][1]=2),
  (.[4][2]=[]),(.[4][2][0]=[65536]),(.[4][2][0]=[2,65536]),
  (.[4]=[2,10000,[range(10000)|[65535,65535]]]),(.+[null]),(.[1]=102|.+[[1]]);

def commands($rev):
  [$rev,.writes,.reads] as $args |
  ((78,101,79,102) as $op | [64,$op]+$args),
  ((79,102) as $op | [64,$op]+$args+[.need]),
  (select(.case=="scope") | [64,102,$rev,.writes,.reads] as $head |
    (grants as $grant | $head+[$grant]),invalid($rev));

def verify($job;$rev;$old;$new;$cut;$total):
  $job as {mode:$mode,need:$grant,rows:$rows,frame:$frame} |
  [64,[78,3,$rev,$old],[$grant[9],$grant[7],$rows,$cut,$total]] as $base |
  ($base | .[1]=[$mode,3,$rev,(if $mode==101 then $new else $old end)]) as $chosen |
  (if $job.case=="scope" then [$job|invalid($rev)]|length else 0 end) as $n |
  check($old!=$new and .[:6]==[$base+[$frame],$chosen+[$frame],
        $base+[$grant,null],$chosen+[$grant,null],$base+[$grant,0],$chosen+[$grant,0]];
        "program or preview") |
  (if $n==0 then [] else [range(10) as $i | $chosen+[$grant,pow(2;$i)]] end) as $denied |
  check(length==6+($denied|length)+$n and .[6:6+($denied|length)]==$denied and
        all(.[6+($denied|length):][];type=="array" and length==3 and .[0]==-1 and
            (.[1]|type=="number" and .>0 and floor==.) and (.[2]|type=="number" and .>=0 and floor==.));
        "program refusals") | $n;

def le32: (.%65536|le), (./65536|floor|le);
def binding($mode;$rev): ([64,1,$mode]|hex)+$rev+([(.frame|utf8bytelength|le32)]|hex);
def header: [98,1,((.rows-1)|le),.period-1]|hex;
def descriptor($at;$take;$size;$need):
  [100,1,($take|le32),($size|le32),(($at+$take)|le32),($need|le)]|hex;

def result($source;$rejected):
  check($rejected==52 and map(.case)==(jobs|del(.rollback)|keys_unsorted) and
        all(.[]; . as $row | (jobs[.case] | {case,rows,period,mode})==($row|{case,rows,period,mode}) and
          .stdout_bytes>0 and .wire_bytes>0 and
          (if .mode==101 then .wire_bytes<.stdout_bytes and .wire_sha256!=.sha256
           else .wire_bytes==.stdout_bytes and .wire_sha256==.sha256 end) and
          ([.sha256,.wire_sha256,.ledger_sha256]|all(test("^[a-f0-9]{64}\\z")))) and
        .[0].sha256!=.[1].sha256;"coverage") |
  {v:1,$source,op:101,cases:.,$rejected,scope_rejected:10,race_winners:1,output_fault:21,
   dispatch:false,retry:false,promote:false};
