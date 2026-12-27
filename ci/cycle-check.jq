def check($ok; $message): if $ok then . else error($message) end;

def seed:
  (range(256) | "deposit a\(.) \(1000+.)"),
  "deposit a4660 901","deposit a65535 7","grant a64 5","offer c65535 a64 11",
  (range(54) | "offer c\(.) a0 \(5+.%3)");

def revision: "cancel c1 a0","offer c54 a0 6","deposit a128 37";
def fallback: "offer extra a64 23";

def plans:
  {one:[1,[[65535,65535]]],
   pages:[25,[[0],[0,0],[0,1],[0,6],[0,7],[64],[128],[0,9],[0,65535],[64,0],[65535,65535]]],
   wide:[513,[(range(254) | if .%3==0 then [.] else [.,65535-.] end),[4660,43981],[65535,65535]]],
   burst:[65536,[[63],[127,0],[65535,65535]]]};

def invalid:
  ([0,[[1]]],[65537,[[1]]],[-1,[[1]]],[1.5,[[1]]],["1",[[1]]],
   [1,[]],[1,[[0],[1]]],[257,[range(257)|[.]]],[1,null],[1,[[]]],[1,[[0,0,0]]],
   [1,[[65536]]],[1,[[-1]]],[1,[[0,65536]]],[1,[[0,-1]]],[1,[[0,null]]],
   [1,[[false]]],[1,[[0.5]]],[1,[[0]],1]);

def commands: (plans[],invalid) | [64,77]+.;

def le: .%256, (./256|floor);
def octets:
  . as [$n,$p] |
  [77,1,(($n-1)|le),($p|length)-1,($p[] | (.[0]|le),length-1,((.[1] // 0)|le))];

def hex:
  "0123456789abcdef" as $d |
  map((./16|floor) as $hi | (.%16) as $lo | $d[$hi:$hi+1]+$d[$lo:$lo+1]) | join("");

def compiled:
  . as $all | (plans|to_entries) as $jobs | ($jobs|length) as $n |
  check(length==$n+([invalid]|length) and
    all(.[$n:][]; type=="array" and length==3 and .[0]==-1 and
        (.[1]|type=="number" and .==floor and .>0) and (.[2]|type=="number" and .==floor and .>=0));
    "compiler refusals") |
  [range($n) as $i | $jobs[$i] as $job | $job.value as [$rows,$pattern] |
    $all[$i] | check(.==[64,77,$rows,($pattern|length),($job.value|octets|hex)];
                     "invalid compiler frame \($job.key)") |
    {key:$job.key,value:.[4]}] | from_entries;

def queries:
  . as [$n,$p] |
  [$p[]|"balance a\(.[0])"+(if length==2 then " c\(.[1])" else "" end)] as $lines |
  ($lines|length) as $width | range($n) | $lines[.%$width];

def malformed:
  (plans.pages|octets) as $a | (plans.wide|octets) as $wide |
  ([], $a[:1], $a[:4], $a[:5], $a[:9], $a[:-1], $a+[0],
   ($a|.[0]=76), ($a|.[1]=2), ($a|.[2]=0|.[3]=0),
   ($a|.[7]=2), ($a|.[8]=1), ($a|.[9]=128),
   ($wide|.[-3]=255), $wide[:-1], $wide+[0]) | hex;

def pages($stage):
  check(length==25 and .[:11]==.[11:22] and .[:3]==.[22:] and
    .[0]==.[1] and .[0]!=.[2] and .[0].has==676 and
    .[0].held[0].claim=="c0" and .[0].held[-1].more=="balance a0 c6" and
    .[2].held[-1].more=="balance a0 c7" and .[3].held[0].claim=="c6" and
    .[4].held[0].claim=="c7" and .[7].held[0].claim=="c9" and
    .[5]==.[9] and .[5].held[0].claim=="c65535" and
    .[0].held[1].claim==(if $stage=="initial" then "c1" else "c10" end) and
    .[6].has==(if $stage=="initial" then 1128 else 1165 end) and
    (if $stage=="native" then .[5].held[1].claim=="extra" and .[5].has==1035
     else (.[5].held|length)==1 and .[5].has==1058 end); "invalid snapshot \($stage)");

def summary($denied; $pin):
  (map(select(.case=="burst")) | .[0]) as $burst |
  check(map(.case)==["one","pages","wide","burst","pages","pages"] and
    (map(.rows)|add)==66125 and $burst.query_bytes>=1000*$burst.frame_bytes and
    .[1].sha256!=.[4].sha256 and .[4].sha256!=.[5].sha256 and
    all(.[]; .frame_bytes==5+5*.period and .stdout_bytes>0 and .stdout_bytes<=8388608 and
      (.sha256|test("^[0-9a-f]{64}$"))) and $denied==([malformed]|length); "cycle coverage") |
  {v:1,source:$pin,mode:77,comparisons:(map(.rows)|add),unit:"balance_rows",
   rejected:($denied+([invalid]|length)+6),compiler_rejected:([invalid]|length),frame_rejected:$denied,scope_rejected:6,
   cases:.,dispatch:false,retry:false,promote:false};
