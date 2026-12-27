include "batch";

def check_set($sha):
  . as $set | .plan as $p | $p.gate as $g |
  select(.checkpoint.source==$p.source and .checkpoint.artifact==$p.artifact and
    $p.source==[$sha,$g.run,$g.attempt] and .sources.repo["wtn-zyme"][0]==$sha and
    $p.plan.repo["wtn-zyme"]==$sha and .sources.ok and .sources.hold==[] and
    .checkpoint.checkpoint.promote==false and .checkpoint.checkpoint.authority==[] and
    $g.ready and $g.qualified and $g.rejected=={} and
    $g.done==($g.verified|length) and $g.done==($g.verified|unique|length) and
    ($g.effects|keys)==($g.verified|sort) and ($g.verified-$p.plan.sequence)==[] and
    $g.targets==($p.plan.sequence|length) and $g.targets==($p.plan.sequence|unique|length) and
    ($p.plan.repo|keys)==($set.sources.repo|keys) and
    all($p.plan.repo|keys[]; $p.plan.repo[.]==$set.sources.repo[.][0])) |
  checkpoint_ids($p.plan;$g) as $pending |
  {source:$p.source,artifact:$p.artifact,pins:($p.plan.repo|del(.["wtn-zyme"])),
    versions:[.sources.unresolved[]?|select(.[1]=="revision")],
    sequence:$p.plan.sequence,contract:$p.plan.contract,gate:$g,
    pending:(if $g.batch.action=="collect" then $p.plan.sequence[:$g.batch.through]-$g.verified else $pending end)};

select(length==2) |
(.[0]|check_set($base)) as $a | (.[1]|check_set($head)) as $b |
select($base!=$head and $a.source[1]!=$b.source[1] and $a.artifact[0]!=$b.artifact[0] and
  $a.sequence==$b.sequence and $a.contract==$b.contract) |
($a.gate.verified-$b.gate.verified) as $lost |
($b.gate.verified-$a.gate.verified) as $added |
($a.pending-$b.gate.verified) as $missing |
($a.gate.targets-$a.gate.done) as $left |
([($left/5|ceil),$a.gate.batch.minimum]|max) as $need |
([($a.pins+$b.pins)|keys[] | select($a.pins[.]!=$b.pins[.])]) as $changed |
($b.versions-$a.versions) as $drift |
([if $left==0 then "idle" else empty end,
  if ($lost|length)>0 then "regression" else empty end,
  if ($changed|length)>0 then "review_pins" else empty end,
  if ($drift|length)>0 then "new_revision" else empty end,
  if ($added|length)<$need then "minimum" else empty end,
  if ($missing|length)>0 then "pending" else empty end]) as $hold |
{v:1,from:$a.source,to:$b.source,receipts:[$a.artifact,$b.artifact],
 remaining:$left,minimum:$need,resolved:($added|length),selected:($a.pending|length),
 lost:($lost|length),missing:($missing|length),changed:$changed,unresolved:$drift,
 next:($lost[0]//$missing[0]//null),hold:$hold,eligible:($hold==[]),dispatch:false}
