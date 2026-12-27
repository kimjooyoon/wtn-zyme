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
jq -L ci -ce --slurpfile p "$plan" 'include "batch"; . as $g |
  checkpoint_ids($p[0];$g) as $ids | select(.batch!=null) | [.batch,($ids|length)]' "$gate"
jq -e --arg pin "$pin" --slurpfile p "$plan" '
  $p[0] as $p | .targets as $n | . as $g | ($g.progress / 10) as $k |
  (if $k==0 then 0 else $g.thresholds[$k-1] end) as $base |
  (.graph==$pin and .ready and .qualified and .readiness>=10 and .progress%10==0 and
  .targets==($p.backlog|length) and .targets==(.states|add) and .targets>0 and
  $p.completion.strict_drop_bp_exclusive==300 and
  .thresholds==[range(1;11)|(. * $n / 10 | ceil)] and
  ($p.sequence[:$base]-$g.verified)==[] and
  (if $k==10 then $g.window==null and $g.needed==null and $g.done==$n and $g.outside==0
   else $g.thresholds[$k] as $end | $p.sequence[$base:$end] as $batch |
     $g.window.ranks==[($base+1),$end] and
     $g.window.planned==(($batch-$p.current)|length) and
     $g.needed==(($batch-$g.verified)|length) and $g.needed>0 and
     $g.needed==$g.window.planned+$g.window.in_progress and
     $g.window.done+$g.needed==($batch|length) and
     $g.window.done+$base+$g.outside==$g.done end) and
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
    printf '%s\n' '["counts"]' '["milestones"]' '["checkpoint"]' '["next"]' '["batch"]' '["batch","items"]' '["batch","missing"]' |
        "$src" 5 "$@" | jq -se --slurpfile g "$gate" --slurpfile p "$plan" '
        $g[0] as $gate | .[0][3][0] as $n | .[1][3][0] as $m |
        length==7 and .[4][3][0]==$gate.batch and .[5][1]==$gate.batch.size and .[6][1]==$gate.batch.missing and
        $gate.states==($n|{planned,in_progress,done}) and
        ($m|to_entries|all(.[]; $gate[.key]==.value)) and
        (if $gate.next==null then .[2][1]==0 and .[3][1]==0
         else $gate.window.ranks as [$a,$b] |
          .[2][1]==($b-$a+1) and .[2][3][0][0]==$p[0].sequence[$a-1] and
          .[3][3][0] as $r | ($p[0].sequence[($a-1):$b] | index($r[1])!=null)
         end)' >/dev/null
fi
jq -r '.run_stages[]' "$gate" | while read -r step; do
    jq -ce --argjson step "$step" --slurpfile p "$plan" '
        . as $g | .thresholds[$step/10-1] as $cut |
        select(.done>=$cut and (.verified|length)==.done and
          ($p[0].sequence[:$cut]-.verified)==[] and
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
