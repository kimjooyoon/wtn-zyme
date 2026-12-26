def digest: type=="string" and test("^[0-9a-f]{64}$");
select(length==1) | .[0] as $r
| $cfg[0] as $c
| $history[0] as $base
| $base.confirmation.metrics[$c.sample] as $ref
| $plan[0] as $job
| select($base.v==25 and $base.confirmation.checks==$job.expected
    and $base.confirmation.policy==$policy and $ref.raw==$job.raw[$c.sample]
    and $job.v==$base.v and $r.v==$base.v and $r.policy==$policy
    and $r.sample==$job.bench[$c.sample] and $r.sample[2]==1 and $r.approval==1
    and $r.loaded==[$wtn,$zyme] and all($r.loaded[];digest) and $r.external_evidence==0
    and $c.scope=="temporary" and $c.cost=="unmeasured" and $c.external_evidence==0
    and $c.open.selector==23 and $c.open.bytes==174 and ($c.open.hex_sha256|digest)
    and ($r.open|length)==2*$c.open.bytes and ($r.open|test("^aa000000930317c6000000a2[0-9a-f]+$"))
    and $r.open[88:152]==$r.needs and $r.open[152:216]==$r.pair[3]
    and ($wt|length)==1 and ($r.needs|digest) and ($r.pair|length)==4
    and all($r.pair[];digest) and ($r.reply|digest) and ($r.raw|digest)
    and ($r|has("delta")) and ($r.size|length)==5)
| ([$peers[0][] | select(.[0]=="deals" or .[0]=="needs" or .[0]=="lines")
     | {key:.[0],value:.[2]}] | from_entries) as $p
| select(($p|keys)==["deals","lines","needs"] and ($wt[0]|keys)==["deals","formal","lines","needs"])
| ([$job.pair|to_entries[]|[.value,$ref.pair[.key],$r.pair[.key]]]
    + [["open_hex_sha256",$c.open.hex_sha256,$opening],["raw",$ref.raw,$r.raw],["size",$ref.size,$r.size],["reply",$r.pair[2],$r.reply]]
    | map(select(.[1]!=.[2]))) as $changes
| {v:$c.v,selector:$r.v,sample:$r.sample,approval:$r.approval,policy:$policy,
    source:[$base.confirmation.source,$c.wtn.source,$c.source[0]],receipt:[$c.source[1],$c.source[2],$c.link],
    linked:[$wt[0],$p],loaded:$r.loaded,size:$r.size,pair:$r.pair,needs:$r.needs,raw:$r.raw,
    changes:$changes,delta:$r.delta,scope:$c.scope,external_evidence:0,cost:$c.cost,
    ok:(($changes|length)==0 and $r.delta==null)}
