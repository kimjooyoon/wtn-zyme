record_set_size() {
    jq -er --slurpfile meta "$d/meta" --argjson id "$1" '
        $meta[0] as $r |
        select(.total_count==(.artifacts|length) and
          (.artifacts|type=="array" and (map(.id)|unique|length)==length)) |
        .artifacts[] | select(.id==$id and (.id|.>0 and floor==. and .<=9007199254740991) and
          (.digest|test("^sha256:[a-f0-9]{64}\\z")) and
          .workflow_run.id==$r.id and .workflow_run.head_sha==$r.head_sha and
          .workflow_run.head_branch==$r.head_branch and .workflow_run.repository_id==$r.repository.id and
          .workflow_run.head_repository_id==$r.head_repository.id) |
        .size_in_bytes | numbers | select(.>0 and floor==.)' "$d/list"
}

extract_record_sources() {
    if [ "$mode" = set ]; then
        test "$(wc -c <"$d/a.zip")" -eq "$size"
        unzip -Z1 "$d/a.zip" >"$d/names"
        LC_ALL=C awk '!/^[a-zA-Z0-9][a-zA-Z0-9_.-]*$/ || seen[$0]++ {exit 1}' "$d/names"
    fi
    test "$(jq -r '.[3]' "$d/run")" = "$branch"
    unzip -p "$d/a.zip" 62.json >"$d/62.json"
    if [ "$mode" != sources ] && [ "$mode" != external ]; then
        for name in plan.json gate.json; do unzip -p "$d/a.zip" "$name" >"$d/$name"; done
        if [ "$mode" != plan ]; then unzip -p "$d/a.zip" checkpoint.json >"$d/checkpoint.json"; fi
        if jq -e 'has("observations")' "$d/gate.json" >/dev/null; then
            unzip -p "$d/a.zip" plan-observations.json >"$d/plan-observations.json"
        elif [ "$mode" = set ]; then
            awk '$0=="plan-observations.json" {exit 1}' "$d/names"
        fi
    fi
}

emit_record_sources() {
    rev=$(jq -er '.[0]' "$d/run")
    git --no-replace-objects show "$rev:ci/source.json" >"$d/pins"
    jq -se --slurpfile pins "$d/pins" --arg head "$rev" '
        length==1 and (.[0] | .repo as $r | .ok==true and .v==1 and .limit==400 and .hold==[] and
          ($r|length)==(1+($pins[0]|length)) and $r["wtn-zyme"][0]==$head and
          all($pins[0][]; $r[.[0]][0]==.[2]))' "$d/62.json" >/dev/null
    if [ "$mode" = sources ]; then cat "$d/62.json"; return; fi
    if [ "$mode" = external ]; then sh ci/external.sh replay "$d" "$rev"; return; fi
    if [ "$mode" = set ] && git --no-replace-objects cat-file -e "$rev:ci/resale-proof.sh" 2>/dev/null; then
        (
            ulimit -f 128
            for name in resale.json resale-proof.json; do unzip -p "$d/a.zip" "$name" >"$d/$name"; done
        )
        sh ci/resale-record.sh "$d" "$rev"
    fi
    src=${ZYME_SOURCE:-target/debug/wtn-zyme-source}
    set -- "$d/62.json" "$d/plan.json" "$1" "$(jq -er '.[2]' "$d/run")"
    if [ -f "$d/plan-observations.json" ]; then set -- "$@" "$d/plan-observations.json"; fi
    "$src" 8 "$@" >"$d/replay"
    cmp -s "$d/gate.json" "$d/replay"
    if [ "$mode" != checkpoint ]; then
        jq -ce --slurpfile run "$d/run" --slurpfile art "$d/art" --slurpfile gate "$d/gate.json" '
            select($gate[0].ready and ($gate[0].readiness//$gate[0].progress)>=10) |
            {source:$run[0][:3],artifact:$art[0],plan:.,gate:$gate[0]}' "$d/plan.json" >"$d/plan"
        if [ "$mode" = plan ]; then cat "$d/plan"; return; fi
    fi
    sh ci/record-checkpoint.sh "$d" "$rev" >"$d/checkpoint"
    if [ "$mode" = checkpoint ]; then cat "$d/checkpoint"; return; fi
    jq -cse 'select(length==3) | . as [$s,$p,$c] |
        select($p.source==$c.source and $p.artifact==$c.artifact and
          $p.source==[$s.repo["wtn-zyme"][0],$p.gate.run,$p.gate.attempt]) |
        {sources:$s,plan:$p,checkpoint:$c}' \
        "$d/62.json" "$d/plan" "$d/checkpoint"
}
