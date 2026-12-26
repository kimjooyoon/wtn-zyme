set -eu
d=$1
z=${ZYME:-target/release/wtn-zyme}
rev=$(jq -er 'select(.[3]=="main" and (.[0]|test("^[0-9a-f]{40}$")))|.[0]' "$d/run")
for input in ci/5.json perf/protocol.json ci/peers.json; do
    git --no-replace-objects show "$rev:$input" >"$d/input"
    cmp -s "$input" "$d/input"
done
sha() { shasum -a 256 <"$1" | cut -d' ' -f1; }
jq -nce --slurpfile guards "$d/7.json" --slurpfile raw "$d/8.json" '
    select(($guards|length)==1 and ($raw|length)==1) | [62,10,$guards[0],$raw[0]] | ., .+[1]' >"$d/query"
"$z" 0 <"$d/query" >"$d/replayed"
jq -nce --slurpfile run "$d/run" --slurpfile art "$d/art" --slurpfile cpu "$d/21.json" \
    --slurpfile verify "$d/31.json" --slurpfile answer "$d/replayed" --slurpfile score "$d/12.json" --slurpfile disk "$d/8.json" \
    --arg guards "$(sha "$d/7.json")" --arg raw "$(sha "$d/8.json")" --slurpfile peers ci/peers.json '
    ($answer[0][1]) as $v | $answer[1][1] as $peaks | $score[0] as $s |
    select(([$run,$art,$cpu,$verify,$score]|all(length==1)) and ($answer|length)==2 and
        $answer[1][0]==62 and $peaks[0]==567 and $peaks[2]==$v[0][2] and
        $peaks[3]==$v[3][0] and ($peaks[1]==0 or $peaks[1]==$v[0][1]) and
        ($cpu[0][1]=="aarch64-apple-darwin" or $cpu[0][1]=="aarch64-unknown-linux-gnu") and
        $answer[0][0]==62 and $v[0][0]==533 and
        ($verify[0][0]|type=="number") and $verify[0][1]==2 and
        $s[0]==5 and $s[2][:2]==[$guards,$raw] and
        ((($s|length)==9 and $verify[0][0]==50) or
          (($s|length)==10 and $verify[0][0]>=51 and $s[9]==$peaks)) and $s[8]==$v and
        ($v[6]|length)==2 and $v[6]==$disk[0].commit_view.plans and
        all($v[1:3][]; . as [$work,$metric,$row] |
            ([$s[3][]|select(.[:2]==[$work,$metric])|.[2:6]]==[[$row[0],$row[1],1000,($row[4]==1)]]))) |
    {v:1,source:$run[0][:3],peer:$peers[0][0],artifact:$art[0],host:$cpu[0],decision:$v,
        peaks:$peaks,peaks_recorded:(($s|length)==10),evidence:[$guards,$raw],scope:"matched.witness",dispatch:false,retry:false}'
