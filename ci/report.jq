select(length==2) | . as [$verify,$view] |
$verify.checkpoint as $c |
select($verify.source==$view.source and $c.execution!=null and $c.promote==false and
  $c.source.run==$view.source[1] and $c.source.attempt==$view.source[2] and
  $view.dispatch==false and $view.retry==false and $view.paired.pairs==31) |
{v:1,source:$view.source,artifacts:[$verify.artifact,$view.artifact],
 binding:$c.source,execution:$c.execution,peer:$view.peer,host:$view.host,
 paired:$view.paired,authority:[],promote:false}
