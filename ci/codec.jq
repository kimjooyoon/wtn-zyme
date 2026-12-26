select(.[0]==30) | .[3] as $b | $b.jobs.z0.steps as $s |
$ops[0][8][3].phases[2][1] as $install |
{name:"z11",on:{push:{branches:["native/codec"]}},permissions:$b.permissions,
 concurrency:{group:"z11-codec","cancel-in-progress":true},env:$b.env,
 jobs:{codec:{"runs-on":$b.jobs.l0."runs-on","timeout-minutes":15,
   steps:($s[1:4]+[{run:"sh ci/tools.sh lean"},
     {uses:$s[2].uses,with:{key:("lean-arm64-"+($install|split(":")|last)),path:"~/.elan/toolchains"}},
     {run:$install},{name:"codec",run:"sh ci/codec.sh"},$s[-1]])}}}
