select((length==2 and (.[0]|has("fixtures")|not)) or
       (length==3 and .[0].fixtures.suite.promote==false and .[2].source==.[0].source and
        .[2].synthetic==true and .[2].dispatch==false and .[2].retry==false)) |
 . as [$verify,$view,$reconnect] |
$verify.checkpoint as $c |
select($verify.source==$view.source and $c.execution!=null and $c.promote==false and
  $c.source.run==$view.source[1] and $c.source.attempt==$view.source[2] and
  $view.dispatch==false and $view.retry==false and $view.paired.pairs==31) |
{v:1,source:$view.source,artifacts:[$verify.artifact,$view.artifact],
 binding:$c.source,execution:$c.execution,peer:$view.peer,host:$view.host,
 paired:$view.paired,authority:[],promote:false} +
(if $reconnect==null then {} else {fixtures:$verify.fixtures,reconnect:$reconnect} end) +
(if $c.execution.v>=3 then
  select($view.fold.pairs==31 and $view.fold.retry==false and $view.fold.dispatch==false) | {fold:$view.fold}
 else {} end) +
(if $view|has("cycle") then
   select($view.cycle.pairs==31 and $view.cycle.retry==false and $view.cycle.dispatch==false and
      $view.cycle.proof.safety=="unsat" and $view.cycle.matrix.source==$view.peer[2]) | {cycle:$view.cycle}
 else {} end) +
(if $view|has("period") then
   select($view.period.score.pairs==31 and $view.period.score.retry==false and
      $view.period.score.dispatch==false and $view.period.score.promote==false and
      $view.period.proof.safety=="unsat" and $view.period.matrix.source==$view.peer[2] and
      $view.period.controls[0]==$view.cycle.profiles[0].subject) | {period:$view.period}
 else {} end) +
(if $view|has("retained") then
   select($view.retained.proof.safety=="unsat" and $view.retained.matrix.source==$view.peer[2] and
      $view.retained.score.pairs==31 and $view.retained.score.retry==false and
      $view.retained.score.dispatch==false and $view.retained.score.promote==false and
      $view.retained.matrix.output_fault==21 and $view.retained.matrix.race_winners==1) |
   {retained:$view.retained}
 else {} end) +
(if $view|has("prefix") then
   select($view.period.score.pairs==31 and $view.prefix.proof.safety=="unsat" and
      $view.prefix.matrix.source==$view.peer[2] and $view.prefix.matrix.retry==false and
      $view.prefix.matrix.dispatch==false) | {prefix:$view.prefix}
 else {} end) +
(if ($verify|has("bundle_gate")) or ($view|has("bundle")) then
   select($verify.bundle_gate.proof.safety=="unsat" and
     $verify.bundle_gate.matrix.vectors==$c.execution.vectors.hashes.vectors and
     $verify.bundle_gate.matrix.tasks==$c.execution.vectors.accepted and
     $view.bundle.score.dispatch==false and $view.bundle.score.pairs==31 and
     $view.bundle.score.retry==false and $view.bundle.score.promote==false) |
   {bundle:($view.bundle+{gate:$verify.bundle_gate})}
 else {} end) +
(if ($verify|has("stream_gate")) or ($view|has("stream")) then
   select($verify.stream_gate.proof.safety=="unsat" and
     $verify.stream_gate.proof.eager==$verify.bundle_gate.proof.model and
     $verify.stream_gate.matrix.tasks==$c.execution.vectors.accepted and
     $view.stream.score.dispatch==false and $view.stream.score.pairs==31 and
     $view.stream.score.retry==false and $view.stream.score.promote==false) |
   {stream:($view.stream+{gate:$verify.stream_gate})}
 else {} end)
