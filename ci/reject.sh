set -eu
src=$1
sh ci/retained.sh test >"$src/retained.json"
jq -ce '.score|[.work,.stdin_B,.response_B,.choice,.rows[]|if type=="object" then [.op,.mode,.before,.after,.met_1000x] else . end]' "$src/retained.json" >&2
sh ci/stream.sh bench >"$src/stream.json"
jq -ce '.score|[.choice,.rows[]|if type=="object" then [.before,.after,.met_1000x] else . end]' "$src/stream.json" >&2
sh ci/bundle.sh bench >"$src/bundle.json"
jq -ce '.score|[.choice,.rows[]|if type=="object" then [.before,.after,.met_1000x] else . end]' "$src/bundle.json" >&2
sh ci/fold.sh "$src" test cycle >"$src/cycle.json"
sh ci/period.sh "$src" test >"$src/period.json"
sh ci/prefix.sh gate >"$src/prefix.json"
jq -ce '[.proof.lemmas,.proof.mutants,.matrix|if type=="object" then [.rows,.calls,.blocked,.rejected,.bytes,.max_B] else . end]' "$src/prefix.json" >&2
jq -ce '.score|[.bytes,.wire_1000x,.choice,.rows[]|if type=="object" then [.op,.before,.after,.met_1000x] else . end]' "$src/period.json" >&2
jq -ce '[.choice,.matrix.comparisons,.matrix.rejected,.profiles[]|if type=="object" then [.subject[:3],(.subject[3]|map(.[0])),.rows[0].before,.rows[1].before,.rows[0].after] else . end]' "$src/cycle.json" >&2
sh ci/fold.sh "$src" test >"$src/fold.json"
jq -ce '[.choice,.matrix.comparisons,.profiles[]|if type=="object" then [.subject[:3],.rows[0].before,.rows[1].before,.rows[0].after] else . end]' "$src/fold.json" >&2
sh ci/pairs.sh "$src" test >"$src/paired.json"
jq -ce '[.pairs,.rejected,.rows[]|if type=="object" then [.op,.mode,.choice,.stable,.no_loss,.met_1000x] else . end]' "$src/paired.json" >&2
temp=$(mktemp -d "${TMPDIR:-/tmp}/zyme-evidence.XXXXXXXX")
trap 'rm -R "$temp"' EXIT
for n in 7 8 9 10 11 14 16 17 18 21; do cp "$src/$n.json" "$temp/"; done
score() {
    "$ZYME_EVIDENCE" 97 "$temp" > "$temp/out"
}
verify() {
    score
    cmp "$temp/out" "$src/12.json"
}
reject() {
    n=$1
    if [ "$#" = 1 ]; then
        rm "$temp/$n.json"
    else
        jq -c "$2" "$src/$n.json" >"$temp/$n.json"
        if cmp -s "$src/$n.json" "$temp/$n.json"; then exit 1; fi
    fi
    if score 2>"$temp/err" || [ -s "$temp/out" ] || [ ! -s "$temp/err" ]; then exit 1; fi
    cp "$src/$n.json" "$temp/"
    total=$((total+1))
}
total=0
verify
for n in 7 8 9 10 11 14 16 17 18 21; do reject "$n"; done
reject 7 '.tape[5]=""'
reject 7 '.held[0]+=1'
reject 7 '.matched[0]+=1'
reject 7 '.commit_view[0]+=1'
reject 8 '.commit_view.route[0]+=2'
reject 8 'del(.commit_view.plans)'
reject 8 '.commit_view.plans[0][1][3]-=1'
reject 8 '.commit_view.plans[1][3][1]+=1'
reject 8 '.commit_view.train[1][0][0]+=1'
reject 8 '.commit_view.writes[1][1]=0'
reject 8 '.series.witness[0][4]-=1'
reject 8 '.series.witness[1]=""'
reject 8 '.series.witness[3][2]-=1'
reject 8 '.series.samples_ns.fit[3]=0'
reject 8 '.series.cold_ns.reuse+=1'
reject 8 '.series.samples_rss.literal|=.[1:]'
reject 8 '.series.peak_rss_bytes.fit+=1'
reject 8 '.commit_view.holdout[1][3][1]=""'
reject 8 '.commit_view.baseline[2][0]+=1'
reject 8 '.commit_view.baseline[1][1]+=1'
reject 8 '.route[2][0]+=2'
reject 8 '.route[3][1][0]+=1'
reject 8 '.cold_ns["bridge.74"]+=1'
reject 8 '.samples_rss["bridge.73"]|=.[1:]'
reject 8 '.samples_ns["bridge.76"]|=.[1:]'
reject 8 '.samples_rss["bridge.74"][0]=0'
reject 8 '.holdout[3]=""'
reject 8 '.samples_ns["bridge.72"]|=.[1:]'
reject 8 '.samples_rss["wtn.snapshot"][0]=0'
reject 8 '.cold_ns["bridge.5"]+=1'
reject 8 '.route[0][0]+=2'
reject 8 '.route[1][2]=null'
reject 7 '.view_bin[4]=0'
reject 7 '.program[0]+=1'
reject 7 '.scope[1]-=1'
reject 8 'del(.program_prior)'
reject 8 '.program_prior[0]=""'
reject 8 '.program_prior[2]=.program_prior[1]'
reject 8 'del(.samples_ns["prior.78"])'
reject 8 '.append.peak_rss_bytes["prior.78"]+=1'
reject 8 '.program_full.samples_rss["prior.78"][2]=0'
reject 8 '.program[0][0][2]=""'
reject 8 '.program[1][1][3][1]=""'
reject 8 '.append.program[0][0][3]=""'
reject 8 '.append.program[1][1][0][1][1]=""'
reject 8 '.samples_ns["program.78"]|=.[1:]'
reject 8 '.append.peak_rss_bytes["program.78"]+=1'
reject 8 '.program_full.program[1][2][1]=""'
reject 8 '.program_full.baseline[0][1]+=1'
reject 8 '.program_full.cold_ns["view.76"]+=1'
reject 8 '.program_full.samples_rss["program.78"][2]=0'
reject 8 '.view_bin[0][1][1]=""'
reject 8 '.view_bin[1][3][0]+=1'
reject 8 '.append.view_bin[0][0][1][0]+=1'
reject 8 '.append.view_bin[1][1][1][1]=""'
reject 8 '.append.samples_rss["view.76"][0]=0'
reject 8 '.cold_ns["view.76"]+=1'
reject 8 '.samples_ns["view.76"]|=.[1:]'
reject 8 'del(.append)'
reject 8 '.append.witness[0][0][0][1]=""'
reject 8 '.append.witness[1][1][3][0]+=1'
reject 8 '.append.route[2][0]+=2'
reject 8 '.append.holdout[1]=0'
reject 8 '.append.baseline[0][1]+=1'
reject 8 '.append.samples_rss["bridge.72"][4]=0'
reject 8 '.append.samples_ns["bridge.76"]|=.[1:]'
reject 8 '.held.route[1][0]+=1'
reject 8 '.held.holdout[2][1][0]+=1'
reject 8 '.held.samples_ns["bridge.71"][3]=0'
reject 8 '.matched[1][0][1]=""'
reject 9 '.[1][5][5][3][0][3]=0'
reject 10 '.[1]+=1'
reject 11 '.[4].adds_up=false'
reject 14 '.[1][1]=""'
reject 14 '.[2][10]=256'
reject 16 '.totals[3]-=1'
reject 16 '.offers.metrics.static[3]=true'
reject 16 '.offers.metrics.adaptive[0]-=1'
reject 17 '.runs[2][4]=""'
reject 18 '.program[0]+=1'
reject 18 '.proof[0]=.proof[2]'
reject 18 '.metrics.rss_samples[1][0]=0'
reject 21 '.[6]=0'
verify
printf '[%d,2]\n' "$total"
