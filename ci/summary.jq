def round2: (.*100|round)/100;
def mib: (./1048576)|round2;
def ms: (./1000000)|round2;
def signed: if .>0 then "+\(.)" else tostring end;
def delta($v;$m): if $v==null then "–" elif $m==0 then ($v[0]-$v[2])|signed else ($v[1]-$v[3])|mib|signed end;
def work($i): $schema[0].work[$i];
def worst($rows;$field): $rows|max_by(.[$field])|.[1];
.[0] as [$v,$run,$job,$host,$cache,$rows,$scores,$daemon] |
.[1] as [$old,$oc,$previous,$prior] |
.[2] as $cost |
($cost[1]//[]|map({key:(.[0]|tostring),value:.[3]})|from_entries) as $diff |
($rows|map({key:(.[0]|tostring),value:.[1]})|from_entries) as $names |
def high($i): if (($cost[2][$i]//[])|length)==0 then "–" else $names[($cost[2][$i][0][1]|tostring)] end;
def peak($i;$fallback): if ($cost[0]==55) then high($i) else worst($rows;$fallback) end;
"### \($job) · \($host[1]//"arm64") · \($host[2]//"unknown") · refs \($cache)",
"",
"wall **\(peak(0;3))** · peak RSS **\(peak(1;4))** · failed \([$rows[]|select(.[2]!=0)|.[1]]|join(", ")|if .=="" then "0" else . end)",
"",
(if $old==null then "Δ unavailable · first matching host + toolchain sample" else "Δ vs run \($old) · refs \($oc) → \($cache) · largest increases **\(high(2))** (wall) · **\(high(3))** (RSS)" end),
"",
"|phase|wall ms|Δ ms|peak RSS MiB|Δ MiB|exit|",
"|:--|--:|--:|--:|--:|--:|",
($rows | sort_by(-.[3],.[0])[] | $diff[(.[0]|tostring)] as $d | "|\(.[1])|\(.[3])|\(delta($d;0))|\(.[4]|mib)|\(delta($d;1))|\(.[2])|"),
"",
"\(if $host[1]=="aarch64-unknown-linux-gnu" then "GNU time · KiB × 1024" else "time -lp · bytes" end) · 10 ms · process high-water mark · commands only · 22.jsonl / 23.json",
(if $daemon[0]==1 then
 "",
 "### Zyme · build cache",
 "",
 "|loads|order|median ms|hits|builds|evictions|",
 "|--:|:--|--:|--:|--:|--:|",
 ([0,1][] as $i | "|\($daemon[1])|\(["cyclic","grouped"][$i])|\($daemon[2][$i]|ms)|\($daemon[3][$i][4])|\($daemon[3][$i][5])|\($daemon[3][$i][9])|"),
 "",
 "32 graphs × 32 loads · 5 samples · same multiset · idle TTL \($daemon[3][1][0]) s · 24.json"
else empty end),
(if ($scores|length)>0 then
 "",
 "### WTN → Zyme · \([$scores[]|select(.[5])]|length)/\($scores|length) targets",
 "",
 "|work|WTN ms|Zyme ms|speed ×|WTN RSS MiB|Zyme RSS MiB|RSS ×|Zyme heap KiB|",
 "|:--|--:|--:|--:|--:|--:|--:|--:|",
 ($scores|group_by(.[0])|map(. as $g|{work:work(.[0][0]),time:([$g[]|select(.[1]==1)][0]),rss:([$g[]|select(.[1]==4)][0]),heap:([$g[]|select(.[1]==3)][0])})|map(select(.time and .rss))|sort_by(-.time[3])[] |
 "|\(.work)|\(.time[2]|ms)|\(.time[3]|ms)|\(.time[2]/.time[3]|round2)|\(.rss[2]|mib)|\(.rss[3]|mib)|\(.rss[2]/.rss[3]|round2)|\(if .heap then (.heap[3]/1024|round2) else "–" end)|"),
 "",
 "setup + run · RSS per process · heap incl. plan · 12.json",
 "",
 (if ($prior|length)>0 then
    "#### Δ Zyme · top increases vs \($old)",
    "",
    "|metric|work|prior|current|Δ|",
    "|:--|:--|--:|--:|--:|",
    ( [1,4,3][] as $m | [$scores[] as $s | $prior[] | select(.[0]==$s[0] and .[1]==$m and $s[1]==$m and $s[3]>.[3]) | [work(.[0]),.[3],$s[3],$s[3]-.[3]]] | sort_by(-.[3])[:3][] |
    "|\($schema[0].metric[$m])|\(.[0])|\(.[1])|\(.[2])|+\(.[3])|" )
  else empty end)
else empty end)
