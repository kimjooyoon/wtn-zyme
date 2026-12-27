set -eu
umask 077
test "$#" = 0
unset CDPATH ZIPOPT UNZIP UNZIPOPT
stage=$(mktemp -d "$PWD/.zyme-record-set.XXXXXXXX")
trap 'rm -r -- "$stage"' EXIT
trap 'exit 1' HUP INT TERM
ln -s "$PWD/ci" "$stage/ci"
cd "$stage"
mkdir payload tmp target target/debug
export TMPDIR="$stage/tmp" ZYME_SOURCE="$stage/target/debug/wtn-zyme-source"
rev=$(git --no-replace-objects rev-parse HEAD)
digest() {
    sum=$(shasum -a 256 <"$1")
    printf '%s\n' "${sum%% *}"
}
jq -nc --arg rev "$rev" '
    {id:1,full_name:"kimjooyoon/wtn-zyme"} as $repo |
    {id:7,run_attempt:2,status:"completed",conclusion:"success",event:"push",path:".github/workflows/0.yml",
     repository:$repo,head_repository:$repo,head_branch:"main",head_sha:$rev}' >meta
jq -c --arg rev "$rev" --slurpfile b ci/bulk.json '
    {v:1,ok:true,hold:[],limit:400,repo:(map({key:.[0],value:[.[2]]})|from_entries|.["wtn-zyme"]=[$rev]),
     edges:[range($b[0].vectors.accepted)|[tostring,"task_name","task/"+tostring]]}' ci/source.json >payload/62.json
jq -nc --arg graph "$(digest payload/62.json)" '
    {graph:$graph,sequence:[],current:[],backlog:[],completion:{batch:{remaining_percent_ge:30,
     minimum_remaining_percent:20,round:"ceil",extend:"family",tail:"active_checkpoint",exclude:"verified"}}}' >payload/plan.json
jq -c --arg plan "$(digest payload/plan.json)" '
    {graph,plan:$plan,run:7,attempt:2,ready:true,qualified:true,readiness:10,progress:0,verified:[],
     targets:0,done:0,batch:{action:"idle",mode:"idle",remaining:0,through:0,minimum:0,size:0,prepared:0,missing:0}}' payload/plan.json >gate
cp gate payload/gate.json
for file in resume octets recheck usage crash spans race; do
    file="proof/ledger/$file.smt2"
    jq -nc --arg f "$file" --arg sha "$(digest "../$file")" '[$f,$sha]'
done >models
jq -c --slurpfile m models --slurpfile b ci/bulk.json '
    {v:6,source:{graph,plan,run,attempt},batch,step:.next,execution:$b[0],promote:false,authority:[],
     models:$m[1:],linked:0,checks:[],tasks:[],restart:{model:$m[0][1],dispatch:false,promote:false,
     scopes:32,retained:1,cuts:[0,1,1,2,0,0,3]}}' gate >payload/checkpoint.json
for name in bundle stream; do jq -ce .gate "ci/$name.json" >"payload/$name-gate.json"; done
if git --no-replace-objects cat-file -e "$rev:ci/fixtures.json" 2>/dev/null; then
    jq -ce '{suite:.,overlap:{parallel_readers:256,before:256,pinned:256,racing:256,after_ack:256,torn_snapshot:0}}' ci/fixtures.json >payload/fixtures.json
fi
jq -ce .observed ci/resale.json >payload/resale.json
jq -ce .proof ci/resale.json >payload/resale-proof.json
cat >"$ZYME_SOURCE" <<'SH'
set -eu
test "$#" = 5
test "$1/$4/$5" = 8/7/2
cmp -s "$2" payload/62.json
cmp -s "$3" payload/plan.json
echo replay >>calls
cat gate
test ! -f replay.fail
SH
chmod 700 "$ZYME_SOURCE"
cat >probe <<'SH'
gh() {
    test "$#" = 2
    test "$1" = api
    case "$2" in
        repos/kimjooyoon/wtn-zyme/actions/runs/7) part=meta ;;
        repos/kimjooyoon/wtn-zyme/actions/runs/7/artifacts) part=list ;;
        repos/kimjooyoon/wtn-zyme/actions/artifacts/9/zip) part=archive.zip ;;
        *) exit 1 ;;
    esac
    echo "$part" >>calls
    cat "$part"
    test ! -f "$part.fail"
}
. ci/record.sh
SH
bind_archive() {
    jq -c --arg hash "$(digest archive.zip)" --argjson size "$(wc -c <archive.zip)" '
        {total_count:1,artifacts:[{id:9,name:"z5-z0-2",expired:false,size_in_bytes:$size,digest:("sha256:"+$hash),
          workflow_run:{id,head_sha,head_branch,repository_id:.repository.id,head_repository_id:.head_repository.id}}]}' meta >list
}
pack() {
    rm -f archive.zip
    (cd payload; zip -Xq ../archive.zip *.json)
    bind_archive
}
reject() {
    if sh probe 7 set "$@" >out 2>error; then exit 1; fi
    test ! -s out
    test -z "$(ls -A tmp)"
}
pack
for mode in sources plan checkpoint; do sh probe 7 "$mode" >"$mode"; done
: >calls
ZYME_SOURCE=/bin/false sh probe 7 set >out
printf '%s\n' meta list archive.zip replay | cmp - calls
jq -cse 'select(length==3)|{sources:.[0],plan:.[1],checkpoint:.[2]}' sources plan checkpoint >expected
cmp expected out
if sh probe 7 candidate >out 2>error; then exit 1; fi
cp meta main-meta
jq -c '.path=".github/workflows/2.yml"|.head_branch="native/check"' main-meta >meta
bind_archive
reject
sh probe 7 candidate >out
cmp expected out
mv main-meta meta
bind_archive
test -z "$(ls -A tmp)"
reject extra
for part in meta list archive.zip replay; do touch "$part.fail"; reject; rm "$part.fail"; done
cp list good
for edit in '.total_count+=1' '.artifacts+=.artifacts|.total_count+=1' '.artifacts[0].size_in_bytes+=1' \
    '.artifacts[0].digest="sha256:"+("0"*64)' '.artifacts[0].workflow_run.head_sha="f"*40' \
    '.artifacts[0].workflow_run.head_branch="other"' '.artifacts[0].name="z5-z0-1"'; do
    jq -c "$edit" good >list
    reject
done
: >payload/extra0.json
: >payload/extra1.json
pack
LC_ALL=C sed 's/extra1\.json/extra0.json/g' archive.zip >duplicate.zip
mv duplicate.zip archive.zip
test "$(unzip -Z1 archive.zip | grep -Fxc extra0.json)" = 2
bind_archive
reject
rm payload/extra0.json payload/extra1.json
for edit in '62 .repo.wtn[0]="0"*40' 'gate .ready=false' 'checkpoint .source.run+=1' 'stream-gate .proof.safety="sat"' \
    'resale .[3][0]+=1' 'resale .[5]="verified"' 'resale-proof .model="0"*64' 'resale-proof .dispatch=true'; do
    file=payload/${edit%% *}.json
    mv "$file" saved
    jq -c "${edit#* }" saved >"$file"
    if [ "$file" = payload/gate.json ]; then cp "$file" gate; fi
    pack
    reject
    mv saved "$file"
    cp payload/gate.json gate
done
