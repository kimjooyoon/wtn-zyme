set -eu
umask 077
z=${ZYME:-target/release/wtn-zyme}
sha() { shasum -a 256 <"$1" | cut -d' ' -f1; }
case "$1" in
    pin)
        test "$#" = 3
        dir=$(cd "$3" && pwd -P)
        file=$(mktemp "$dir/.profile.XXXXXXXX")
        trap 'rm -f "$file"' EXIT
        sh ci/record.sh "$2" claim-profile >"$file"
        key=$(sha "$file")
        "$z" 17 0 741 "$key" "$file" </dev/null
        path="$dir/$key"
        if [ ! -e "$path" ] && [ ! -L "$path" ]; then ln "$file" "$path" || test -f "$path"; fi
        test ! -L "$path" && test -f "$path" && cmp -s "$file" "$path" || exit 1
        jq -cn --arg key "$key" --arg path "$path" '["17","741",$key,$path]'
        exit ;;
    emit)
        d=$2
        jq -cne --slurpfile rec "$d/receipt" --slurpfile claims "$d/claims" '
            $rec[0] as $r | $claims[0] as $c |
            select(($rec|length)==1 and ($claims|length)==1 and $r.peer.selected.claims.preference==1 and
                $r.claims.preference==$c.preference and ($c.preference|length)==4) |
            [741,1,$r.source,$r.artifact,$r.host,$r.peer.selected.source[1][0],[$c.rows[5:7][].decision],$c.preference]'
        exit ;;
    measure)
        d=$2
        jq -ce --arg sha "${GITHUB_SHA:-$(git rev-parse HEAD)}" --slurpfile b ci/supply.json --slurpfile host "$d/21.json" '
          [741,1,[$sha],null,$host[0],$b[0].selected.source[1][0],[.rows[5:7][].decision],.preference]' "$d/claims" >"$d/measure-profile"
        "${ZYME_EVIDENCE:-target/release/examples/evidence}" 741 "$d/measure-profile" >"$d/profile-report"
        jq -ce --slurpfile a "$d/profile-report" '.profile=$a[0]' "$d/claims" >"$d/with-profile"
        mv "$d/with-profile" "$d/claims"
        exit ;;
    verify) d=$2; z=$3 ;;
    *) exit 2 ;;
esac
jq -ce --slurpfile b "$d/binding" '
    select(.profile.v==1 and (.profile.source|length)==1 and $b[0].selected.claims.profile==1) |
    [741,1,.profile.source,null,.profile.host,$b[0].selected.source[1][0],[.rows[5:7][].decision],.preference]' "$d/claims" >"$d/local-profile"
key=$(sha "$d/local-profile")
size=$(wc -c <"$d/local-profile")
jq -ce --arg sha "$key" --argjson size "$size" '
    .profile as $b | $b.host[6] as $page |
    def positive: type=="number" and .>0 and .<=9007199254740 and floor==.;
    def samples:
        (length==2 and (.[0]|length==20 and all(.[];positive)) and
        (.[1]|length==5 and all(.[];positive and .%$page==0)));
    select($b.binding==[$size,$sha] and $b.samples==[2,20,5] and $b.dispatch==false and $b.retry==false and
      $b.scope=="same_zyme_stdio_cold_process_warm_files_includes_profile_load" and
      ($b.rows|map(.count))==[1,64] and all($b.rows[];
        (.wire|length==2 and all(.[];positive)) and (.windows|length==2 and .[0]!=.[1] and
          all(.[];length==2 and all(.[];samples))))) |
    $b.rows|map(. as $r |
        .pairs=[.windows[] as $w|[range(2) as $k| $w[$k] as [$t,$m] |
        [($t|sort|.[10]),($t|sort|.[18]),($m|max),$r.wire[$k]+$size*$k]]] | del(.windows))' "$d/claims" >"$d/profile-pairs"
printf '%s\n' '[67]' | "$z" 0 >"$d/profile-job"
"$z" 0 <"$d/profile-job" >"$d/profile-plan"
jq -ce --slurpfile plan "$d/profile-plan" '.[]|.pairs[]|[34,$plan[0][1],add,[]]' "$d/profile-pairs" >"$d/profile-req"
"$z" 0 <"$d/profile-req" >"$d/profile-check"
jq -ce --slurpfile plan "$d/profile-plan" --slurpfile verdict "$d/profile-check" --slurpfile pair "$d/profile-pairs" '
    def bits($x): [range(4)|select(100*$x[1][.]>[97,103,103,97][.]*$x[0][.])|[1,2,4,8][.]]|add//0;
    select(($verdict|length)==4 and $plan[0][0]==19 and all(range(4);. as $i |
       $verdict[$i][0]==34 and $verdict[$i][3]==[1,[[0,if bits($pair[0][$i/2|floor].pairs[$i%2])==0 then 1 else 0 end]]])) |
    .profile | .graph=[741,742,743,749] | .fields=["p50_ns","p95_ns","peak_B","stdin_plus_profile_B"] |
    .rows=[$pair[0][] | . as $r | .flags=[.pairs[]|bits(.)] | .pick=(if .flags==[0,0] then 1 else 0 end) |
        .met_1000x=[range(4) as $i|all($r.pairs[];.[0][$i]>=1000*.[1][$i])]]' "$d/claims" >"$d/checked-profile"
for n in 1 64; do
    picked=$(jq -er --argjson n "$n" '.rows[]|select(.count==$n)|.pick' "$d/checked-profile")
    for choice in "$((1-picked))" "$picked"; do
        jq -cne --slurpfile p "$d/local-profile" --argjson choice "$choice" --argjson n "$n" '
            {"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25"}},
            {"jsonrpc":"2.0","method":"notifications/initialized"},
            (range($n) as $i | (($i+3)%4) as $m |
            {"jsonrpc":"2.0","id":(2+$i),"method":"tools/call","params":{"name":"zyme",
             "arguments":{"call":"task","args":(if $choice==1 then ["claim",$m] else ["run","claim_prefer",[$m,$p[0][6]]] end),
             "remaining":4096,"tokens":192}}})' >"$d/profile-input"
        set -- 17 0
        if [ "$choice" = 1 ]; then set -- 17 0 741 "$key" "$d/local-profile"; fi
        "$z" "$@" <"$d/profile-input" >"$d/profile-response"
        jq -ne --argjson choice "$choice" --argjson n "$n" --argjson bytes "$(wc -c <"$d/profile-input")" --argjson size "$(wc -c <"$d/profile-response")" \
            --arg sum "$(sha "$d/profile-response")" --slurpfile cost "$d/checked-profile" --slurpfile answers "$d/profile-response" \
            --slurpfile profile "$d/local-profile" '
            ($cost[0].rows[]|select(.count==$n)) as $r |
            $r.wire[$choice]==$bytes and $r.answer==[$size,$sum] and ($answers|length)==$n+1 and all(range($n); . as $i |
               ($answers[$i+1].result.content[0].text|fromjson|.data)==[$profile[0][7][($i+3)%4][0]])' </dev/null >/dev/null
    done
done
cat "$d/checked-profile"
