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
"$src" 8 "$graph" "$plan" "$run" "$attempt" >"$gate"
jq -ce --slurpfile p "$plan" '[$p[0].counts,$p[0].observed,.progress,.next,.stages[0].failed]' "$gate"
test "$status" = 0
jq -e --arg pin "$pin" '(.graph==$pin and .ready and .progress>=10 and .progress%10==0 and
  .run_stages==[range(10;.progress+1;10)] and .stages[0].ok and (.stages|length)==10)' "$gate" >/dev/null
jq -r '.run_stages[]' "$gate" | while read -r step; do
    jq -cn --argjson id "$step" '["stage",$id,4096]' |
        "$src" 5 "$graph" "$pin" |
        jq -ce --slurpfile p "$plan" --argjson id "$step" '
            ($p[0].stages[]|select(.id==$id)) as $s |
            select(.[2]==null and .[3][0][0]==$id and
              .[3][1:][:-10]==([($s.features[]|["delivers",.,true]),($s.requires[]|["depends",.,true])]) and
              .[3][-10:]==$s.checks) | [$id,$s.feature,.[1]]'
done
