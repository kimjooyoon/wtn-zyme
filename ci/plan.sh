set -eu
umask 077
src=${ZYME_SOURCE:-target/debug/wtn-zyme-source}
graph=$1
dir=$(dirname "$graph")
pin=$(shasum -a 256 "$graph" | cut -d' ' -f1)
run=${GITHUB_RUN_ID:-0}
attempt=${GITHUB_RUN_ATTEMPT:-1}
plan="$dir/plan.json"
gate="$dir/gate.json"
status=0
"$src" 7 "$graph" "$pin" >"$plan" || status=$?
test -s "$plan"
set -- "$graph" "$plan" "$run" "$attempt"
if [ -f "$dir/plan-observations.json" ]; then set -- "$@" "$dir/plan-observations.json"; fi
"$src" 8 "$@" >"$gate"
jq -ce --slurpfile p "$plan" '[$p[0].counts,$p[0].observed,.states,.progress,.next,.needed,.stages[0].failed]' "$gate"
test "$status" = 0
jq -e --arg pin "$pin" --slurpfile p "$plan" '
  $p[0] as $p | .targets as $n |
  (.graph==$pin and .ready and .readiness>=10 and .progress%10==0 and
  .targets==($p.backlog|length) and .targets==(.states|add) and
  .thresholds==[range(1;11)|(. * $n / 10 | ceil)] and
  .run_stages==[range(10;.progress+1;10)] and .stages[0].ok and (.stages|length)==10 and
  (.rejected|length)==0 and (.verified|unique|length)==.states.done and
  (.verified-$p.current)==[] and (.verified-$p.targets)==[] and
  ($p.spec|length)==($p.families|length) and ([$p.backlog[].id]|sort)==($p.targets|sort))' "$gate" >/dev/null
printf '%s\n' '["milestones"]' '["goals"]' '["choose","resume",512]' '["probe","wtn-zyme#feedback_resume"]' |
    "$src" 5 "$graph" "$pin" | jq -se --slurpfile p "$plan" 'length==4 and
      .[0][3][0].targets==$p[0].counts.targets and .[1][1]>0 and .[2][3][0].goal=="resume"
      and .[3][3][0]=={accepted:true,synthetic:true,promote:false}' >/dev/null
jq -r '.run_stages[]' "$gate" | while read -r step; do
    jq -e --argjson step "$step" '(.readiness >= $step and .done >= .thresholds[$step/10-1])' "$gate" >/dev/null
    jq -cn --argjson id "$step" '["stage",$id,4096]' |
        "$src" 5 "$graph" "$pin" |
        jq -ce --slurpfile p "$plan" --argjson id "$step" '
            ($p[0].stages[]|select(.id==$id)) as $s |
            select(.[2]==null and .[3][0][0]==$id and
              .[3][1:][:-10]==([($s.features[]|["delivers",.,true]),($s.requires[]|["depends",.,true])]) and
              .[3][-10:]==$s.checks) | [$id,$s.feature,.[1]]'
done
