set -eu
umask 077
dir=$1
mkdir -p "$dir/.github/workflows" "$dir/proof" "$dir/ci"
cp proof/Checks.lean "$dir/proof/"
cp ci/tools.sh "$dir/ci/"
z=${ZYME:-target/release/wtn-zyme}
printf '[30,2]\n' | "$z" 0 | "$z" 0 | jq -ce --slurpfile ops ci/ops.json '
    select(.[0]==30) | .[3] as $base | $ops[0][8][3].phases[2][1] as $install |
    ($install | split(":") | last) as $version |
    {name:"z8", on:{push:{branches:["native/law"]}},permissions:$base.permissions,
     concurrency:{group:"z8-checks","cancel-in-progress":true},jobs:{law:{
     "runs-on":$base.jobs.l0."runs-on","timeout-minutes":10,steps:[
        $base.jobs.z0.steps[1], {run:"sh ci/tools.sh lean"},
        {uses:$base.jobs.z0.steps[2].uses,with:{key:("lean-arm64-"+$version),path:"~/.elan/toolchains"}},
        {run:$install},{run:("lean +"+($install|split(" ")|last)+" -j2 -DwarningAsError=true proof/Checks.lean")}
     ]}}}' >"$dir/.github/workflows/3.yml"
