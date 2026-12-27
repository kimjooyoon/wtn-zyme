set -eu
d=$1
rev=$2
printf 'null\n' >"$d/fixtures"
if git --no-replace-objects cat-file -e "$rev:ci/fixtures.json" 2>/dev/null; then
    sh ci/fixtures.sh replay "$d" >"$d/fixtures"
fi
printf 'null\n' >"$d/expected"
vectors=''
if git --no-replace-objects cat-file -e "$rev:ci/bulk.sh" 2>/dev/null; then
    git --no-replace-objects show "$rev:ci/bulk.json" >"$d/expected"
    git --no-replace-objects show "$rev:ci/vectors.jsonl" >"$d/cases"
    vectors=$(shasum -a 256 <"$d/cases"|cut -d' ' -f1)
fi
for name in resume octets recheck usage crash spans race; do
    git --no-replace-objects show "$rev:proof/ledger/$name.smt2" >"$d/$name-model" 2>/dev/null || continue
    jq -cn --arg p "proof/ledger/$name.smt2" --arg sha "$(shasum -a 256 <"$d/$name-model"|cut -d' ' -f1)" '[$p,$sha]'
done >"$d/model-keys"
printf 'null\n' >"$d/bundle-controls"
if git --no-replace-objects cat-file -e "$rev:ci/bundle.json" 2>/dev/null; then
    git --no-replace-objects show "$rev:ci/bundle.json" >"$d/bundle-spec"
    git --no-replace-objects show "$rev:proof/ledger/bundle.smt2" >"$d/bundle-model"
    (ulimit -f 256; unzip -p "$d/a.zip" bundle-gate.json >"$d/bundle-gate")
    jq -cse --slurpfile s "$d/bundle-spec" --arg h "$(shasum -a 256 <"$d/bundle-model"|cut -d' ' -f1)" --arg v "$vectors" '
        select(.==[$s[0].gate] and .[0].proof.model==$h and .[0].proof.safety=="unsat" and
            .[0].matrix.vectors==$v and .[0].matrix.dispatch==false and .[0].matrix.retry==false) | .[0]' "$d/bundle-gate" >"$d/bundle-controls"
fi
printf 'null\n' >"$d/stream-controls"
if git --no-replace-objects cat-file -e "$rev:ci/stream.json" 2>/dev/null; then
    git --no-replace-objects show "$rev:ci/stream.json" >"$d/stream-spec"
    git --no-replace-objects show "$rev:proof/ledger/stream.smt2" >"$d/stream-model"
    (ulimit -f 256; unzip -p "$d/a.zip" stream-gate.json >"$d/stream-gate")
    jq -cse --slurpfile s "$d/stream-spec" --slurpfile b "$d/bundle-controls" --arg h "$(shasum -a 256 <"$d/stream-model"|cut -d' ' -f1)" '
        select(.==[$s[0].gate] and .[0].proof.model==$h and .[0].proof.safety=="unsat" and
            .[0].proof.eager==$b[0].proof.model and .[0].matrix.tasks==$b[0].matrix.tasks and
            .[0].renew.measurements_reused==0 and .[0].matrix.dispatch==false) | .[0]' "$d/stream-gate" >"$d/stream-controls"
fi
jq -L ci -cse --slurpfile run "$d/run" --slurpfile art "$d/art" --slurpfile gate "$d/gate.json" --slurpfile plan "$d/plan.json" --slurpfile gph "$d/62.json" --slurpfile models "$d/model-keys" \
    --slurpfile stream "$d/stream-controls" --slurpfile suite "$d/fixtures" \
    --slurpfile expected "$d/expected" --slurpfile controls "$d/bundle-controls" --arg vectors "$vectors" '
    include "batch";
    $gate[0] as $g | checkpoint_ids($plan[0];$g) as $ids | ($ids|length) as $n |
    ($gph[0].edges|map(select(.[1]=="task_name" or .[1]=="checked_by"))|group_by(.[0])|map({key:.[0][0],value:.})|from_entries) as $links |
    select(length==1) | .[0] |
    select($g.qualified and .source==($g|{graph,plan,run,attempt}) and
        .linked==$n and .authority==[] and .promote==false and
        (if $vectors!="" then [.execution]==$expected and
            (if ($models|length)>=6 then
                (if ($models|length)==7 then .v==6 and .execution.v==3 and
                   .execution.race.model==$models[6][1] and .execution.race.refinement=="unsat" and
                   .execution.race.safety=="unsat" and .execution.race.schedules>=1024 and
                   .execution.original.append.source==$gph[0].repo.wtn[0] and
                   .execution.original.append.retry==false and .execution.original.append.dispatch==false
                 else .v==5 and .execution.v==2 end) and
                .execution.spans.model==$models[5][1] and .execution.spans.refinement=="unsat"
             else .v==4 and .execution.v==1 end) and
            .execution.original.source==$gph[0].repo.wtn[0] and
            .execution.vectors.hashes.vectors==$vectors and
            .execution.vectors.accepted==([$gph[0].edges[]|select(.[1]=="task_name")]|length) and
            .execution.vectors.accepted>=.linked and .execution.vectors.rejected==.execution.vectors.accepted and
            .execution.crash.model==$models[4][1] and .execution.crash.safety=="unsat" and
            .execution.crash.refinement=="unsat" and
            $run[0][:3]==[$gph[0].repo["wtn-zyme"][0],.source.run,.source.attempt]
         else .v<=3 and (has("execution")|not) end) and
        (if $g.batch!=null then (.v>=3 and .v<=6) and .batch==$g.batch and .step==$g.next and
          .checks==([.tasks[][3][]]|unique) else .v<=2 and .step==10 and (has("batch")|not) end) and
        $models[0]==["proof/ledger/resume.smt2",.restart.model] and
        (if .v==1 then ($models|map(.[0]))==["proof/ledger/resume.smt2","proof/ledger/usage.smt2"] and (has("models")|not)
         else (.v>=2 and .v<=6) and ($models|length)==([4,.v+1]|max) and .models==$models[1:] end) and
        all(.tasks[]; . as [$id,$name,$key,$files] | length==4 and ($key|test("^[a-f0-9]{64}$")) and
            any($links[$id][]; .[1:]==["task_name","task/"+$name]) and ($files|length)>0 and
            all($files[]; . as $path | ($path|startswith("wtn-zyme/tests/")) and any($links[$id][]; .[1:]==["checked_by",$path]))) and
        (.tasks|map(.[0]))==$ids and (.tasks|map(.[1])|unique|length)==$n and
        .restart.dispatch==false and .restart.promote==false and .restart.scopes==32 and
        .restart.retained==1 and .restart.cuts==[0,1,1,2,0,0,3]) |
    {source:$run[0][:3],artifact:$art[0],checkpoint:.,progress:$g.progress,verified:$g.verified} |
    (if $suite==[null] then . else .+{fixtures:$suite[0]} end) |
    (if $controls==[null] then . else .+{bundle_gate:$controls[0]} end) |
    if $stream==[null] then . else .+{stream_gate:$stream[0]} end' "$d/checkpoint.json"
