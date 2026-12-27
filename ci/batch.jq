def checkpoint_ids($p;$g):
  if ($p.completion|has("batch")|not) then
    select(($g|has("batch"))|not) | $p.sequence[:$g.thresholds[0]]
  else
    $g.batch as $b |
    ($g.targets-$g.done) as $left |
    ($p.sequence[:$b.through]-$g.verified) as $ids |
    ($p.backlog|map({key:.id,value:.family})|from_entries) as $family |
    ($ids-$p.current|length) as $missing |
    select($p.completion.batch=={remaining_percent_ge:30,minimum_remaining_percent:20,round:"ceil",extend:"family",tail:"active_checkpoint",exclude:"verified"} and
      $b.remaining==$left and $b.size==($ids|length) and $b.size==($ids|unique|length) and
      $b.prepared+$missing==$b.size and $b.missing==$missing and
      $b.minimum<=$b.size and $b.through>=0 and $b.through<=$g.targets and
      (if $left==0 then $b.mode=="idle" and $b.size==0 and $b.minimum==0 and $b.through==0
       elif 10*$left>=3*$g.targets then
         $b.mode=="bulk" and $b.minimum==($left/5|ceil) and
         $family[$ids[$b.minimum-1]]!=null and $family[$ids[$b.minimum-1]]==$family[$ids[-1]] and
         $family[(($p.sequence[$b.through:]-$g.verified)[0] // "")]!=$family[$ids[-1]]
       else $b.mode=="checkpoint" and $b.minimum==$g.needed and $b.size==$g.needed end) and
      $b.action==(if $left==0 then "idle" elif $missing==0 then "check" else "collect" end)) |
    if $b.action=="check" then $ids else [] end
  end;
