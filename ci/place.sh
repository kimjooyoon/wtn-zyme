set -eu
umask 077
d=$(mktemp -d)
trap 'rm -r "$d"' EXIT
case "$1" in
record|cadence)
    test "$#" = 2
    case "$2" in ''|*[!0-9]*) exit 2 ;; esac
    root=repos/kimjooyoon/wtn-zyme/actions/runs/$2
    gh api "$root" >"$d/run"
    jq -ce --arg id "$2" 'select((.id|tostring)==$id and .path==".github/workflows/0.yml" and
        .head_branch=="main" and .event=="push" and .conclusion=="success" and
        (.head_sha|test("^[a-f0-9]{40}$")))|[.head_sha,.id,.run_attempt]' "$d/run" >"$d/ref"
    rev=$(jq -er '.[0]' "$d/ref")
    attempt=$(jq -er '.[2]|numbers' "$d/ref")
    git --no-replace-objects show "$rev:.github/workflows/0.yml" >"$d/plan"
    gh api "$root/attempts/$attempt/jobs?per_page=60" >"$d/jobs"
    if [ "$1" = cadence ]; then
        sh ci/record.sh "$2" checkpoint >"$d/checkpoint"
        jq -ce --slurpfile run "$d/run" --slurpfile record "$d/checkpoint" -f ci/cadence.jq "$d/jobs"
        exit 0
    fi
    jq -ce --slurpfile ref "$d/ref" --slurpfile plan "$d/plan" '
        def elapsed: (.completed_at|fromdateiso8601)-(.started_at|fromdateiso8601);
        [.jobs[]|select((.name|test("^[zl][0-3]$")) and .conclusion=="success" and .head_sha==$ref[0][0])] |
        sort_by(.name[1:]) | select(map(.name[1:])==["0","1","2","3"]) as $jobs |
        [$jobs[].labels[] |select(.=="macos-15" or .=="ubuntu-24.04-arm")] |
        select(length==4 and (unique|length)==1) | .[0] as $runner |
        [[1095,"recovery.pair"],[1216,"proof.revision"],[1217,"proof.choice"],[1218,"proof.approval"]] |
        map(. as [$id,$tag]|[range(4) as $i|$jobs[$i] as $j|
          $plan[0].jobs[$j.name].steps[]|select(.name==$tag and .run=="sh ci/observe.sh \($id) \($tag)")|
          $j.steps[]|select(.name==$tag and .conclusion=="success")|[$id,$i,elapsed]]|
          if length==1 then .[0] else error("phase") end) as $groups |
        $ref[0]+[$runner,[$jobs[]|[.id,elapsed]],$groups]' "$d/jobs"
    ;;
plan|emit)
    test "$#" = 3
    z=${ZYME:-target/debug/wtn-zyme}
    sh ci/place.sh record "$2" >"$d/first"
    sh ci/place.sh record "$3" >"$d/second"
    jq -cse '[55,2,.]' "$d/first" "$d/second" >"$d/request"
    "$z" 0 <"$d/request" >"$d/result"
    jq -ce 'select(.[:2]==[55,2] and .[6]==false)' "$d/result"
    if [ "$1" = emit ]; then
        jq -ce --slurpfile request "$d/request" --slurpfile result "$d/result" '
          $result[0][2] as [$recovery,$proof] |
          select(.[40][3].phases[0][0]=="recovery.pair" and .[38][3].phases[0][0]=="proof.revision")|
          .[32][3].placement=$request[0][2] |
          .[32][3].job[3] |= (reduce range(4) as $i (.;
            .[2*$i+1][1] |= (
              if .[-5:]==[48,156,48,141,48] then
                ([.[:-5][]]|[range(0;length;2) as $n|.[$n:$n+2]|select(.!=[48,166] and .!=[48,168])]|add) +
                (if $i==$recovery then [48,168] elif $i==$proof then [48,166] else [] end) +
                .[-5:]
              else error("graph") end)))' ci/ops.json >"$d/ops"
        jq -ce --slurpfile ops "$d/ops" --slurpfile result "$d/result" '
            $result[0][2][1] as $proof |
            ($ops[0][38][3].phases|map(.[0])) as $tags |
            .tools.verify |= map(.[1] as $tag|if $tags|index($tag) then .[0]="z\($proof)" else . end)' checks.json >"$d/registry"
        "$z" 20 rows ci/ops.json <"$d/ops" >/dev/null
        "$z" 20 rows checks.json <"$d/registry" >/dev/null
    fi
    ;;
*) exit 2 ;;
esac
