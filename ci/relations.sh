set -eu
umask 077
out=${ZYME_EVIDENCE_DIR:-target/evidence}
z=${ZYME_CHECKER:-target/debug/wtn-zyme}
d=$(mktemp -d "${TMPDIR:-/tmp}/zyme-edges.XXXXXXXX")
trap 'rm -r "$d"' EXIT
spec="$d/spec"
jq -ces 'select(length==2 and (.[1]|keys)==["edits","expected","profiles","queue"]) | .[0]+.[1]' src/checks/reference.json ci/forecast.json >"$spec"
sha() { shasum -a 256 | cut -d' ' -f1; }
(
    cd ecosystem/equivalence/order
    shasum -a 256 received*.json | jq -Rsc 'split("\n") | map(select(length>0)|capture("^(?<value>[a-f0-9]{64})  (?<key>received[.a-z0-9]+json)$"))|from_entries' >"$d/pins"
    jq -nc --slurpfile pins "$d/pins" '
      [inputs|select(type=="object" and has("dag")) | {key:input_filename,value:.}] | from_entries as $docs |
      [$docs[]|select((.dag|type)=="string")|.base[0] as $file |
       if .dag==($file+"#dag") and ($docs[$file].dag|type)=="array" and $pins[0][$file]==.base[1] and (.base[1]|type)=="string"
       then [.v,"reuses",$docs[$file].v,.base[1]] else error("binding") end] | sort' received*.json >"$d/aliases"
)
jq -ces 'map(select(type=="object" and (.dag|type)=="array" and has("fields") and has("results"))) |
    sort_by(.v) | select((map(.v)|unique|length)==length)' ecosystem/equivalence/order/received*.json >"$d/jobs"
jq -c '.[]|[19,.dag]' "$d/jobs" | "$z" 0 >"$d/compiled"
jq -ces --slurpfile jobs "$d/jobs" -f ci/policy.jq "$d/compiled" >"$d/now"
if [ "${1:-}" = capture ]; then
    jq -c --slurpfile bindings "$d/aliases" --arg rev "$(git rev-parse HEAD)" '{v:1,source:$rev,compiler:$rev,measurements:.,bindings:$bindings[0],bindings_at:$rev}' "$d/now"
    exit 0
fi
test "$#" = 0
head=$(git rev-parse HEAD)
ZYME="$z" sh ci/arm.sh >"$d/host"
scope=$(cat ci/policy.jq src/checks/graph.json | sha)
profile=$(jq -cj --slurpfile job "$out/37.json" '[.,$job[0][2][2],$job[0][2][3]]' "$d/host" | sha)
jq -ces 'map(select(.[0]==160))|select(length==1 and .[0][1]=="test" and .[0][2]==0 and .[0][4]>0)|.[0][3:5]' "$out/22.jsonl" >"$d/resources"
jq -ce --slurpfile now "$d/now" --slurpfile resources "$d/resources" --slurpfile receipt "$out/37.json" --arg head "$head" --arg s "$scope" --arg h "$profile" '
    def graph($rows): [$rows[]|. as $p|range(4) as $i|[[500+$i,$p[0],$s],$p[1][$i]]];
    def suite($batch): [range(2) as $i | [[508+$i,160,$s],$batch[$i]]];
    def host($pair): [range(2) as $i | [[504+$i,160,$h],$pair[$i]]];
    def forecast($exceptions):
      . as $data |
      if (all($exceptions[]; . as $row | (length==5 and any($data[];.[0][0:2]==$row[0:2])))|not)
        or (($exceptions|map(.[0:2])|unique|length)!=($exceptions|length)) then error("scope") else
      map(. as $p|. + ([$exceptions[]|select(.[0:2]==$p[0][0:2])|.[2:5]][0]//[0,0,0])) end;
    select(.v==1 and ($receipt[0][2][1]==$head) and $receipt[0][3]=="passed") |
    [.profiles[]|select(.[0]==$h)] as $profiles | select(($profiles|length)<=1) |
    ($profiles[0]//null) as $base |
    .expected as $exceptions | ((graph(.measurements)+suite(.queue))|forecast($exceptions)) as $plan |
    {input:[62,1,($plan+(if $base==null then [] else (host($base[1])|forecast($base[2])) end)),
      (graph($now[0])+suite([($receipt|length),($receipt[0][2][3]|length)])+(if $base==null then [] else host($resources[0]) end))],
     resources:host($resources[0]),coverage:(if $base==null then "unpaired" else "paired" end)}' "$spec" >"$d/gate"
jq -c '.input' "$d/gate" | "$z" 0 >"$d/verdict"
jq -c --slurpfile now "$d/now" '.measurements[] | . as $old | [$now[0][]|select(.[0]==$old[0])][0] as $new | [62,2,$old[2],($new[2]//[])]' "$spec" | "$z" 0 >"$d/changes"
jq -ces --slurpfile bindings "$d/aliases" --slurpfile spec "$spec" --slurpfile plan "$d/gate" --slurpfile verdict "$d/verdict" --slurpfile host "$d/host" \
    --arg hash "$(sha <"$spec")" --arg rev "$head" --arg src "$(sha <"$d/jobs")" --arg projection "$(sha <"$d/compiled")" '
    select(length==($spec[0].measurements|length) and all(.[];.[0]==62) and $verdict[0][0]==62) |
    [to_entries[]|select(.value[1]!=0)|[$spec[0].measurements[.key][0],.value[1],.value[2],.value[3]]] as $edges |
    {v:1,source:[$spec[0].source,$spec[0].compiler,$rev,$hash,$src,$projection],
      host:$host[0],resources:$plan[0].resources,coverage:$plan[0].coverage,
      comparisons:$verdict[0],edges:$edges,expected:$spec[0].edits,bindings:$bindings[0],
      ok:($verdict[0][1]==true and $edges==$spec[0].edits and $bindings[0]==$spec[0].bindings)}' "$d/changes" >"$out/38.json"
jq -c '[.ok,.coverage,.resources,.edges,[.comparisons[3][]|select(.[1]!=0)]]' "$out/38.json"
jq -e '.ok' "$out/38.json" >/dev/null
printf '[62,7]\n' | "$z" 0 >"$d/selector"
"$z" 0 <"$d/selector" | jq -cej 'select(.[0]==19 and .[2]==8 and .[3]==[] and .[4]==0 and .[5]==[])|.[1]' >"$d/program"
jq -c '.choose[3][]|[62,6,.]' src/checks/graph.json | "$z" 0 >"$d/decisions"
jq -ces --arg head "$head" --arg program "$(jq -cj '.[1]' "$d/selector"|sha)" --arg bytes "$(sha <"$d/program")" --slurpfile config src/checks/graph.json \
    --slurpfile summary src/checks/confirmation.json '
    $config[0].choose[3] as $ids |
    [$summary[0][] as $c | $c.batch[4][] as $link |
      $link[4].metrics | keys[] | [$link[0],.,$c.source[1],$link[1]]] as $scopes |
    select(length==($ids|length) and ($scopes|length)>0 and
      all(.[]; .[0]==62 and (.[1]|map(.[0:2]))==($scopes|map(.[0:2])) and
        all(.[1][]; .[4]==0 or (.[4]==.[0] and .[5]==[])))) |
    {v:1,source:$head,program:$program,bytes:$bytes,scope:$scopes,
     metrics:[to_entries[]|[$ids[.key],(.value[1]|map(.[4:]))]]}' "$d/decisions" > "$out/43.json"
jq -c '[.program,(.scope|length),[.metrics[]|[.[0],(.[1]|map(select(.[0]!=0))|length)]]]' "$out/43.json"
