set -eu
umask 077
case "$1" in ''|*[!0-9]*) exit 2 ;; esac
mode=${2-}
if [ "$mode" = claim-profile ] || [ "$mode" = reconnect ]; then test "$#" = 2; set -- "$1" supply; fi
case "$mode" in plan|checkpoint) test "$#" = 2; set -- "$1" sources ;; esac
case "${2-}" in ''|author|approved|builds|view|reuse|supply|delivery|trial|sources|references) ;; *) exit 2 ;; esac
test "$#" -le 2
api=repos/kimjooyoon/wtn-zyme/actions
d=$(mktemp -d "${TMPDIR:-/tmp}/zyme-receipt.XXXXXXXX")
trap 'rm -r "$d"' EXIT
gh api "$api/runs/$1" | jq -ce --arg run "$1" '
  select((.id|tostring)==$run and .event=="push" and ((.head_branch=="native/check" and .path==".github/workflows/2.yml") or
    (.head_branch=="main" and .path==".github/workflows/0.yml") or
    (.head_branch=="native/codec" and .path==".github/workflows/6.yml") or
    (.head_branch=="native/confirm" and .path==".github/workflows/5.yml") or
    (.head_branch=="native/held" and .path==".github/workflows/4.yml")) and .conclusion=="success" and (.head_sha|test("^[a-f0-9]{40}$"))) |
  [.head_sha,.id,.run_attempt,.head_branch]' >"$d/run"
pair=1
case "${2-}" in supply|delivery|references)
    rev=$(jq -er '.[0]' "$d/run")
    git --no-replace-objects show "$rev:.github/workflows/0.yml" >"$d/flow"
    pair=$(jq -er '[.jobs|to_entries[]|select(.key=="z0" or .key=="z1") |
        .key[1:] as $i|.value.steps[] | select(.name=="recovery.pair" and .run=="sh ci/observe.sh 1095 recovery.pair") |
        $i] | select(length==1) | .[0]' "$d/flow")
    ;;
esac
gh api "$api/runs/$1/artifacts" | jq -ce --arg mode "${2-}" --arg pair "$pair" --slurpfile run "$d/run" '
  [.artifacts[]|select(.expired==false and .size_in_bytes<(if $mode=="sources" then 8388608 else 1048576 end) and
      (if $mode=="approved" or $mode=="builds" then $run[0][3]=="main" and (.name=="z5-z3-\($run[0][2])" or .name=="z5-l3-\($run[0][2])")
       elif $mode=="supply" or $mode=="delivery" or $mode=="references" then $run[0][3]=="main" and (.name=="z5-z\($pair)-\($run[0][2])" or .name=="z5-l\($pair)-\($run[0][2])")
       elif $mode=="view" or $mode=="reuse" then $run[0][3]=="main" and (.name=="z5-z2-\($run[0][2])" or .name=="z5-l2-\($run[0][2])")
       elif $run[0][3]=="native/held" then .name=="z5-held-\($run[0][2])"
       elif $run[0][3]=="native/confirm" then .name=="z5-confirm-\($run[0][2])"
       elif $run[0][3]=="native/codec" then .name=="z5-codec-\($run[0][2])"
       else (.name=="z5-z0-\($run[0][2])" or .name=="z5-l0-\($run[0][2])") end))] |
  select(length==1)|.[0]|[.id,.digest,.name]' >"$d/art"
id=$(jq -er '.[0]|numbers' "$d/art")
(
    if [ "${2-}" = sources ]; then ulimit -f 16384; else ulimit -f 4096; fi
    gh api "$api/artifacts/$id/zip" > "$d/a.zip"
    test "sha256:$(shasum -a 256 "$d/a.zip"|cut -d' ' -f1)" = "$(jq -er '.[1]' "$d/art")"
    if [ "${2-}" = sources ]; then
        test "$(jq -r '.[3]' "$d/run")" = main
        unzip -p "$d/a.zip" 62.json >"$d/62.json"
        if [ "$mode" = plan ] || [ "$mode" = checkpoint ]; then
            for name in plan.json gate.json; do unzip -p "$d/a.zip" "$name" >"$d/$name"; done
            if [ "$mode" = checkpoint ]; then unzip -p "$d/a.zip" checkpoint.json >"$d/checkpoint.json"; fi
            if jq -e 'has("observations")' "$d/gate.json" >/dev/null; then
                unzip -p "$d/a.zip" plan-observations.json >"$d/plan-observations.json"
            fi
        fi
        exit 0
    fi
    if [ "${2-}" = trial ]; then
        test "$(jq -r '.[3]' "$d/run")" = main
        for name in 53.json 54.json 58.json 22.jsonl; do unzip -p "$d/a.zip" "$name" >"$d/$name"; done
        exit 0
    fi
    if [ "${2-}" = delivery ]; then
        for name in 56.json 57.json 21.json 22.jsonl; do unzip -p "$d/a.zip" "$name" >"$d/$name"; done
        exit 0
    fi
    if [ "${2-}" = references ]; then
        for name in 55.json 56.json 57.json 21.json 22.jsonl; do unzip -p "$d/a.zip" "$name" >"$d/$name"; done
        exit 0
    fi
    if [ "${2-}" = supply ]; then
        for name in 55.json 21.json 22.jsonl; do unzip -p "$d/a.zip" "$name" >"$d/$name"; done
        if [ "$mode" = reconnect ]; then unzip -p "$d/a.zip" reconnect.json >"$d/reconnect.json"; fi
        if jq -e 'has("references")' "$d/55.json" >/dev/null; then unzip -p "$d/a.zip" 56.json >"$d/56.json"; fi
        exit 0
    fi
    if [ "${2-}" = reuse ]; then
        for name in 63.json 22.jsonl; do unzip -p "$d/a.zip" "$name" >"$d/$name"; done
        exit 0
    fi
    if [ "${2-}" = view ]; then
        for name in 7.json 8.json 12.json 21.json 31.json; do unzip -p "$d/a.zip" "$name" >"$d/$name"; done
        exit 0
    fi
    if [ "${2-}" = builds ]; then
        for name in 47.json 48.json 60.json 61.json 21.json 22.jsonl; do unzip -p "$d/a.zip" "$name" >"$d/$name"; done
        exit 0
    fi
    if [ "${2-}" = approved ]; then
        for name in 47.json 21.json 22.jsonl; do unzip -p "$d/a.zip" "$name" >"$d/$name"; done
        exit 0
    fi
    if [ "${2-}" = author ]; then
        rev=$(jq -er 'select(.[3]=="main" or .[3]=="native/check")|.[0]' "$d/run")
        set -- 45.json 46.json
        if git --no-replace-objects cat-file -e "$rev:ci/actions.sh" 2>/dev/null; then
            set -- "$@" 50.json
        fi
        if git --no-replace-objects cat-file -e "$rev:ci/trial-reads.json" 2>/dev/null; then
            set -- "$@" 54.json
        fi
        for name do unzip -p "$d/a.zip" "$name" >"$d/$name"; done
        exit 0
    fi
    case "$(jq -r '.[3]' "$d/run")" in
        native/held) set -- 39.json 22.jsonl ;;
        native/confirm) set -- 40.json 21.json 22.jsonl ;;
        native/codec) set -- 41.json 42.json 21.json 22.jsonl ;;
        native/check|main) set -- 37.json 38.json 22.jsonl ;;
        *) exit 1 ;;
    esac
    for name do unzip -p "$d/a.zip" "$name" >"$d/$name"; done
)
if [ "${2-}" = reuse ]; then
    rev=$(jq -er '.[0]' "$d/run")
    git --no-replace-objects show "$rev:ci/peers.json" >"$d/pins"
    if git --no-replace-objects cat-file -e "$rev:perf/reuse.json" 2>/dev/null; then
        git --no-replace-objects show "$rev:perf/reuse.json" >"$d/profile"
        cmp -s "$d/profile" perf/reuse.json
        jq -ce '.index.outsiders.series.raw | [62,11,.]' "$d/63.json" >"$d/request"
        "${ZYME:-target/release/wtn-zyme}" 0 <"$d/request" >"$d/decision"
    else
        : >"$d/decision"
        : >"$d/profile"
    fi
    if git --no-replace-objects cat-file -e "$rev:perf/probe.json" 2>/dev/null; then
        git --no-replace-objects show "$rev:perf/probe.json" >"$d/projection"
        cmp -s "$d/projection" perf/probe.json
        jq -ce '.probe.raw | [62,12,.]' "$d/63.json" >"$d/req2"
        "${ZYME:-target/release/wtn-zyme}" 0 <"$d/req2" >"$d/choice"
    else
        : >"$d/choice"
        : >"$d/projection"
    fi
    jq -nce --slurpfile run "$d/run" --slurpfile art "$d/art" --slurpfile trace "$d/22.jsonl" \
        --slurpfile projection "$d/projection" --slurpfile choice "$d/choice" \
        --slurpfile replay "$d/decision" --slurpfile profile "$d/profile" \
        --slurpfile obs "$d/63.json" --slurpfile pins "$d/pins" '
        def timing($n): (length==3 and .[0]==$n and all(.[]; type=="number" and .>0) and .[1]<=.[2]);
        def scoped:
            if $projection==[] then (has("probe")|not)
            else .probe as $p | $projection[0] as $spec |
              $spec.peer==.peer and $p.id==627 and $p.writes==0 and $p.oracle==$spec.oracle and
              $p.edge==$spec.edge and $p.decision[0]==632 and $choice==[[62,$p.decision]] and
              ($p.raw[1]|length)==4 and ($p.decision[1]|length)==4 and
              all($p.decision[1][]; .[1]==0 or (.[1]==627 and .[3]==[0,0,0]))
            end;
        def checked:
            if $profile==[] then (has("index")|not)
            else .index as $i | $i.outsiders as $x | $x.series as $s |
              $i.id==616 and $i.policies==31104 and $x.policies==432 and
              $x.outside==130 and $x.pages==[64,64,5] and $x.pick==[6,148,24] and
              ($i.compile|timing(72)) and ($i.fit|timing(1114)) and ($i.review|timing(1114)) and
              $profile[0].peer==.peer and $profile[0].order==$s.order and
              ($s.raw[2]|map([.[0],.[1],.[4]]))==$profile[0].witness and
              $s.decision[0]==624 and $replay==[[62,$s.decision]]
            end;
        ($trace|map(select(.[0]==1166 or .[1]=="reuse.fit"))) as $phase |
        $obs[0] as $o | $o.measurement as $m |
        select(($phase|length)==1 and $phase[0][:3]==[1166,"reuse.fit",0] and
            ($phase[0]|length)==5 and ($phase[0][3:]|all(.[];type=="number" and .>0)) and
            ($obs|length)==1 and $o.v==1 and $o.id==610 and $o.peer==$pins[0][0] and
            $o.writes==0 and $o.grant==false and $o.dispatch==false and $o.retry==false and
            $o.batches==1 and $o.ledgers==73 and $o.fixture==[93,148,24,6] and
            $o.columns==["cases","higher_margin","prefix_eligible","fit_eligible"] and
            $o.shapes==[[576,0,414,414],[576,227,259,322],[576,420,180,378]] and
            $o.cases==1728 and $o.subsets==442368 and $o.previews==1664 and $o.reviews==1114 and
            $m.unit==["n","p50_ns","p95_ns"] and $m.paired=="eligible_same_page_select_and_wtn_prepare" and
            ($m.exhaustive|timing($o.reviews)) and ($m.fit|timing($o.reviews)) and
            ($m.review|timing($o.reviews)) and ($m.unpaired_prefix|timing($o.cases)) and ($o|checked and scoped)) |
        {source:$run[0][:3],artifact:$art[0],phase:$phase[0],observed:$o}'
    exit
fi
if [ "${2-}" = sources ]; then
    rev=$(jq -er '.[0]' "$d/run")
    git --no-replace-objects show "$rev:ci/source.json" >"$d/pins"
    jq -se --slurpfile pins "$d/pins" --arg head "$rev" '
        length==1 and (.[0] | .repo as $r | .ok==true and .v==1 and .limit==400 and .hold==[] and
          ($r|length)==(1+($pins[0]|length)) and $r["wtn-zyme"][0]==$head and
          all($pins[0][]; $r[.[0]][0]==.[2]))' "$d/62.json" >/dev/null
    if [ "$mode" = plan ] || [ "$mode" = checkpoint ]; then
        src=${ZYME_SOURCE:-target/debug/wtn-zyme-source}
        set -- "$d/62.json" "$d/plan.json" "$1" "$(jq -er '.[2]' "$d/run")"
        if [ -f "$d/plan-observations.json" ]; then set -- "$@" "$d/plan-observations.json"; fi
        "$src" 8 "$@" >"$d/replay"
        cmp "$d/gate.json" "$d/replay"
        if [ "$mode" = checkpoint ]; then
            for name in resume octets recheck usage; do
                git --no-replace-objects show "$rev:proof/ledger/$name.smt2" >"$d/$name-model" 2>/dev/null || continue
                jq -cn --arg p "proof/ledger/$name.smt2" --arg sha "$(shasum -a 256 <"$d/$name-model"|cut -d' ' -f1)" '[$p,$sha]'
            done >"$d/model-keys"
            jq -cse --slurpfile run "$d/run" --slurpfile art "$d/art" --slurpfile gate "$d/gate.json" --slurpfile plan "$d/plan.json" --slurpfile gph "$d/62.json" --slurpfile models "$d/model-keys" '
                $gate[0] as $g | $g.thresholds[0] as $n |
                ($gph[0].edges|map(select(.[1]=="task_name" or .[1]=="checked_by"))|group_by(.[0])|map({key:.[0][0],value:.})|from_entries) as $links |
                select(length==1) | .[0] |
                select($g.qualified and .source==($g|{graph,plan,run,attempt}) and
                    .step==10 and .linked==$n and .authority==[] and .promote==false and
                    $models[0]==["proof/ledger/resume.smt2",.restart.model] and
                    (if .v==1 then ($models|map(.[0]))==["proof/ledger/resume.smt2","proof/ledger/usage.smt2"] and (has("models")|not)
                     else .v==2 and ($models|length)==4 and .models==$models[1:] end) and
                    all(.tasks[]; . as [$id,$name,$key,$files] | length==4 and ($key|test("^[a-f0-9]{64}$")) and
                        any($links[$id][]; .[1:]==["task_name","task/"+$name]) and ($files|length)>0 and
                        all($files[]; . as $path | ($path|startswith("wtn-zyme/tests/")) and any($links[$id][]; .[1:]==["checked_by",$path]))) and
                    (.tasks|map(.[0]))==$plan[0].sequence[:$n] and (.tasks|map(.[1])|unique|length)==$n and
                    .restart.dispatch==false and .restart.promote==false and .restart.scopes==32 and
                    .restart.retained==1 and .restart.cuts==[0,1,1,2,0,0,3]) |
                {source:$run[0][:3],artifact:$art[0],checkpoint:.,progress:$g.progress,verified:$g.verified}' "$d/checkpoint.json"
            exit 0
        fi
        jq -ce --slurpfile run "$d/run" --slurpfile art "$d/art" --slurpfile gate "$d/gate.json" '
            select($gate[0].ready and ($gate[0].readiness//$gate[0].progress)>=10) |
            {source:$run[0][:3],artifact:$art[0],plan:.,gate:$gate[0]}' "$d/plan.json"
        exit 0
    fi
    cat "$d/62.json"
    exit 0
fi
if [ "${2-}" = trial ]; then
    rev=$(jq -er '.[0]' "$d/run")
    git --no-replace-objects show "$rev:src/agent/context/tasks/catalog.json" >"$d/catalog"
    if git --no-replace-objects cat-file -e "$rev:examples/trial-frames.rs" 2>/dev/null; then
        jq -ce '.frames' "$d/58.json" >"$d/frames"
        jq -ce -f ci/trial-frames.jq "$d/frames" >/dev/null
    else
        jq -e 'has("frames")|not' "$d/58.json" >/dev/null
    fi
    jq -nce --slurpfile run "$d/run" --slurpfile art "$d/art" --slurpfile phase "$d/22.jsonl" \
        --slurpfile catalog "$d/catalog" --slurpfile trial "$d/53.json" --slurpfile reads "$d/54.json" --slurpfile grid "$d/58.json" '
        $catalog[0].capabilities as $ids | ($catalog[0].verdicts|length) as $v | (($ids|length)+1) as $c |
        $grid[0].each as $g | [$phase[]|select(.[0]==160)] as $test |
        select(($test|length)==1 and $test[0][:3]==[160,"test",0] and
          ([$trial,$reads,$grid]|all(length==1)) and $reads[0].ok==true and $reads[0].projection[2]=="trial" and
          $trial[0][0]=="session" and $trial[0][2:]==[($v*$c),$v,$ids,($ids|map($v))] and
          $grid[0].v==1 and $grid[0].protocols==["2025-03-26","2025-06-18","2025-11-25"] and
          $g.accepted==4+$v*$c and $g.accepted+$g.rejected==5*2*($v+1)*($c+1) and
          [$g.negative,$g.lexical,$g.session,$g.verdict_only]==[17,4,1,$v] and
          (if ($catalog[0].catalog|any(.[];.[0]=="trial_live")) then
              $g.live=={extra_B:60,extra_calls:0,tag:([1]+$grid[0].frames.lf_B)}
           else ($g|has("live")|not) end) and
          $g.schema_B>0 and $g.list_B>$g.schema_B) |
        {v:1,source:$run[0][:3],artifact:$art[0],phase:$test[0],read_set:$reads[0].digest,record:$grid[0]}'
    exit
fi
if [ "${2-}" = references ]; then
    rev=$(jq -er '.[0]' "$d/run")
    git --no-replace-objects show "$rev:ci/supply.json" >"$d/binding"
    jq -se 'map(select(.[:3]==[1095,"recovery.pair",0]))|length==1' "$d/22.jsonl" >/dev/null
    sh ci/delivery.sh "$d" >"$d/replay"
    cmp -s "$d/57.json" "$d/replay"
    sh ci/supply.sh replay "$d" >"$d/receipt"
    jq -nce --slurpfile r "$d/receipt" --slurpfile a "$d/55.json" --slurpfile b "$d/56.json" '
        $r[0] as $r|$r.peer as $p|$a[0].binary as $x|$b[0].binary as $y|$r.selected.binary as $z|
        select(($r.references==null or $r.references.compiled==4) and
          $r.source[0] and $r.artifact[0] and $p.delivery==$b[0].peer and
          $p.source[1]==$p.delivery.source[0] and $p.delivery.source[1]==$p.selected.source[0] and
          ($x|length)==2 and ($y|length)==2 and ($z|length)==2 and $x[1]==$y[0] and $y[1]==$z[0] and
          $z[1]==$r.inputs.binary and $r.quotes.binary[0][1]==$z[1])|
        [$r.source,$r.artifact,$r.host,[$p.repo,($p.source+$p.delivery.source[1:]+$p.selected.source[1:]),$p.lock,$p.selected.lock],($x+$z)]'
    exit
fi
if [ "${2-}" = delivery ]; then
    rev=$(jq -er '.[0]' "$d/run")
    git --no-replace-objects show "$rev:ci/supply.json" >"$d/binding"
    jq -se 'map(select(.[:3]==[1095,"recovery.pair",0]))|length==1' "$d/22.jsonl" >/dev/null
    sh ci/delivery.sh "$d" >"$d/replay"
    cmp -s "$d/57.json" "$d/replay"
    jq -ce --slurpfile run "$d/run" --slurpfile art "$d/art" '.+{source:$run[0][:3],artifact:$art[0]}' "$d/replay"
    exit
fi
if [ "${2-}" = supply ]; then
    rev=$(jq -er '.[0]' "$d/run")
    git --no-replace-objects show "$rev:ci/supply.json" >"$d/binding"
    jq -se 'map(select(.[:3]==[1095,"recovery.pair",0]))|length==1' "$d/22.jsonl" >/dev/null
    if [ "$mode" = reconnect ]; then
        git --no-replace-objects show "$rev:proof/ledger/Recovery.smt2" >"$d/model"
        cmp "$d/model" proof/ledger/Recovery.smt2
        binary=$(jq -er --slurpfile b "$d/binding" 'select(.peer==$b[0] and .selected.binary[1]==.inputs.binary)|.selected.binary[1]' "$d/55.json")
        sh ci/reconnect.sh "$d/reconnect.json" "$binary" >"$d/checked"
        if git --no-replace-objects cat-file -e "$rev:proof/ledger/Payout.smt2" 2>/dev/null; then
            git --no-replace-objects show "$rev:proof/ledger/Payout.smt2" >"$d/payout-model"
            cmp "$d/payout-model" proof/ledger/Payout.smt2
            sh ci/payout.sh "$d/reconnect.json" >"$d/views"
        else
            jq -n 'null' >"$d/views"
        fi
        if git --no-replace-objects cat-file -e "$rev:proof/ledger/Fence.smt2" 2>/dev/null; then
            git --no-replace-objects show "$rev:proof/ledger/Fence.smt2" >"$d/fence-model"
            cmp "$d/fence-model" proof/ledger/Fence.smt2
            sh ci/fence.sh "$d/reconnect.json" >"$d/fence"
        else
            jq -n 'null' >"$d/fence"
        fi
        if git --no-replace-objects cat-file -e "$rev:proof/ledger/Visibility.smt2" 2>/dev/null; then
            git --no-replace-objects show "$rev:proof/ledger/Visibility.smt2" >"$d/visibility-model"
            cmp "$d/visibility-model" proof/ledger/Visibility.smt2
            sh ci/visibility.sh "$d/reconnect.json" >"$d/visibility"
        else
            jq -n 'null' >"$d/visibility"
        fi
        jq -ce --slurpfile r "$d/run" --slurpfile a "$d/art" --slurpfile b "$d/binding" --slurpfile cpu "$d/21.json" --slurpfile views "$d/views" --slurpfile fence "$d/fence" --slurpfile visibility "$d/visibility" '
            .+{source:$r[0][:3],artifact:$a[0],reference:$b[0].selected.source[1],host:$cpu[0],payout:$views[0],fence:$fence[0],visibility:$visibility[0]}' "$d/checked"
    elif [ "$mode" = claim-profile ]; then
        sh ci/supply.sh replay "$d" >"$d/receipt"
        sh ci/claim-profile.sh emit "$d"
    else
        sh ci/supply.sh replay "$d"
    fi
    exit
fi
if [ "${2-}" = view ]; then
    sh ci/view.sh "$d"
    exit
fi
if [ "${2-}" = builds ]; then
    rev=$(jq -er '.[0]' "$d/run")
    git --no-replace-objects show "$rev:ecosystem/equivalence/order/received.approved.cases.json" >"$d/v2"
    git --no-replace-objects show "$rev:ecosystem/equivalence/current.json" >"$d/v1"
    jq -cse --slurpfile v2 "$d/v2" --slurpfile v1 "$d/v1" -f ci/receipt.jq \
        "$d/47.json" "$d/48.json" "$d/60.json" "$d/61.json" >"$d/builds"
    jq -ce --slurpfile run "$d/run" --slurpfile art "$d/art" --slurpfile host "$d/21.json" --slurpfile raw "$d/22.jsonl" '
        [$raw[]|select(.[0]==1187 or .[0]==1188)] as $phases |
        select(($host|length)==1 and ($phases|map(.[:3]))==[[1187,"receipt.v2",0],[1188,"receipt.v1",0]] and
            ($phases|all(length==5 and (.[3:]|all(type=="number" and .>0))))) |
        .+{source:$run[0][:3],artifact:$art[0],host:$host[0],phases:$phases}' "$d/builds"
    exit
fi
if [ "${2-}" = approved ]; then
    rev=$(jq -er '.[0]' "$d/run")
    for spec in approved approved.cases; do
        git --no-replace-objects show "$rev:ecosystem/equivalence/order/received.$spec.json" >"$d/$spec"
    done
    jq -cse --slurpfile profile "$d/approved.cases" --arg link "$(jq -cj '.confirmation|.metrics[0] as $m|[.session,.series,$m.pair,$m.size,$m.raw,$m.full]' "$d/47.json"|shasum -a 256|cut -d' ' -f1)" \
        --arg policy "$(shasum -a 256 <"$d/approved"|cut -d' ' -f1)" --arg cases "$(shasum -a 256 <"$d/approved.cases"|cut -d' ' -f1)" \
        --arg wtn "$(jq -er .loaded[0] "$d/47.json")" --arg zyme "$(jq -er .loaded[1] "$d/47.json")" \
        -f ecosystem/equivalence/approved.jq "$d/47.json" >"$d/replay"
    jq -nce --slurpfile run "$d/run" --slurpfile artifact "$d/art" --slurpfile event "$d/47.json" \
        --slurpfile replay "$d/replay" --slurpfile raw "$d/22.jsonl" --slurpfile host "$d/21.json" '
        [$raw[] |select(.[0]==1187)] as $phase |
        select($event==$replay and ($event|length)==1 and ($host|length)==1 and ($phase|length)==1 and
            $phase[0][:3]==[1187,"receipt.v2",0]) |
        {v:1,source:$run[0][:3],artifact:$artifact[0],host:$host[0],phase:$phase[0],record:$event[0]}'
    exit
fi
if [ "${2-}" = author ]; then
    sh ci/witness.sh "$d"
    exit
fi
if [ -s "$d/42.json" ]; then
    rev=$(jq -er '.[0]' "$d/run")
    for name in decoder scope; do
        git --no-replace-objects show "$rev:proof/induction/repack/$name.json" >"$d/$name"
    done
    jq -nce --slurpfile run "$d/run" --slurpfile zip "$d/art" --slurpfile report "$d/41.json" \
        --slurpfile proof "$d/42.json" --slurpfile spec "$d/decoder" --slurpfile adapter "$d/scope" \
        --slurpfile raw "$d/22.jsonl" --slurpfile host "$d/21.json" '
      $report[0] as $r | $proof[0] as $v | $spec[0] as $s |
      select(([$report,$proof,$spec,$adapter,$host,$raw]|all(length==1)) and $r.ok==true and
        $raw[0][:3]==[1282,"codec",0] and $v[0]==$run[0][0] and $v[1]==$adapter[0].host.current and
        ($r|del(.ok,.kernel,.settled,.evidence))==$s.expected and
        $r.settled==($s.settled|.+{cases:(.ids|length),location:null}|del(.ids,.locations)) and
        $v[3:]==[$r.checked,$r.settled.receipt_set,$r.kernel,$r.settled.cases,$r.settled.pins_rejected] and
        $r.kernel.rejected==($s.kernel.reject|length)) |
      {v:1,source:$run[0][:3],artifact:$zip[0],host:$host[0],receipt:$v[4],producer:$v[1:4],
       group:$s.settled.ids,links:[["kernel",$v[5]],["rejected_pins",$v[7]],["calls",$r.calls],["stores",$r.settled.stores]],
       coverage:"unpaired",observed:[range(2) as $i|[[504+$i,1282,$v[4]],$raw[0][3+$i]]],
       edges:[$s.settled.locations[]|[.[0],(if .[2]==0 then "committed" else "refused" end),.[1],.[3]]]}'
    exit
fi
if [ -s "$d/40.json" ]; then
    jq -nce --slurpfile run "$d/run" --slurpfile zip "$d/art" --slurpfile batch "$d/40.json" \
        --slurpfile raw "$d/22.jsonl" --slurpfile host "$d/21.json" '
      $batch[0] as $b | select(($batch|length)==1 and ($raw|length)==1 and ($host|length)==1 and
        $raw[0][:3]==[1281,"confirm",0] and $b[0]==62 and $b[3]=="passed" and $b[2][0]==3 and
        $b[2][1]==$run[0][0] and ($b[4]|map(.[0]))==$b[2][3] and
        ($b[4]|map(.[2:4])|unique|length)==1 and
        ([$b[2][3],($b[4]|map(.[4].metrics|length))] | .==[[22,23],[2,3]] or .==[[24],[2]] or .==[[25],[2]])) |
      {v:1,source:$run[0][:3],artifact:$zip[0],host:$host[0],batch:$b,phase:$raw[0]}'
    exit
fi
if [ -s "$d/39.json" ]; then
    jq -nce --slurpfile run "$d/run" --slurpfile zip "$d/art" --slurpfile batch "$d/39.json" --slurpfile raw "$d/22.jsonl" '
      $batch[0] as $b | select(($batch|length)==1 and ($raw|length)==1 and $raw[0][:3]==[1280,"held",0] and
        $b[0]==62 and $b[3]=="passed" and $b[2][0]==2 and $b[2][1]==$run[0][0] and $b[2][3]==[20,21] and
        ($b[4]|map(.[0]))==[20,21] and $b[4][0][2:]==$b[4][1][2:]) |
      {v:1,source:$run[0][:3],artifact:$zip[0],host:null,receipt:$b[1],producer:$b[4][0][2:],
       group:$b[2][3],links:$b[2][4],coverage:"unpaired",observed:[range(2) as $i|[[504+$i,1280,$b[1]],$raw[0][3+$i]]],
       edges:[$b[4][]|[.[0],"verified_at",.[1]]]}'
    exit
fi
jq -nce --slurpfile run "$d/run" --slurpfile zip "$d/art" --slurpfile ticket "$d/37.json" \
 --slurpfile data "$d/38.json" --slurpfile raw "$d/22.jsonl" '
 ($raw|map(select(.[0]==160))) as $raw |
 select(($ticket|length)==1 and ($data|length)==1 and ($raw|length)==1) |
 $data[0] as $g | $ticket[0] as $t | $run[0][0] as $rev |
 select($t[0]==62 and $t[3]=="passed" and $t[2][1]==$rev and $g.source[2]==$rev and $g.ok==true and
        $g.comparisons[1]==true and $raw[0][:3]==[160,"test",0] and
        ($g.resources|map(.[0][0]))==[504,505] and ($g.resources|map(.[1]))==$raw[0][3:5]) |
 {v:1,source:$run[0][:3],artifact:$zip[0],host:$g.host,receipt:$t[1],producer:$g.source[3:],
  group:$t[2][3],links:$t[2][4],coverage:$g.coverage,observed:$g.resources,edges:$g.edges}'
