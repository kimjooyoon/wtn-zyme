set -eu
umask 077
z=${ZYME:-target/release/wtn-zyme}
if [ "${1-}" = replay ]; then
    d=$2
    if jq -e '.references==1' "$d/binding" >/dev/null; then
        ZYME="$z" sh ci/references.sh replay "$d" >"$d/checked-refs"
    else
        jq -e 'has("references")|not' "$d/55.json" >/dev/null
        jq -n 'null' >"$d/checked-refs"
    fi
    if jq -e '.selected.inputs.v==1' "$d/binding" >/dev/null; then
        jq -ce 'select(.inputs.binary==.selected.binary[1])|.inputs' "$d/55.json" >"$d/inputs"
        sh ci/inputs.sh "$d" "$z" >"$d/checked-inputs"
    else
        jq -e 'has("inputs")|not' "$d/55.json" >/dev/null
        jq -n 'null' >"$d/checked-inputs"
    fi
    if jq -e 'has("selected")' "$d/binding" >/dev/null; then
        jq -ce --slurpfile pin "$d/binding" '.selected|select(.v==($pin[0].selected.v//1))' "$d/55.json" >"$d/selected"
        ZYME="$z" sh ci/selected.sh replay "$d" >"$d/projection"
    else
        jq -e 'has("selected")|not' "$d/55.json" >/dev/null
        jq -n 'null' >"$d/projection"
    fi
    if jq -e '.selected|has("quotes")' "$d/binding" >/dev/null; then
        jq -ce '.quotes|select(.v==1 or .v==2)' "$d/55.json" >"$d/quotes"
        sh ci/quotes.sh "$d" "$z" >"$d/checked-quotes"
    else
        jq -e 'has("quotes")|not' "$d/55.json" >/dev/null
        jq -n 'null' >"$d/checked-quotes"
    fi
    if jq -e '.selected|has("claims")' "$d/binding" >/dev/null; then
        jq -ce '.claims|select(.v==1)' "$d/55.json" >"$d/claims"
        sh ci/claims.sh "$d" "$z" >"$d/checked-claims"
    else
        jq -e 'has("claims")|not' "$d/55.json" >/dev/null
        jq -n 'null' >"$d/checked-claims"
    fi
    jq -ce '.rows[]|.frame|select(length==5 and .[0]==65)' "$d/55.json" >"$d/review"
    "$z" 0 <"$d/review" >"$d/answers"
    jq -nce --slurpfile quotes "$d/checked-quotes" --slurpfile inputs "$d/checked-inputs" --slurpfile run "$d/run" --slurpfile art "$d/art" --slurpfile cpu "$d/21.json" \
        --slurpfile refs "$d/checked-refs" --slurpfile claims "$d/checked-claims" --slurpfile expected "$d/binding" --slurpfile src "$d/55.json" --slurpfile reply "$d/answers" --slurpfile selected "$d/projection" '
        $src[0] as $s | $s.rows as $r |
        select(([$run,$art,$cpu,$expected,$src]|all(length==1)) and
            ($cpu[0][1]=="aarch64-apple-darwin" or $cpu[0][1]=="aarch64-unknown-linux-gnu") and
            (if $expected[0].selected.claims.profile==1 then
             $claims[0].profile.host==$cpu[0] and $claims[0].profile.source==[$run[0][0]]
         else true end) and
        $s.v==1 and $s.peer==$expected[0] and $s.graph==[541,545,544,546] and
            ($r|map(.case))==["repair","repair","repair","raw","raw","raw","cap","pending","paid"] and
            ($r|map(.extra))==[0,64,4096,0,64,4096,0,0,0] and
            ($r|map(.review))==$reply and ($r|map(.input)|unique|length)==9 and
            all($r[]; .input==.frame[1] and .review[0]==65 and .review[1][2]==false and
                (.same==(.out[0]==.out[1])) and .same==(.case=="raw" or .case=="cap")) and
            all($r[:3][];.cost==[11,7] and .review[1]==[1,1,false] and .review[3][0][4]==2) and
            all($r[3:6][];.cost==[2,2] and .review[1]==[1,0,false]) and
            $r[6].review[1]==[2,null,false] and all($r[7:][];.review[1]==[0,null,false])) |
        {v:1,source:$run[0][:3],artifact:$art[0],host:$cpu[0],peer:$s.peer,graph:$s.graph,
         delta:[$r[]|[.case,.extra,.cost,.review[1][:2]]],scope:$s.scope,samples:$s.samples,units:$s.units,
         matched:[$r[]|select(.same and .pair!=null)|[.case,.extra,.pair]],dispatch:false,retry:false}+
         (if $selected==[null] then {} else {selected:$selected[0]} end)+
         (if $inputs==[null] then {} else {inputs:$inputs[0]} end)+
         (if $quotes==[null] then {} else {quotes:$quotes[0]} end)+
         (if $claims==[null] then {} else {claims:$claims[0]} end)+
         (if $refs==[null] then {} else {references:$refs[0]} end)'
    exit
fi
test "$#" = 0
spec=ci/supply.json
jq -e '.v==1 and .repo=="kimjooyoon/wtn" and (.source|length==2) and
  all(.source[][];test("^[0-9a-f]{40}$")) and (.lock|test("^[0-9a-f]{64}$"))' "$spec" >/dev/null
base=$(jq -er '.source[0][0]' "$spec")
next=$(jq -er '.source[1][0]' "$spec")
latest=$(jq -er 'select(.delivery.issue==127 and .delivery.source[0]==.source[1] and (.delivery.source|length==2)
    and all(.delivery.source[1][];test("^[0-9a-f]{40}$")))|.delivery.source[1][0]' "$spec")
d=$(mktemp -d "${RUNNER_TEMP:-${TMPDIR:-/tmp}}/zyme-pair.XXXXXXXX")
trap 'rm -r "$d"' EXIT
git -C "$d" init -q
git -C "$d" fetch -q --no-tags --depth=1 https://github.com/kimjooyoon/wtn.git "$base" "$next" "$latest"
test "$(git -C "$d" cat-file -p "$latest" | awk '$1=="parent"{print $2}')" = "$next"
test "$(git -C "$d" cat-file -p "$next" | awk '$1=="parent"{print $2}')" = "$base"
for i in 0 1 2; do
    rev=$(jq -er --argjson i "$i" '(.source+.delivery.source[1:])[$i][0]' "$spec")
    tree=$(jq -er --argjson i "$i" '(.source+.delivery.source[1:])[$i][1]' "$spec")
    test "$(git -C "$d" rev-parse "$rev^{tree}")" = "$tree"
    mkdir "$d/$i"
    git -C "$d" archive -o "$d/src.tar" "$rev"
    tar -xf "$d/src.tar" -C "$d/$i"
    test "$(shasum -a 256 <"$d/$i/Cargo.lock" | cut -d' ' -f1)" = "$(jq -er .lock "$spec")"
done
cp "$spec" "$d/binding"
sh ci/arm.sh >"$d/21.json"
ZYME="$z" sh ci/references.sh prepare "$d"
if [ ! -f "$d/reused" ]; then
    cargo fetch --locked --manifest-path "$d/0/Cargo.toml" --target "$(sh ci/arm.sh target)"
    for i in 0 1 2; do
        cargo build --release --locked --offline --manifest-path "$d/$i/Cargo.toml" --target-dir "$d/build" --bin wtn
        cp "$d/build/release/wtn" "$d/wtn-$i"
        sh ci/arm.sh bin "$d/wtn-$i"
        if [ "$i" != 2 ]; then
            cargo clean --offline --locked --manifest-path "$d/$i/Cargo.toml" --target-dir "$d/build" --release -p wtn
        fi
    done
fi
WTN_BASE="$d/wtn-0" WTN_NEW="$d/wtn-1" ZYME="$z" "${ZYME_EVIDENCE:-target/release/examples/evidence}" 65 >"$d/raw"
WTN_BASE="$d/wtn-1" WTN_NEW="$d/wtn-2" ZYME="$z" "${ZYME_EVIDENCE:-target/release/examples/evidence}" 66 >"$d/reads"
out=${ZYME_EVIDENCE_DIR:-target/evidence}
mkdir -p "$out"
jq -ce --slurpfile peer "$spec" --slurpfile pair "$d/raw" '
    select(.v==2 and .binary[0]==$pair[0].binary[1] and (.rows|length)==20)|.peer=$peer[0].delivery' "$d/reads" >"$d/56.json"
ZYME="$z" sh ci/delivery.sh "$d" >"$out/57.json"
cp "$d/56.json" "$out/56.json"
for mutate in '.rows[0].holdout.input=.rows[0].input' '.rows[1].run.checked=1' '.rows[2].selection[1]=.rows[0].selection[1]' '.rows[3].run.faster|=not'; do
    jq -ce "$mutate" "$out/56.json" >"$d/56.json"
    if ZYME="$z" sh ci/delivery.sh "$d" >"$d/reject"; then exit 1; fi
done
ZYME="$z" sh ci/selected.sh run "$d" >"$d/selected"
WTN_NEW="$d/wtn-3" ZYME="$z" "${ZYME_EVIDENCE:-target/release/examples/evidence}" 750 >"$out/reconnect.json"
binary=$(jq -er '.binary[1]' "$d/selected")
sh ci/reconnect.sh "$out/reconnect.json" "$binary" >"$d/decision"
sh ci/payout.sh "$out/reconnect.json" >"$d/payout"
sh ci/fence.sh "$out/reconnect.json" >"$d/fence"
sh ci/visibility.sh "$out/reconnect.json" >"$d/visibility"
for mutate in 'del(.visibility)' '.visibility.trace="1"+.visibility.trace[1:]' '.visibility.pages[7][2][1][1]=0' '.visibility.pages[6][2][2][2]=0' '.visibility.pages[2][2][0][1]=null'; do
    jq -ce "$mutate" "$out/reconnect.json" >"$d/invalid"
    if sh ci/visibility.sh "$d/invalid" >"$d/reject"; then exit 1; fi
done
for mutate in 'del(.fences)' '.fences[0][2][1][3][0]=0' '.fences[0][2][2][3]=1' '.fences[1][1][3][2][2][0]=1' '.fences[1][0][3][0][3][1][1]=1'; do
    jq -ce "$mutate" "$out/reconnect.json" >"$d/invalid"
    if sh ci/fence.sh "$d/invalid" >"$d/reject"; then exit 1; fi
done
for mutate in 'del(.views)' '.views[0][2][2]=[10,1,9,0,9]' '.views[1][1][2][4]+=1' '.views[0][2][1]=2'; do
    jq -ce "$mutate" "$out/reconnect.json" >"$d/invalid"
    if sh ci/payout.sh "$d/invalid" >"$d/reject"; then exit 1; fi
done
for mutate in '.decisions.trace="2"+.decisions.trace[1:]' '.retry=true' '.cases[0][3][1][0]="paid"'; do
    jq -ce "$mutate" "$out/reconnect.json" >"$d/invalid"
    if sh ci/reconnect.sh "$d/invalid" "$binary" >"$d/reject"; then exit 1; fi
done
ZYME="$z" sh ci/selected.sh replay "$d" >"$d/projection"
sh ci/inputs.sh "$d" "$z" >"$d/checked-inputs"
sh ci/quotes.sh "$d" "$z" >"$d/checked-quotes"
sh ci/claims.sh "$d" "$z" >"$d/checked-claims"
mkdir "$d/fault"
cp "$d/binding" "$d/selected" "$d/fault/"
for mutate in '.rows[1].decision[0][2][5][1][0][0]+=1' '.rows[0].decision[0][2][1][7]=0' '.rows[0].decision[0][3][1]=.rows[0].decision[0][3][0]' \
    '.rows[1].decision[1][5][0][1][2]=1' '.tests.uncertain=0' '.rows[1].applied[0]=2' \
    'del(.tests.draft)' '.tests.draft.rows[2][2][1]=1' '.tests.draft.dispatch=true' \
    'del(.tests.selection)' '.rows[2].decision[0][2][0][2][4]="00"' '.rows[2].decision[0][2][1][0]=257' \
    '.rows[2].decision[1][2]=2' '.rows[2].decision[0][3][1]=.rows[2].decision[0][3][0]' \
    'del(.rows[3].decision[0][2][6])' '.rows[3].decision[0][2][6][2][1][9][0]+=1' '.rows[3].decision[0][2][6][1][0]=1' \
    'del(.tests.direct)' '.rows[4].decision[0][2][6][0]=84' '.rows[4].decision[0][2][6][1][0][0]=[1,2,3]' '.rows[4].applied[0]=2' \
    'del(.tests.market)' '.rows[5].decision[0][2][6][1][0][4][0]+=1' '.rows[5].decision[0][2][6][2][1][21]=[1,2]' \
    '.rows[5].decision[0][2][0][2][3][0][1]=0' '.rows[5].wire[0]-=1' '.rows[5].applied[0]=2' \
    'del(.tests.session)' '.rows[6].decision[0][2][6][3][7]+=1' '.rows[6].decision[0][2][6][2][0][9][0]+=1' \
    '.rows[6].decision[0][2][6][2][1][22]+=[1]' '.rows[6].decision[0][2][6][0]=90' '.rows[6].applied[0]=2' \
    'del(.preference)' '.preference[0][0][2]=727' '.preference[2][0][6]="00"' '.preference[1][1][0][0]+=1' \
    '.preference[3][0][7]=true' '.preference[3][0][4][0][0]=5' \
    'del(.profile)' '.profile.binding[1]="00"' '.profile.rows[1].wire[1]+=1' '.profile.rows[0].answer[1]="00"' \
    '.profile.rows[0].windows[0][0][1][0]=0' '.profile.rows[1].windows[1]=.profile.rows[1].windows[0]'; do
    jq -ce "$mutate" "$d/claims" >"$d/fault/claims"
    if sh ci/claims.sh "$d/fault" "$z" >"$d/reject"; then exit 1; fi
done
for mutate in '.rows[5].decision[0][2][4][4]="00"' '.rows[5].plan[4][1]=1' '.rows[5].decision[0][2][0][2]|=reverse' '.tests.families.rows[0][2][1]=6' \
    '.rows[2].decision[0][3][0][0][0][0]=0' '.rows[3].plan[4][0]=2' '.rows[1].decision[0][2][3][1][0]=1' \
    '.rows[4].applied[0]=2' '.rows[0].decision[1][4]="00"' '.tests.refused=0' '.rows[0].decision[0][3][1]=.rows[0].decision[0][3][0]'; do
    jq -ce "$mutate" "$d/quotes" >"$d/fault/quotes"
    if sh ci/quotes.sh "$d/fault" "$z" >"$d/reject"; then exit 1; fi
done
for mutate in '.gate[2][2][1][0][4][1][0][1]=true' '.rows[2].trace[0][3][5]="00"' '.rows[0].decision[1][2]=1' \
    '.rows[1].wire[1][4]=0' '.rows[2].applied[1]="other"' '.rows[0].raw[1][1][1][0]=9999999999999'; do
    jq -ce "$mutate" "$d/inputs" >"$d/fault/inputs"
    if sh ci/inputs.sh "$d/fault" "$z" >"$d/reject"; then exit 1; fi
done
cp "$out/56.json" "$d/56.json"
ZYME="$z" sh ci/references.sh finish "$d"
jq -ce --slurpfile refs "$d/references" --slurpfile peer "$spec" --slurpfile selected "$d/selected" --slurpfile latest "$d/reads" --slurpfile inputs "$d/inputs" --slurpfile quotes "$d/quotes" --slurpfile claims "$d/claims" '
    select((.rows|length)==9 and $selected[0].binary[0]==$latest[0].binary[1] and $selected[0].binary[1]==$inputs[0].binary)|
    .peer=$peer[0]|.selected=$selected[0]|.inputs=$inputs[0]|.quotes=$quotes[0]|.claims=$claims[0]|.references=$refs[0]' "$d/raw" >"$d/55.json"
ZYME="$z" sh ci/references.sh replay "$d" >"$d/checked-refs"
cat "$d/55.json"
