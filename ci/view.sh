set -eu
d=$1
z=${ZYME:-target/release/wtn-zyme}
rev=$(jq -er 'select(.[3]=="main" and (.[0]|test("^[0-9a-f]{40}$")))|.[0]' "$d/run")
printf 'null\n' >"$d/bundle"
printf 'null\n' >"$d/stream"
printf 'null\n' >"$d/retained"
if git --no-replace-objects cat-file -e "$rev:ci/retained.json" 2>/dev/null; then
    for path in ci/retained.json ci/retained.sh ci/retained-proof.sh ci/retained-check.sh ci/retained-check.jq proof/ledger/Retained.smt2 src/checks/retained.rs examples/evidence/disk/retained.rs; do
        git --no-replace-objects show "$rev:$path" |cmp - "$path"
    done
    (ulimit -f 256; unzip -p "$d/a.zip" retained.json >"$d/retained.json")
    ZYME="$z" sh ci/retained.sh replay "$d/retained.json" >"$d/retained"
    cmp "$d/retained" "$d/retained.json"
fi
if git --no-replace-objects cat-file -e "$rev:ci/stream.json" 2>/dev/null; then
    for path in ci/stream.json ci/stream.sh ci/vectors.jsonl src/checks/stream.rs examples/evidence/stream.rs;do
        git --no-replace-objects show "$rev:$path" |cmp - "$path"
    done
    (ulimit -f 256; unzip -p "$d/a.zip" stream.json >"$d/stream.json")
    ZYME="$z" sh ci/stream.sh replay "$d/stream.json" >"$d/stream"
    cmp "$d/stream" "$d/stream.json"
fi
if git --no-replace-objects cat-file -e "$rev:ci/bundle.json" 2>/dev/null; then
    for path in ci/bundle.json ci/bundle.sh ci/vectors.jsonl src/checks/bundle.rs examples/evidence/bundle.rs;do
        git --no-replace-objects show "$rev:$path" |cmp - "$path"
    done
    (ulimit -f 256; unzip -p "$d/a.zip" bundle.json >"$d/bundle.json")
    ZYME="$z" sh ci/bundle.sh replay "$d/bundle.json" >"$d/bundle"
    cmp "$d/bundle" "$d/bundle.json"
fi
for input in ci/5.json ci/peers.json; do
    git --no-replace-objects show "$rev:$input" >"$d/input"
    cmp -s "$input" "$d/input"
done
if git --no-replace-objects cat-file -e "$rev:ci/pairs.sh" 2>/dev/null; then
    git --no-replace-objects show "$rev:proof/ledger/paired.smt2" >"$d/model"
    cmp -s proof/ledger/paired.smt2 "$d/model"
    ZYME="$z" sh ci/pairs.sh "$d" >"$d/paired"
    cmp -s "$d/paired.json" "$d/paired"
else
    jq -e 'has("paired")|not' "$d/8.json" >/dev/null
    printf 'null\n' >"$d/paired"
fi
printf 'null\n' >"$d/prefix"
if git --no-replace-objects cat-file -e "$rev:ci/prefix.json" 2>/dev/null; then
    for path in ci/prefix.json ci/prefix.sh ci/prefix-proof.sh proof/ledger/Prefix.smt2 src/book/period/prefix.rs; do
        git --no-replace-objects show "$rev:$path" |cmp - "$path"
    done
    (ulimit -f 16; unzip -p "$d/a.zip" prefix.json >"$d/prefix.json")
    jq -ce --arg model "$(shasum -a 256 <proof/ledger/Prefix.smt2|cut -d' ' -f1)" \
        'select(.proof.model==$model and .proof.safety=="unsat" and .matrix.dispatch==false)' ci/prefix.json >"$d/prefix"
    cmp "$d/prefix.json" "$d/prefix"
fi
if git --no-replace-objects cat-file -e "$rev:ci/period.sh" 2>/dev/null; then
    for path in ci/period.json ci/period.sh ci/period-check.jq ci/period-check.sh ci/period-proof.sh proof/ledger/Period.smt2 src/checks/period.rs; do
        git --no-replace-objects show "$rev:$path" |cmp - "$path"
    done
    (ulimit -f 256; unzip -p "$d/a.zip" period.json >"$d/period.json")
    ZYME="$z" sh ci/period.sh "$d" replay >"$d/period"
    cmp "$d/period" "$d/period.json"
else
    jq -e 'has("period")|not' "$d/8.json" >/dev/null
    printf 'null\n' >"$d/period"
fi
if git --no-replace-objects cat-file -e "$rev:ci/cycle-check.sh" 2>/dev/null; then
    for path in proof/ledger/cycle.smt2 src/checks/graph.json ci/fold.sh ci/cycle-check.sh ci/cycle-check.jq ci/cycle-proof.sh; do
        git --no-replace-objects show "$rev:$path" |cmp - "$path"
    done
    ZYME="$z" sh ci/fold.sh "$d" replay cycle >"$d/cycle"
    cmp "$d/cycle.json" "$d/cycle"
else
    jq -e 'has("cycle")|not' "$d/8.json" >/dev/null
    printf 'null\n' >"$d/cycle"
fi
if git --no-replace-objects cat-file -e "$rev:ci/fold.sh" 2>/dev/null; then
    git --no-replace-objects show "$rev:proof/ledger/fold.smt2" |cmp - proof/ledger/fold.smt2
    if ! test -s "$d/cycle.json"; then
        test "$(git --no-replace-objects show "$rev:ci/fold.sh"|shasum -a 256|cut -d' ' -f1)" = 027bd7467e7fd49bad6795715e1c7aefb34c9170545fec571d6ccb953a4cb8fc
        git --no-replace-objects show "$rev:src/checks/graph.json" >"$d/prior"
        test "$(shasum -a 256 "$d/prior"|cut -d' ' -f1)" = 88c89af4eb9a59fba3f456da597e9105f98adf45688181baf0912b1f202e8013
        jq -e --slurpfile old "$d/prior" 'del(.cycle)==$old[0]' src/checks/graph.json >/dev/null
    fi
    ZYME="$z" sh ci/fold.sh "$d" replay >"$d/fold"
    cmp "$d/fold.json" "$d/fold"
else
    jq -e 'has("fold")|not' "$d/8.json" >/dev/null
    printf 'null\n' >"$d/fold"
fi
git --no-replace-objects show "$rev:perf/protocol.json" >"$d/input"
kind=$(jq -er '.program.input[4] // 5' "$d/input")
extra=$(jq -er --slurpfile old "$d/input" '
    (del(.program)|.work=.work[:37]) as $prior |
    ($prior|del(.series)) as $v |
    if .==$old[0] or (del(.program.compare)|.program.input[4]=5|.program.controls=.program.controls[:4])==$old[0] then 4
    elif $prior==$old[0] then 3
    elif $v==$old[0] then 2
    elif ($v|del(.view_bin)|.work=.work[:35])==$old[0] then 1
    elif ($v|del(.view_bin,.append)|.work=.work[:33])==$old[0] then 0
    else empty end' perf/protocol.json)
sha() { shasum -a 256 <"$1" | cut -d' ' -f1; }
jq -nce --argjson extra "$extra" --argjson kind "$kind" --slurpfile guards "$d/7.json" --slurpfile raw "$d/8.json" '
    select(($guards|length)==1 and ($raw|length)==1) | [62,10,$guards[0],$raw[0]] | ., (range(1;2+$extra) as $k | .+[if $k==5 then $kind else $k end])' >"$d/query"
"$z" 0 <"$d/query" >"$d/replayed"
jq -nce --slurpfile stream "$d/stream" --argjson extra "$extra" --argjson kind "$kind" --slurpfile checked "$d/7.json" --slurpfile run "$d/run" --slurpfile art "$d/art" --slurpfile cpu "$d/21.json" --slurpfile paired "$d/paired" --slurpfile fold "$d/fold" \
    --slurpfile retained "$d/retained" --slurpfile prefix "$d/prefix" --slurpfile period "$d/period" --slurpfile cycle "$d/cycle" --slurpfile verify "$d/31.json" --slurpfile answer "$d/replayed" --slurpfile score "$d/12.json" --slurpfile disk "$d/8.json" \
    --arg guards "$(sha "$d/7.json")" --arg raw "$(sha "$d/8.json")" --slurpfile peers ci/peers.json --slurpfile bundle "$d/bundle" '
    ($answer[0][1]) as $v | $answer[1][1] as $peaks | $answer[2][1] as $prior | $answer[3][1] as $bin |
    $answer[4][1] as $series | $answer[5][1] as $program | $score[0] as $s |
    select(([$run,$art,$cpu,$verify,$score]|all(length==1)) and ($answer|length)==(2+$extra) and
        $answer[1][0]==62 and $peaks[0]==567 and $peaks[2]==$v[0][2] and
        $peaks[3]==$v[3][0] and ($peaks[1]==0 or $peaks[1]==$v[0][1]) and
        ($cpu[0][1]=="aarch64-apple-darwin" or $cpu[0][1]=="aarch64-unknown-linux-gnu") and
        $answer[0][0]==62 and $v[0][0]==533 and
        ($verify[0][0]|type=="number") and $verify[0][1]==2 and
        $s[0]==5 and $s[2][:2]==[$guards,$raw] and
        (if $extra==4 then
            $verify[0][0]>=86 and $answer[5][0]==62 and $program[0]==594 and $s[13]==$program and
            ($program[1:]|map(.[0]))==[37,38,39] and
            ($kind==5 or ($kind==6 and $verify[0][0]>=93 and
                all(range(3); . as $i | [$disk[0],$disk[0].append,$disk[0].program_full][$i] as $r |
                    ($program[1+$i][3][-1] | map(.[0]))==[$r.cold_ns["prior.78"],$r.peak_rss_bytes["prior.78"]]))) and
            all($program[1:][]; . as [$work,$mode,$bytes,$grades,$masks] |
                ($mode==0 or ($mode==78 and ($masks|flatten|all(.==0)) and $bytes[0]>$bytes[1])) and
                all(range(2); . as $m | $grades[0][$m] as $row |
                    ([$s[3][]|select(.[:2]==[$work,[1,4][$m]])|.[2:6]]==[[$row[0],$row[1],1000,($row[4]==1)]]))) and
            all(range(2); . as $m | $program[3][3] as $grades |
                ([$s[3][]|select(.[:2]==[40,[1,4][$m]])|.[2:6]]==[[$grades[0][$m][0],$grades[1][$m][0],1000,($grades[0][$m][0]>=1000*$grades[1][$m][0])]]))
        else true end) and
        (if $extra>=3 then
            $verify[0][0]>=75 and $answer[4][0]==62 and $series[0]==579 and $s[12]==$series and
            $series[1][:2]==$disk[0].commit_view.writes and $series[1][2]==$disk[0].series.witness[0] and
            $series[2][:2]==$disk[0].series.witness[3:5] and
            (if $series[8][1]!=null then $series[8][0]==$series[8][1] and $series[6] and $series[7][2]==0 else true end)
        else true end) and
        (if $extra>=2 then
            $verify[0][0]>=67 and $s[11]==$bin and $answer[3][0]==62 and $bin[0]==575 and
            [$bin[1][0],$bin[2][0]]==[35,36] and
            all($bin[1:3][]; . as [$work,$mode,$split,$cost,$mask] |
                ($mode==0 or ($mode==76 and ($mask|flatten|all(.==0)))) and
                all(range(2); . as $m | $cost[0][$m] as $row |
                    ([$s[3][]|select(.[:2]==[$work,[1,4][$m]])|.[2:6]]==[[$row[0],$row[1],1000,($row[4]==1)]])))
        else true end) and
        (if $extra>=1 then
            ($s|length)==(10+$extra) and $verify[0][0]>=59 and $s[9]==$peaks and $s[10]==$prior and
            $answer[2][0]==62 and $prior[0][0]==572 and $prior[6][0]==567 and
            $prior[6][1]==$prior[0][1] and $prior[0][2]==$disk[0].append.route[2][0]
         else (($s|length)==9 and $verify[0][0]==50) or
              (($s|length)==10 and $verify[0][0]>=51 and $s[9]==$peaks) end) and $s[8]==$v and
        ($v[6]|length)==2 and $v[6]==$disk[0].commit_view.plans and
        all(($v[1:3]+($prior[1:3]//[]))[]; . as [$work,$metric,$row] |
            ([$s[3][]|select(.[:2]==[$work,$metric])|.[2:6]]==[[$row[0],$row[1],1000,($row[4]==1)]]))) |
    {v:1,source:$run[0][:3],peer:$peers[0][0],artifact:$art[0],host:$cpu[0],decision:$v,
        peaks:$peaks,peaks_recorded:(($s|length)>=10),append:$prior,view_bin:$bin,series:$series,evidence:[$guards,$raw],scope:"matched.witness",dispatch:false,retry:false} +
        (if $paired==[null] then {} else {paired:$paired[0]} end) +
        (if $fold==[null] then {} else {fold:$fold[0]} end) +
        (if $cycle==[null] then {} else {cycle:$cycle[0]} end) +
        (if $period==[null] then {} else {period:$period[0]} end) +
        (if $prefix==[null] then {} else {prefix:$prefix[0]} end) +
        (if $retained==[null] then {} else {retained:$retained[0]} end) +
        (if $bundle==[null] then {} else {bundle:$bundle[0]} end) +
        (if $stream==[null] then {} else {stream:$stream[0]} end) +
        (if $extra==4 then {program:$program} else {} end) +
        (if $kind==6 then {program_prior:$disk[0].program_prior,program_scope:$checked[0].scope} else {} end)'
