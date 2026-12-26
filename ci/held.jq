select(.[0]==30) | .[3] as $b | ($ARGS.named.kind // "held") as $k |
select($k=="held" or $k=="confirm") |
{ name:(if $k=="held" then "z9" else "z10" end), on:{push:{branches:[("native/"+$k)]}}, permissions:$b.permissions,
  concurrency:{group:("z9-"+$k),"cancel-in-progress":true},env:$b.env,
  jobs:{($k):{"runs-on":$b.jobs.l0."runs-on","timeout-minutes":20,
    steps:($b.jobs.z0.steps[1:4]+[{name:$k,run:(if $k=="held" then "sh ci/held.sh" else "sh ci/held.sh confirm 25" end)},$b.jobs.z0.steps[-1]])}}}
