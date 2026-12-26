select(.[0]==30) | .[3] as $b |
{ name:"z9", on:{push:{branches:["native/held"]}}, permissions:$b.permissions,
  concurrency:{group:"z9-held","cancel-in-progress":true},env:$b.env,
  jobs:{held:{"runs-on":$b.jobs.l0."runs-on","timeout-minutes":20,
    steps:($b.jobs.z0.steps[1:4]+[{name:"held",run:"sh ci/held.sh"},$b.jobs.z0.steps[-1]])}}}
