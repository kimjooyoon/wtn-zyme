set -eu
d=$1
jq -ce '
    [.rows[5:7][]|.decision] as $pair |
    range(4) as $m | [67,5,$m,$pair],[63,["run","claim_prefer",[$m,$pair]]]' "$d/claims" >"$d/rank-in"
"$2" 0 <"$d/rank-in" >"$d/rank-out"
jq -e --slurpfile answer "$d/rank-out" '
    def pass($a;$b;$size): all(range(4); $b[.]*100 <= $a[.]*[97,103,103,$size][.]);
    def fault($a;$b;$size): if pass($a;$b;$size) then 0 else 1 end;
    . as $doc | [.rows[5:7][]|.decision[1][5]] as $pairs |
    $pairs[0] as $a | $pairs[1] as $b |
    [range(2) as $k|[range(2) as $p|$pairs[$k][$p][1] as $t |
        fault($a[$p][0];$t;97)+2*fault($b[$p][0];$t;97)]] as $flags |
    [range(2) as $p|fault($a[$p][1];$b[$p][1];100)] as $delta |
    .rows[5].applied[1] as $out |
    ($answer|length)==8 and (.preference|length)==4 and
    ([.preference[][0][6]]|unique|length)==4 and
    all(range(4);. as $m |
        ($m%2==1 and $flags[0]==[0,0]) as $fresh |
        ($m>=2 and $flags[1]==[0,0]) as $held |
        (if $held and (($fresh|not) or $delta==[0,0]) then 727 elif $fresh then 717 else 0 end) as $pick |
        $answer[2*$m] as $r |
        $r==[67,5,$pick,$m,$flags,$delta,$r[6],false] and $answer[2*$m+1][1].data==[$r] and
        $doc.preference[$m]==[$r,$out])' "$d/claims" >/dev/null
