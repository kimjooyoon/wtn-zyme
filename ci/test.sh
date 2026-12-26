set -eu
export ZYME="$PWD/${ZYME:-target/release/wtn-zyme}"
base=$PWD
d=$(mktemp -d "${TMPDIR:-/tmp}/zyme-test.XXXXXXXX")
trap 'rm -r "$d"' EXIT
cd "$d"
ln -s "$base/ci" ci
ln -s "$base/perf" perf
export GITHUB_JOB=z0 GITHUB_RUN_ID=11 GITHUB_STEP_SUMMARY=$d/summary
ZYME_PHASE='true' sh ci/observe.sh 32 compile
ZYME_PHASE='exit 19' sh ci/observe.sh 64 tests && exit 1 || test "$?" = 19
jq -se 'length==2 and .[1][2]==19 and all(.[];.[4]>0)' target/evidence/22.jsonl >/dev/null
sh ci/summary.sh >/dev/null
test ! -e target/history/last.json
grep -q 'failed tests' "$GITHUB_STEP_SUMMARY"
echo '[1,"aarch64-apple-darwin","host","15","rust",128,16384]' >target/evidence/21.json
printf '%s\n' '[32,"compile",0,200,52428800]' '[64,"tests",0,100,10485760]' >target/evidence/22.jsonl
echo '[5,false,[],[[0,1,1000000,2000000,1000,false],[0,4,9000000,10000000,1000,false],[0,3,4096,8192,1000,false]]]' >target/evidence/12.json
sh ci/summary.sh >/dev/null
test -s target/history/last.json
export GITHUB_RUN_ID=12
printf '%s\n' '[32,"compile",0,201,52428800]' '[64,"tests",0,110,104857600]' >target/evidence/22.jsonl
echo '[5,false,[],[[0,1,1000000,3000000,1000,false],[0,4,9000000,11000000,1000,false],[0,3,4096,8192,1000,false]]]' >target/evidence/12.json
sh ci/summary.sh >/dev/null
jq -e '.[1][0]=="11" and .[2][2]==[[[201,32],[110,64]],[[104857600,64],[52428800,32]],[[10,64],[1,32]],[[94371840,64]]]' target/evidence/23.json >/dev/null
grep -Fq '|tests|110|+10|100|+90|0|' "$GITHUB_STEP_SUMMARY"
grep -Fq '|setup_plus_run_ns|audit_after_every_credit|2000000|3000000|+1000000|' "$GITHUB_STEP_SUMMARY"
echo '[1,"aarch64-apple-darwin","other","15","rust",128,16384]' >target/evidence/21.json
sh ci/summary.sh >/dev/null
jq -e '.[1][0]==null and .[2][2][2]==[]' target/evidence/23.json >/dev/null
export GITHUB_ENV="$d/env"
sh ci/refs.sh check
grep -qx 'ZYME_REFS=miss' "$GITHUB_ENV"
for name in release oracle wtn wtn-scale wtn-mdm wtn-vpn; do cp "$ZYME" "target/refs/$name"; done
sh ci/refs.sh seal
sh ci/refs.sh check
test "$(tail -1 "$GITHUB_ENV")" = ZYME_REFS=hit
echo x >>target/refs/release
sh ci/refs.sh check 2>/dev/null
test "$(tail -1 "$GITHUB_ENV")" = ZYME_REFS=miss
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
(
    export GITHUB_REPOSITORY=x/y ZYME_HOST=auto GITHUB_REF=refs/heads/native/arm64
    gh() {
        case "$2" in
            */runs\?branch=native%2Farm64\&event=push\&per_page=10)
                jq -nc '{workflow_runs:[{id:12,path:".github/workflows/1.yml"},{id:8,path:".github/workflows/0.yml"},{id:9,path:".github/workflows/1.yml"}] |map(.+{created_at:(now-150|todateiso8601)})}' | jq -c "$4" ;;
            */runs/9/jobs\?*) jq -nc '{jobs:[{name:"z3",labels:["macos-15"],status:"queued",steps:[],created_at:(now-140|todateiso8601)}]}' ;;
            *) exit 1 ;;
        esac
    }
    . ci/route.sh
)
grep -qx 'reason=queue.9' "$GITHUB_OUTPUT"
for choice in ubuntu-24.04-arm macos-15; do
    ZYME_HOST=$choice sh ci/route.sh
    grep -qx "host=$choice" "$GITHUB_OUTPUT"
done
ZYME_HOST=unknown sh ci/route.sh && exit 1 || test "$?" = 2
echo '[1,"aarch64-unknown-linux-gnu","host","15","rust",128,16384]' >target/evidence/21.json
sh ci/summary.sh >/dev/null
jq -e '.[1][0]==null and .[2][2][2]==[]' target/evidence/23.json >/dev/null
grep -q 'GNU time' "$GITHUB_STEP_SUMMARY"
