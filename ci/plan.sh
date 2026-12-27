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
samples="$dir/../plan-samples.json"
if [ -f "$samples" ]; then
    "$src" 10 "$@" "$samples" >"$dir/plan-observations.json"
    set -- "$@" "$dir/plan-observations.json"
else
    test ! -e "$dir/plan-observations.json"
fi
"$src" 8 "$@" >"$gate"
jq -ce --slurpfile p "$plan" '[$p[0].counts,$p[0].observed,.states,.progress,.next,.needed,.stages[0].failed]' "$gate"
test "$status" = 0
sh ci/deciles.sh "$gate"
jq -e --arg pin "$pin" --slurpfile p "$plan" '
  $p[0] as $p | .targets as $n |
  (.graph==$pin and .ready and .qualified and .readiness>=10 and .progress%10==0 and
  .targets==($p.backlog|length) and .targets==(.states|add) and .targets>0 and
  $p.completion.strict_drop_bp_exclusive==300 and
  .thresholds==[range(1;11)|(. * $n / 10 | ceil)] and
  ([.effects|keys[]]|sort)==(.verified|sort) and
  .run_stages==[range(10;.progress+1;10)] and .stages[0].ok and (.stages|length)==10 and
  (.rejected|length)==0 and (.verified|unique|length)==.states.done and
  (.verified-$p.current)==[] and (.verified-$p.targets)==[] and
  ($p.spec|length)==($p.families|length) and ([$p.backlog[].id]|sort)==($p.targets|sort) and
  ($p.sequence|sort)==($p.targets|sort) and ([$p.workflows[][6][]]|sort)==($p.families|sort))' "$gate" >/dev/null
printf '%s\n' '["milestones"]' '["goals"]' '["choose","resume",512]' '["probe","wtn-zyme#feedback_resume"]' \
    '["next"]' '["outcomes","resume"]' '["checkpoint",10]' '["find",{"term":["receipt","scope"],"reference":"wtn#reconcile"}]' |
    "$src" 5 "$graph" "$pin" | jq -se --slurpfile p "$plan" 'length==8 and
      .[4][1]>0 and .[5][1]>0 and .[6][1]==($p[0].counts.targets/10|ceil) and .[7][1]>0 and
      .[0][3][0].targets==$p[0].counts.targets and .[1][1]>0 and .[2][3][0].goal=="resume"
      and .[3][3][0]=={accepted:true,synthetic:true,promote:false}' >/dev/null
gate_pin=$(shasum -a 256 "$gate"|cut -d' ' -f1)
set -- "$graph" "$pin"
if [ "$run" -gt 0 ]; then
    set -- "$@" "$dir" "$gate_pin"
    printf '%s\n' '["counts"]' | "$src" 5 "$@" | jq -e --slurpfile g "$gate" '
        .[3][0] as $n | $g[0].states | .planned==$n.planned and .in_progress==$n.in_progress and .done==$n.done' >/dev/null
fi
jq -r '.run_stages[]' "$gate" | while read -r step; do
    jq -ce --argjson step "$step" --slurpfile p "$plan" '
        . as $g | .thresholds[$step/10-1] as $cut |
        select(.done>=$cut and (.verified|length)==.done and
          all(.verified[];($g.effects[.].lower|length)>0) and
          ($g.verified-$p[0].sequence)==[]) | ["checkpoint",$step,$cut,.done,.domains_due]' "$gate"
done
jq -r '.domains_due[]' "$gate" | while read -r step; do
    jq -e --argjson step "$step" '.stages[$step/10-1].ok' "$gate" >/dev/null
    jq -cn --argjson id "$step" '["stage",$id,4096]' |
        "$src" 5 "$@" |
        jq -ce --slurpfile p "$plan" --argjson id "$step" '
            ($p[0].stages[]|select(.id==$id)) as $s |
            select(.[2]==null and .[3][0][0]==$id and
              .[3][1:][:-10]==([($s.features[]|["delivers",.,true]),($s.requires[]|["depends",.,true])]) and
              .[3][-10:]==$s.checks) | [$id,$s.feature,.[1]]'
done
