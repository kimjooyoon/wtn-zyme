set -eu
umask 077
d=$2
if [ "$1" = run ]; then
    spec=ci/supply.json
    rev=$(jq -er 'select(.selected.v==2 and .selected.issue=="needs#17" and .selected.source[0]==.delivery.source[1])|
        .selected.source[1][0]|select(test("^[a-f0-9]{40}$"))' "$spec")
    git -C "$d" fetch -q --no-tags --depth=1 https://github.com/kimjooyoon/wtn.git "$rev"
    test "$(git -C "$d" rev-parse "$rev^{tree}")" = "$(jq -er .selected.source[1][1] "$spec")"
    git -C "$d" archive -o "$d/src.tar" "$rev"
    mkdir "$d/3"
    tar -xf "$d/src.tar" -C "$d/3"
    test "$(shasum -a 256 <"$d/3/Cargo.lock" | cut -d' ' -f1)" = "$(jq -er .selected.lock "$spec")"
    pin=$(jq -er '.selected.needs|select(test("^[0-9a-f]{40}$"))' "$spec")
    grep -Fxq "source = \"git+https://github.com/kimjooyoon/needs#$pin\"" "$d/3/Cargo.lock"
    dep=$(jq -er '.selected.inputs|select(.issue==145 and .v==1)|.deals|select(test("^[0-9a-f]{40}$"))' "$spec")
    grep -Fxq "source = \"git+https://github.com/kimjooyoon/deals#$dep\"" "$d/3/Cargo.lock"
    if [ -f "$d/reused" ]; then
        cargo fetch --locked --manifest-path "$d/3/Cargo.toml" --target "$(sh ci/arm.sh target)"
    else
        cargo clean --offline --locked --manifest-path "$d/2/Cargo.toml" --target-dir "$d/build" --release -p wtn
        cargo build --locked --release --manifest-path "$d/3/Cargo.toml" --target-dir "$d/build" --bin wtn
        cp "$d/build/release/wtn" "$d/wtn-3"
        sh ci/arm.sh bin "$d/wtn-3"
    fi
    WTN_BASE="$d/wtn-2" WTN_NEW="$d/wtn-3" "${ZYME_EVIDENCE:-target/release/examples/evidence}" 637
    WTN_NEW="$d/wtn-3" "${ZYME_EVIDENCE:-target/release/examples/evidence}" 643 >"$d/inputs"
    sh bridge/quote.sh "$d" "$d/build"
    WTN_NEW="$d/wtn-3" ZYME_QUOTE="$d/build/release/wtn-zyme-quote" \
        "${ZYME_EVIDENCE:-target/release/examples/evidence}" 650 >"$d/quotes"
    test "$(shasum -a 256 <bridge/claim/Cargo.lock | cut -d' ' -f1)" = "$(jq -er .selected.claims.lock "$spec")"
    for lib in deals lines; do
        source=$(grep -F "source = \"git+https://github.com/kimjooyoon/$lib#" "$d/3/Cargo.lock")
        test "$source" = "$(grep -F "source = \"git+https://github.com/kimjooyoon/$lib#" bridge/claim/Cargo.lock)"
    done
    cargo build --locked --offline --release --manifest-path bridge/claim/Cargo.toml --target-dir "$d/build"
    sh ci/arm.sh bin "$d/build/release/wtn-zyme-claim"
    WTN="$d/wtn-3" ZYME_ADAPTERS="$d/build/release" \
        "${ZYME_EVIDENCE:-target/release/examples/evidence}" 676 >"$d/claims"
    test "$(shasum -a 256 <"${ZYME:-target/release/wtn-zyme}"|cut -d' ' -f1)" = "$(jq -er '.rows[3].decision[0][2][6][1][1]' "$d/claims")"
    sh ci/claim-profile.sh measure "$d"
    exit
fi
test "$1" = replay
jq -ce '.rows[].steps[][0],(select(.v==2)|.bound.step[0])' "$d/selected" >"$d/requests"
"${ZYME:-target/release/wtn-zyme}" 0 <"$d/requests" >"$d/replies"
jq -ce --slurpfile replies "$d/replies" '
    def meter: length==2 and all(.[]; length==3 and .==sort and all(.[]; type=="number" and .>0));
    def packets: (.out|type=="array" and length==2) and
        all(.out[]; type=="array" and length==2 and (.[0]|type=="number" and .>0 and .==floor)
            and (.[1]|test("^[a-f0-9]{64}$")));
    def identical: .out[0]==.out[1];
    def ratio: [.[0][0],.[1][0],(.[0][0]>=1000*.[1][0])];
    .rows as $r |
    .bound as $b | $b.step[0] as $f |
    select(((.v==1 and (has("bound")|not) and ($replies|length)==6) or
        (.v==2 and ($replies|length)==7 and ($b|packets and identical) and $b.cost==9 and $b.stake==6 and
        ($b.input|test("^[0-9a-f]{64}$")) and ([$r[].input]|index($b.input))==null and
        ($f[6][1]|test("^[0-9a-f]{64}$")) and
        $f==[65,2,$b.input,[0,6,9,18,0,9,9,7],[],[0,0],[$b.input,$f[6][1],
            [[1,0,3,0,0,1],[2,1,2,2,1,4],[3,2,4,4,0,3]]],null] and
        $replies[6]==$b.step[1] and $b.step[1]==[65,2,[0,64,false,false],[],[],null])) and
        .graph==[637,638,641] and .samples==[20,5] and .units==["p50","p95","max"] and
        .scope=="wtn_quote_process_warm_fs" and .compare=="same_bytes_only" and .dispatch==false and .retry==false and
        (.binary|unique|length)==2 and all(.binary[]; test("^[0-9a-f]{64}$")) and
        ([$r[].steps[][1]]==$replies[:6]) and
        ($r|map(.input)|unique|length)==4 and ($r|map(.case))==["short","funded","ready","cycle"] and
        all($r[]; packets and .input==.steps[0][0][2] and (.steps[0][0][:2]==[65,2]) and .steps[0][0][7]==null) and
        all($r[:2][]; (identical|not) and .orders==[3,2] and .cost==[9,6] and .pair==null and
            (.steps|length)==2 and .steps[0][1][2:5]==[[1,0,false,false],[2,1],[[9,6],[9,6]]] and
            .steps[1][0][:7]==.steps[0][0][:7] and .steps[1][0][7][0]==.steps[0][1][5] and
            .steps[1][1][2]==[2,0,false,false]) and
        $r[0].steps[0][0][6][1]==null and ($r[1].steps[0][0][6][1]|type)=="string" and
        all($r[2:][]; identical and (.steps|length)==1 and .steps[0][1][2]==[0,128,false,false] and
          (.pair.ns|meter) and (.pair.rss_B|meter)) and $r[2].cost==[6,6] and $r[2].orders==[2,2] and
        $r[3].cost==[9,9] and $r[3].orders==[3,3]) |
    {graph,binary,scope,samples,units,dispatch,retry,delta:[$r[:2][]|[.case,.orders,.cost]],
     fields:["base_p50","new_p50","met_1000x"],
     matched:[$r[2:][]|[.case,{ns:(.pair.ns|ratio),rss_B:(.pair.rss_B|ratio)}]]}+
     (if .v==2 then {bound:[$b.input,$b.cost,$b.stake,$b.step[1][2]]} else {} end)' "$d/selected"
