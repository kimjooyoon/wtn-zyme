set -eu
d=$1
jq -e '.selected.claims|.session==1 and .market==1' "$d/binding" >/dev/null
jq -e '
    .tests.session as $c | .rows[5] as $fresh | .rows[6] as $row |
    $row.decision[0] as $q | $q[2] as $s | $s[6] as $t | $s[0][2] as $p |
    $p[3][0] as [$a,$k,$lo,$hi,$budget,$each,$n] |
    ($p[3][0]|tojson|utf8bytelength) as $arg |
    (([92,$s[2],$s[1]]|tojson|utf8bytelength)+1) as $ack |
    $s[:6]==($fresh.decision[0][2][:6]|.[0][1]=95) and $q[3]!=$fresh.decision[0][3] and
    $row.wire==[$fresh.wire[0],$ack] and $row.applied[1]==$fresh.applied[1] and
    $c=={v:1,graph:[726,727,728,678],ceiling:[259,$a,$a,$lo,$hi,0,0,$budget,$each,$n],
        pages:.tests.market.pages,refused:[18,27,27,27,31,18,18,4,4,18,4,27],scope:10,
        stale:[19,19,18],winner:1,uncertain:21,wire:[$arg,$ack],applied:$s[5][0],retry:false,dispatch:false} and
    ($s|length)==7 and ($t|length)==4 and $t[0]==96 and $t[3]==$c.ceiling and
    all(range(2);. as $side|($t[1+$side]|length)==2 and all(range(2);. as $pass|
        $t[1+$side][$pass] as $w|($w|length)==25 and all($w[:20][];length==3-$side) and
        all($w[20:][];length==3-2*$side) and
        $q[3][$pass][$side]==[($w[:20]|map(add)),($w[20:]|map(max))]))' "$d/claims" >/dev/null
