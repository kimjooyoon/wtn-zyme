set -eu
umask 077
z=${ZYME:-target/debug/wtn-zyme}
d=$(mktemp -d)
trap 'rm -r "$d"' EXIT
cp ci/supply.json "$d/binding"
jq -ce '.[0][0]' ci/references.json >"$d/21.json"
jq -ce '.[0]|[55,4,[.[0],.[1]],null]' ci/references.json | "$z" 0 >"$d/key"
jq -ce --slurpfile k "$d/key" '
   .[0]|.[2] as $files|[.[0],.[1]] as $scope|
   [55,5,$scope,[177,5167,$files],[$k[0][2],177,1952,2077,$files]]' ci/references.json >"$d/probe"
jq -ce '.,(.[3][1]=5676),(.[3][1]=5677),(.[4][0]="stale"),(.[4][4]|=reverse),
  (.[3][2]|=reverse),(.[4][3]=5168),(.[4]=null),(.[4][2]=176),(.[4][3]=1951),
  (.[4][1]=178),(.[2][0][2]="unknown")' "$d/probe" | "$z" 0 >"$d/variants"
jq -se 'length==12 and all(.[:2][];.[4] and .[3][3]==0 and .[5]==false) and
     all(.[2:][];.[0:2]==[55,5] and .[4]==false and .[3][3]!=0 and .[5]==false)' "$d/variants" >/dev/null
jq -ce '[55,4,.[2],[5200,5200,.[3][2]]]' "$d/probe" >"$d/after"
"$z" 0 <"$d/after" >"$d/answer"
jq -cne --slurpfile q "$d/probe" --slurpfile r "$d/variants" --slurpfile a "$d/after" --slurpfile b "$d/answer" '
    $q[0][3][2] as $files|
    {binary:$files[:2],selected:{binary:$files[2:]},
     references:{v:2,compiled:0,measurements_reused:0,lookup:$r[0][2:4],actual:[$a[0],$b[0]],recent:$q[0]}}' >"$d/good"
jq -ce '{binary:[.binary[1],.selected.binary[0]]}' "$d/good" >"$d/56.json"
cp "$d/good" "$d/55.json"
ZYME="$z" sh ci/references.sh replay "$d" >"$d/result"
jq -e '.renewed and .eligible and .reused==4 and .measurements_reused==0' "$d/result" >/dev/null
jq -ce '.references|.recent[:3]|.[1]=4|.+[null]' "$d/good" >"$d/missing"
"$z" 0 <"$d/missing" >"$d/none"
jq -ce --slurpfile q "$d/missing" --slurpfile a "$d/none" '
    .references|= (.recent=null|.compiled=4|.lookup=[$q[0],$a[0]])' "$d/good" >"$d/55.json"
ZYME="$z" sh ci/references.sh replay "$d" >"$d/result"
jq -e '(.renewed|not) and .compiled==4 and .reason==2' "$d/result" >/dev/null
for change in 'del(.references.recent)' '.references.recent[4][1]+=1' '.references.actual[0][3][2][0]="x"' '.references.recent[3][1]=5677' '.references.lookup[0][3][0]+=1' '.references.compiled=4' '.references.measurements_reused=1'; do
    jq -ce "$change" "$d/good" >"$d/55.json"
    if ZYME="$z" sh ci/references.sh replay "$d" >"$d/reject"; then exit 1; fi
done
jq -nce '{v:1,scope:"synthetic",ttl_s:3600,accepted:2,held:10,rejected:7,binaries:4,measurements_reused:0,dispatch:false}'
