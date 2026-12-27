$run[0] as $r | $record[0] as $rec |
select($rec.source==[$r.head_sha,$r.id,$r.run_attempt] and .total_count==(.jobs|length)) |
[.jobs[]|select(.conclusion=="success")|
 select(.head_sha==$r.head_sha and .run_id==$r.id and .run_attempt==$r.run_attempt)|
 {id,name,start:(.started_at|fromdateiso8601),end:(.completed_at|fromdateiso8601),
 steps:[.steps[]|select(.conclusion=="success" and .started_at!=null and .completed_at!=null)|
  [.number,.name,((.completed_at|fromdateiso8601)-(.started_at|fromdateiso8601))]]}] as $all |
[$all[]|select(.name|test("^[zl][0-3]$"))] as $jobs |
select(($jobs|map(.name[1:])|sort)==["0","1","2","3"] and
 ($jobs|map(.name[:1])|unique|length)==1 and ($all|length)==5 and any($all[];.name=="host")) |
($r | if .run_attempt==1 then .created_at else .run_started_at end | fromdateiso8601) as $ready |
($all|map(.start)|min) as $first | ($jobs|map(.start)|min) as $work |
($jobs|max_by(.end)) as $last | ($last.steps|max_by(.[2])) as $step |
select($ready<=$first and $first<=$work and $work<=$last.end and all($jobs[];.end>=.start) and $step!=null) |
$rec.checkpoint as $c | [$c.tasks[][3][]] as $paths |
{v:1,source:$rec.source,artifact:$rec.artifact,graph:$c.source.graph,
 batch:($c.batch//null),linked:$c.linked,test_edges:($paths|length),distinct_test_files:($paths|unique|length),
 resolution_s:1,queued_s:($first-$ready),route_to_workers_s:($work-$first),
 parallel_span_s:($last.end-$work),turnaround_s:($last.end-$ready),
 worker_s:([$jobs[]|.end-.start]|add),last_finisher:[$last.name,$last.id],
 longest_step_on_last_finisher:$step,implementation_s:null,
 authority:[],promote:false}
