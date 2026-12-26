set -eu
d=$(mktemp -d "${TMPDIR:-/tmp}/zyme-route.XXXXXXXX")
trap 'rm -r "$d"' EXIT
export GITHUB_RUN_ID=12 GITHUB_STEP_SUMMARY=$d/summary
route() {
    found=$(jq -nr --arg label "$1" --arg state "$2" --arg end "$3" --arg name "$4" --argjson lag "$5" '
      {jobs:[{name:"z1",labels:[$label],status:$state,conclusion:$end,runner_name:$name,
      created_at:((now-$lag)|todateiso8601),started_at:(if $name=="" then null else (now|todateiso8601) end),
      completed_at:(if $state=="completed" then (now|todateiso8601) else null end)}]}' | jq -er -f ci/route.jq)
    test "$found" = "$6"
}
route macos-15 completed cancelled "" 902 capacity
route macos-15 completed cancelled "" 20 empty
route macos-15 completed cancelled apple 902 empty
route macos-15 queued "" "" 121 queue
route macos-15 queued "" "" 10 empty
route macos-15 completed failure apple 1 acquired
route macos-15 completed success apple 180 queue
route ubuntu-24.04-arm completed success hosted 500 empty
export GITHUB_OUTPUT="$d/route"
(
    export GITHUB_REPOSITORY=x/y ZYME_HOST=auto GITHUB_REF=refs/heads/main
    gh() {
        case "$2" in
            */workflows/0.yml/runs\?*) jq -nc '[{id:7,created_at:(now-300|todateiso8601),conclusion:"cancelled"}]' ;;
            */runs/7/jobs\?*) jq -nc '{jobs:[{name:"z1",labels:["macos-15"],status:"completed",conclusion:"cancelled",runner_name:null,steps:[],created_at:(now-270|todateiso8601),completed_at:(now-10|todateiso8601)}]}' ;;
            *) exit 1 ;;
        esac
    }
    . ci/route.sh
)
grep -qx 'reason=capacity.7' "$GITHUB_OUTPUT"
check_route() {
    : >"$GITHUB_OUTPUT"
    : >"$d/requests"
    (
        export GITHUB_REPOSITORY=x/y ZYME_HOST=auto GITHUB_REF=refs/heads/native/$1
        gh() {
            printf '%s\n' "$2" >>"$d/requests"
            case "$2" in
                */runs\?event=push\&per_page=30)
                    jq -nc --arg sha "$sha" '{workflow_runs:[
                        [12,"check",2,"success"],[11,"arm64",1,"success"],[10,"check",1,"success"],
                        [9,"check",2,"failure"],[8,"check",2,"success","pull_request"],
                        [7,"arm64",2,"success"],[6,"check",2,"success"]
                    ] | map({id:.[0],head_branch:("native/"+.[1]),path:(".github/workflows/"+(.[2]|tostring)+".yml"),
                            conclusion:.[3],event:(.[4]//"push"),created_at:(now-150|todateiso8601),
                            head_sha:(if .[0]==6 then $sha else "b"*40 end)})}' | jq -c "$4" ;;
                */runs/11/jobs\?*) jq -nc '{jobs:[{name:"z0",labels:["ubuntu-24.04-arm"]}]}' ;;
                */runs/9/jobs\?*) jq -nc '{jobs:[{name:"z0",labels:["macos-15"],status:"queued",steps:[],created_at:(now-140|todateiso8601)}]}' ;;
                *) exit 1 ;;
            esac
        }
        . ci/route.sh
    )
    grep -qx 'reason=queue.9' "$GITHUB_OUTPUT"
    test "$(wc -l <"$d/requests")" -eq 3
}
sha=1234567890123456789012345678901234567890
check_route arm64
! grep -q 'verified=' "$GITHUB_OUTPUT" || exit 1
check_route check
grep -qx "verified=$sha" "$GITHUB_OUTPUT"
sha='invalid'
check_route check
! grep -q 'verified=' "$GITHUB_OUTPUT" || exit 1
for choice in ubuntu-24.04-arm macos-15; do
    ZYME_HOST=$choice sh ci/route.sh
    grep -qx "host=$choice" "$GITHUB_OUTPUT"
done
ZYME_HOST=unknown sh ci/route.sh && exit 1 || test "$?" = 2
