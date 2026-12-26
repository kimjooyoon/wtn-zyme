def digest: type=="string" and length==64 and test("^[a-f0-9]{64}$");
select(length==1 and ($profile|length)==1) | .[0]
| $profile[0] as $s
| .confirmation as $c
| $c.metrics[0] as $m
| select(.v==$s.v and .v==26 and .approval==$s.approval and .approval==2
    and .scope==$s.scope and .scope=="temporary" and .source==$s.source
    and .external_evidence==$s.external_evidence and .external_evidence==0
    and .loaded==[$wtn,$zyme] and all(.loaded[];digest)
    and $s.control==["/usr/bin/true",3]
    and $c.policy==$policy and $c.cases==$cases and $c.link==$link
    and all([$c.session,$c.policy,$c.cases,$c.link,$c.series,$m.raw][];digest)
    and $c.checks==($s.expected+{totals:$s.totals,revisions:$s.pins})
    and $c.checks.cases==($c.checks.outcomes|add)
    and $s.totals[0]==($s.totals[1]+$s.totals[2]) and $s.totals[2]==($s.totals[3]+$s.totals[4])
    and ($c.metrics|length)==1 and $m.pair[3]==$s.pins[2]
    and [$m.size,$m.full]==$s.bytes and $m.size[0]==(($s.bench[0]+2)*$s.bench[1])
    and $m.size[1]==1 and $m.size[3]<$m.full and $m.met[2:]==[true,true])
| .base=$s.base
