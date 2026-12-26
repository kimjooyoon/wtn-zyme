def stamp:
  type=="string" and test("^[0-9a-f]{64}$");
def pin:
  type=="string" and test("^[0-9a-f]{40}$");
def fixed:
  del(.measure,.inspection.measure,.inspection.source,
      .inspection.repurchase.earnings.profile.metrics.ns,
      .inspection.repurchase.earnings.profile.metrics.rss,
      .inspection.repurchase.earnings.profile.metrics.met)
  | .inspection.repurchase.earnings.edge |= .[:7];
def pair:
  type=="array" and length==2 and all(.[];type=="number" and .>0 and .==floor);
def median:
  [(map(.[0])|sort|.[1]),(map(.[1])|sort|.[1])];
def stats($goal;$calls;$a;$b):
  select(length==3 and all(.[]; type=="array" and length==2 and all(.[]; pair)))
  | (map(.[0])|median) as $ns
  | (map(.[1])|median) as $rss
  | {ns:$ns,rss:$rss,samples:.,met:[
      ($ns[0] >= ($goal[0]*$ns[1])),($rss[0] >= ($goal[1]*$rss[1])),
      ($calls >= $goal[2]),($a >= ($goal[2]*$b))]};
def report:
$spec[0] as $s
| $cases[0] as $c
| select(length==$s.trials and $s.v==$c.v and $s.external_evidence==0)
| .[0].inspection.source as $source
| select(($source|pin) and ($s.source|pin) and ($hash|stamp))
| select((map(fixed)|unique|length)==1)
| select(all(.[];
    .paired and .inspection.paired and .credit.live==0 and .credit.external_evidence==0
    and .external_income==null and .net_income==null
    and (.wtn|pin) and (.candidate|stamp) and (.inspection.repurchase.bound|stamp)
    and (.loaded|length)==2 and all(.loaded[];stamp)
    and ((.inspection|has("source")|not) or .inspection.source==$source)
    and .clock.goal==[1000,1000,100]
    and .inspection.repurchase.credit.external_evidence==0
    and .inspection.repurchase.earnings.profile.metrics.met[2:]==[true,true]
    and .inspection.repurchase.earnings.edge[:5]==$c.expected
    and .inspection.repurchase.earnings.edge[5]==0))
| .[0] as $r
| $r.clock.goal as $goal
| $r.inspection as $i
| $i.repurchase as $p
| $p.earnings as $e
| $e.profile.metrics.size as $full
| $e.edge[6] as $small
| (map(.inspection.repurchase.earnings.profile.metrics|[.ns,.rss])|stats($goal;$full[0];$full[1];$full[2])) as $f
| (map(.inspection.repurchase.earnings.edge[7:])|stats($goal;1;$small[0];$small[2])) as $m
| {v:$s.v,source:[$r.wtn,$i.source,$s.source],loaded:[$r.loaded[0],$r.candidate,$p.bound,$r.loaded[1],$hash],
   rows:[$r.checks.rows,$i.checks.rows,$i.split.checks.rows,$p.checks.rows,$e.checks.rows,$e.profile.checks.rows,$e.edge[1]],
   rejected:[$r.checks.faults,$i.checks.faults,($i.split.checks.faults|add),($p.checks.faults|add),$e.checks.faults,$e.edge[3]],
   edge:$e.edge[:5],goal:$goal,external_evidence:0,order:$s.order,
   clock:($r.clock|{mode,order,cache,runs,rss}),
   full:($f+{size:$full}),selection:($m+{size:$small})};
. as $runs
| report as $verified
| select(isempty($runs[:2] | report))
| select(isempty(($runs+[$runs[0]]) | report))
| select(all($spec[0].mutations[]; . as [$path,$value]
    | isempty($runs | setpath([1]+$path;$value) | report)))
| $verified + {invalid:(2+($spec[0].mutations|length))}
