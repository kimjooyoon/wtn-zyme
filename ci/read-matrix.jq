def check($ok; $what): if $ok then . else error($what) end;

def actors: range(192),65535;
def holders: range(12),64,128,65535;

def offers:
  holders as $a |
  range(if $a==0 then 118 else 54 end) as $i |
  [$a,(if $a==65535 then 65535-$i else $a*200+$i end),5+$i%9];

def initial:
  (actors | (if .==64 then "grant" else "deposit" end)+" a\(.) \(5000+.)"),
  "grant a128 7",
  (offers | "offer c\(.[1]) a\(.[0]) \(.[2])");

def changes:
  "cancel c1 a0","offer c120 a0 6","deposit a63 17","deposit a64 19",
  "grant a128 7","offer c40000 a127 11","cancel c65535 a65535";

def index_by_actor($after):
  [offers] |
  (if $after then map(select(.[1]!=1 and .[1]!=65535))+[[0,120,6],[127,40000,11]] else . end) |
  group_by(.[0]) | map({key:"a\(.[0][0])",value:(map(["c\(.[1])",.[2]])|sort_by(.[0]))}) |
  from_entries;

def continuation($book):
  split(" ") as $parts | ($book[$parts[1]] // []) |
  map(select(.[0]>=($parts[2] // ""))) | .[50][0] | select(.!=null) |
  "balance \($parts[1]) \(.)";

def requests:
  index_by_actor(false) as $book |
  index_by_actor(true) as $updated |
  [ (actors | "balance a\(.)"),
    (holders as $a | $book["a\($a)"] as $claims |
      [1,24,50,100,-4,-3,-1] | map($claims[.][0]) | unique[] | select(.!=null) |
      "balance a\($a) \(.)"),
    "balance a0 c0","balance a0 c119","balance a0 c120","balance a0 c65535","balance a127 c40000"
  ] as $first |
  (reduce range(3) as $_ ($first;
    . as $seen | .+(([.[]|continuation($book),continuation($updated)]|unique)-$seen))) as $base |
  [ "balance a0","balance a64","balance a128","balance a0","balance a0",
    "balance a0 c1","balance a0 c1","balance a0 c65535","balance a0 c1",
    "balance a63","balance a63","balance a65535","balance a63",
    "balance a65535 c65535","balance a65535 c65535","balance a65535"
  ] as $hot |
  ($hot + $base + [range(64) as $i | ($i+64,$i,$i+128) | "balance a\(.)"] +
    ($base|reverse) + $hot)[];

def lines:
  check(endswith("\n") and utf8bytelength<=2097152;"invalid stream size or terminator") |
  .[:-1] | split("\n");

def page($book; $after; $q):
  ($q | split(" ")) as $parts |
  $parts[1] as $who | ($who[1:]|tonumber) as $a |
  ($book[$who] // []) as $claims |
  ($claims|map(select(.[0]>=($parts[2] // "")))) as $tail |
  ($tail[:50]|map(.[0])) as $ids |
  (if ($tail|length)>50 then "balance \($who) \($tail[50][0])" else null end) as $more |
  (5000+$a+(if $a==128 then 7 else 0 end)+
    (if $after then ({"a63":17,"a64":19,"a128":7}[$who] // 0) else 0 end)-
    ([$claims[][1]]|add // 0)) as $balance |
  check(.who==$who and .today==0 and .has==$balance and (.held|type=="array") and
    (.held|length)==(($ids|length)+if $more==null then 0 else 1 end) and
    [.held[]|select(has("claim"))|.claim]==$ids and
    all(.held[]|select(has("claim")); .payer==$who and .phase=="offered") and
    ($more==null or .held[-1]=={more:$more}); "unexpected WTN page \($q)");

def inspect($q; $text; $after):
  ($text|lines) as $rows |
  check(($rows|length)==($q|length);"answer count") |
  index_by_actor($after) as $book |
  [range($q|length) as $i | [$q[$i],$rows[$i]]] | group_by(.[0]) |
  map(.[0] as [$query,$raw] |
    check(length>=2 and all(.[]; .[1]==$raw);"unequal repeat \($query)") |
    ($raw|fromjson|page($book;$after;$query)) as $answer |
    {key:$query,value:{raw:$raw,who:$answer.who,bytes:(($raw|utf8bytelength)+1),
      more:$answer.held[-1].more,has:$answer.has}}) | from_entries;

def dimensions:
  . as $by_query |
  [.[]] as $r |
  [$r[]|select(.bytes>512)] as $long |
  check(all($r[]; .bytes<=8192 and (.more==null or $by_query[.more]!=null)) and
    ([$long[].bytes]|add)>65536 and ([$long[].who]|unique|length)>10 and
    ($r|any(.bytes<=512)) and ($r|any(.more!=null)); "page coverage") |
  {long_distinct:($long|length),max_bytes:($r|map(.bytes)|max),
   continued_distinct:([$r[]|select(.more!=null)]|length)};

def matrix($input;$before;$after;$modes):
  ($input|lines) as $q |
  check($q==[requests] and ($q|length)<=1024;"request sequence") |
  inspect($q;$before;false) as $a |
  inspect($q;$after;true) as $b |
  ($a|keys) as $queries |
  [$queries[]|select(contains(" c"))] as $cursors |
  ($cursors|group_by(split(" ")[1])|map(select(length>1))|length) as $multiple |
  [$queries[] as $k | select($a[$k].raw!=$b[$k].raw) | $k] as $changed |
  ([$a[].who]|unique) as $actors |
  ($actors|group_by(.[1:]|tonumber%64)|map(select(length>=2))|length) as $lanes |
  check(($actors|length)>64 and $lanes==64 and ($queries|length)>110 and $multiple>=15 and
    ([$changed[] as $k|$a[$k].who]|unique)==(["a0","a63","a64","a127","a128","a65535"]|sort) and
    $a["balance a0"].has==$b["balance a0"].has and
    $a["balance a0 c1"].raw!=$b["balance a0 c1"].raw and
    $a["balance a0 c65535"].raw==$b["balance a0 c65535"].raw and
    $a["balance a65535 c65535"].raw!=$b["balance a65535 c65535"].raw;
    "collision or append coverage") |
  {v:1,modes:$modes,snapshots:2,actors:($actors|length),collision_lanes:$lanes,
   queries:($q|length),distinct:($queries|length),repeats:(($q|length)-($queries|length)),
   cursor_distinct:($cursors|length),multi_cursor_actors:$multiple,
   changed_distinct:($changed|length),comparisons:(2*($modes|length)*($q|length)),
   pages:[($a|dimensions),($b|dimensions)],reply_bytes:[($before|utf8bytelength),($after|utf8bytelength)],
   retry:false,dispatch:false,promote:false};
