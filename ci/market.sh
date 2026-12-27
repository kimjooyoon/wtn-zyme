set -eu
d=$1
jq -e '.selected.claims|.market==1 and .direct==1' "$d/binding" >/dev/null
jq -ce '
    def reward: 2+((73*.+5)%199);
    .tests.market as $m | .rows[5] as $row | $row.decision[0] as $q | $q[2] as $s |
    (70000-([range(0;1536;7)|reward]|add)) as $cash |
    [range(1536) | select(.%7>1) | [.,4*reward,(if .%7<=3 then 1 else 0 end)]] as $offers |
    ("balance a2\n"+([range(1536)|"claim c\(.)\n"]|join(""))|utf8bytelength) as $search |
    $s[0][2] as $p | $p[3] as [$policy,$digest,$grant,$stats] |
    select($m.v==1 and $m.graph==[713,714,715,716,717,723] and $m.dispatch==false and $m.retry==false and
      $m.scope=="dense_plain_snapshot_add_balance_native_processes_external_approval" and
      $m.refused==[7,7,27,18,18,4,4,31,18,27,31,31,19,19,19] and
      $m.cash==$cash and $m.stats==$stats and $m.pages==($m.n/32|ceil) and $m.projection[0][0]==$search and
      $m.n==$grant[9] and $stats[1]>0 and $stats[1]<$m.n and $stats[2]==14000 and $grant[7]+$stats[3]>14000 and
      $policy==[2,2,0,1535,14000,600,300] and $grant==$s[1] and
      $row.wire==[($search+$stats[4]+11),(($policy|tojson|utf8bytelength)+($p|tojson|utf8bytelength))] and
      ($s|length)==7 and ($s[6]|length)==3 and $s[6][0]==90 and
      all(range(2);. as $side | all(range(2);. as $pass |
        $s[6][1+$side][$pass] as $w | ($w|length)==25 and all($w[];length==(3-$side)) and
        $q[3][$pass][$side]==[($w[:20]|map(add)),($w[20:]|map(max))]))) |
    [64,90,$s[4][1],$policy,$cash,$offers]' "$d/claims" >"$d/market-input"
"$2" 0 <"$d/market-input" >"$d/market-reply"
jq -e --slurpfile pick "$d/market-reply" '$pick==[.rows[5].decision[0][2][0][2]]' "$d/claims" >/dev/null
