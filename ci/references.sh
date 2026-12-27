set -eu
umask 077
z=${ZYME:-target/release/wtn-zyme}
cache=target/wtn-refs
enabled() {
    test "${GITHUB_EVENT_NAME-}" = push && test "${GITHUB_REF-}" = refs/heads/main &&
    test "${GITHUB_REPOSITORY-}" = kimjooyoon/wtn-zyme &&
    test "${CARGO_INCREMENTAL-}" = 0 && test "${RUSTFLAGS-}" = -Ctarget-cpu=native
}
scope() {
    jq -ce --slurpfile cpu "$1" '
    select(.repo=="kimjooyoon/wtn" and .source[1]==.delivery.source[0] and .delivery.source[1]==.selected.source[0])|
    [$cpu[0],[.repo,(.source+.delivery.source[1:]+.selected.source[1:]),.lock,.selected.lock]]' "$2"
}
case $1 in
    key)
        enabled || exit 0
        t=$(mktemp -d)
        trap 'rm -r "$t"' EXIT
        sh ci/arm.sh identity >"$t/cpu"
        scope "$t/cpu" ci/supply.json | jq -ce '[55,4,.,null]' | "$z" 0 >"$t/plan"
        k=$(jq -er 'select(.[:2]==[55,4])|.[2]//"-"' "$t/plan")
        if [ "$k" != - ]; then
            printf 'key=%s\nslot=%s\n' "$k" "$(($(date +%s)/3600))" >>"$GITHUB_OUTPUT"
        fi
        exit ;;
    pin)
        shift
        t=$(mktemp -d)
        trap 'rm -r "$t"' EXIT
        for run in "$@"; do sh ci/record.sh "$run" references >"$t/$run.refs"; done
        jq -cse 'group_by(.[2]) |map(sort_by(.[0][1])|select(length==2 and (map(.[3:])|unique|length)==1 and
          (map(.[0][0])|unique|length)==2 and (map(.[0][1])|unique|length)==2 and
          (map(.[1][0])|unique|length)==2 and (map(.[1][1])|unique|length)==2)|
          [.[0][2],.[0][3],.[0][4],map(.[:2])]) | select(length>0 and 2*length==$n)' \
          --argjson n "$#" "$t"/*.refs | "$z" 20 emit ci/references.json
        exit ;;
    prepare|finish|replay) d=$2 ;;
    *) exit 2 ;;
esac
scope "$d/21.json" "$d/binding" >"$d/ref-scope"
stamp() { date +%s; }
digest() { shasum -a 256 <"$1" | cut -d' ' -f1; }
measure() {
    for i in 0 1 2 3; do digest "$1/wtn-$i"; done | jq -Rnce '[inputs]|select(length==4 and all(.[];test("^[0-9a-f]{64}$")))'
}
decide() {
    jq -ce --argjson observed "$1" '[55,4,.,$observed]' "$d/ref-scope" >"$d/ref-query"
    "$z" 0 <"$d/ref-query" >"$d/ref-answer"
    jq -cne --slurpfile q "$d/ref-query" --slurpfile a "$d/ref-answer" 'select($a[0][:2]==[55,4])|[$q[0],$a[0]]'
}
eligible() {
    test -d "$cache" && test ! -L "$cache" && test ! -L target &&
    test -f "$cache/created" && test ! -L "$cache/created" &&
    test "$(wc -c <"$cache/created")" -le 12 &&
    grep -Eq '^[0-9]{10}$' "$cache/created" || return 1
    for i in 0 1 2 3; do
        f=$cache/wtn-$i
        test -f "$f" && test ! -L "$f" && test "$(wc -c <"$f")" -le 16777216 || return 1
    done
}
read_store() {
    mkdir "$d/private"
    for i in 0 1 2 3; do
        cat "$cache/wtn-$i" >"$d/private/wtn-$i"
    done
    before=$(cat "$cache/created")
    obs=$(jq -nc --argjson at "$before" --argjson now "$(stamp)" --argjson digest "$(measure "$d/private")" '[$at,$now,$digest]')
    if [ "$1" = test ]; then decide "$obs"; return; fi
    decide "$obs" >"$d/initial"
    k=$(jq -er '.[1][2] // "-"' "$d/initial")
    file=target/history/reference-$k
    prev=null
    if [ "$k" != - ] && [ ! -L target/history ] && [ -f "$file" ] && [ ! -L "$file" ] &&
        test "$(wc -c <"$file")" -le 512; then
        prev=$(jq -cse --arg k "$k" 'select(length==1)|.[0]|
          select(length==5 and .[0]==$k and all(.[1:4][]; type=="number" and floor==. and .>0 and .<9007199254740992) and
                 (.[4]|length)==4 and all(.[4][];test("^[0-9a-f]{64}$")))' "$file" 2>/dev/null) || prev=null
    fi
    jq -ce --argjson prev "$prev" '[55,5,.[0][2],.[0][3],$prev]' "$d/initial" >"$d/recent"
    "$z" 0 <"$d/recent" >"$d/effective"
    jq -ce 'select(.[:2]==[55,5] and .[5]==false)|.[2:4]' "$d/effective"
}
if [ "$1" = prepare ]; then
    printf 'null\n' >"$d/recent"
    if enabled && eligible; then
        read_store lookup >"$d/ref-before"
    else
        decide null >"$d/ref-before"
    fi
    if jq -e '.[1][3]==0' "$d/ref-before" >/dev/null; then
        for i in 0 1 2 3; do
            chmod 700 "$d/private/wtn-$i"
            sh ci/arm.sh bin "$d/private/wtn-$i"
            mv "$d/private/wtn-$i" "$d/wtn-$i"
        done
        : >"$d/reused"
    fi
    if [ -d "$d/private" ]; then rm -r "$d/private"; fi
    exit
fi
if [ "$1" = finish ]; then
    now=$(stamp)
    observed=$(jq -nc --argjson now "$now" --argjson files "$(measure "$d")" '[$now,$now,$files]')
    decide "$observed" >"$d/ref-after"
    built=4
    if [ -f "$d/reused" ]; then built=0; fi
    jq -nce --slurpfile a "$d/ref-before" --slurpfile b "$d/ref-after" --slurpfile q "$d/recent" --argjson n "$built" \
        '{v:2,compiled:$n,lookup:$a[0],actual:$b[0],recent:$q[0],measurements_reused:0}' >"$d/references"
    if enabled && test ! -L target && test ! -L "$cache"; then
        mkdir -p "$cache"
        if jq -e '.[1][3]==0' "$d/ref-after" >/dev/null; then
            for i in 0 1 2 3; do
                rm -f "$cache/wtn-$i"
                cat "$d/wtn-$i" >"$cache/wtn-$i"
            done
            rm -f "$cache/created"
            printf '%s\n' "$now" >"$cache/created"
            read_store test >"$d/ref-test"
            jq -e '.[1][3]==0' "$d/ref-test" >/dev/null
            for i in 0 1 2 3; do cmp "$d/private/wtn-$i" "$d/wtn-$i"; done
            rm -r "$d/private"
            if [ "$built" = 0 ] && [ ! -L target/history ]; then
                mkdir -p target/history
                k=$(jq -er '.[1][2]' "$d/ref-after")
                if jq -ce 'select(.recent[3]!=null and .lookup[1][2]==.actual[1][2] and
                      .recent[3][2]==.actual[0][3][2] and .recent[3][1]-.recent[3][0]<3600) |
                      [.actual[1][2],.recent[3][0],.recent[3][1],.actual[0][3][0],.actual[0][3][2]]' "$d/references" >"$d/touch"; then
                    mv -f "$d/touch" "target/history/reference-$k"
                fi
            fi
        else
            rm -f "$cache/created" "$cache/wtn-0" "$cache/wtn-1" "$cache/wtn-2" "$cache/wtn-3"
        fi
    fi
    exit
fi
jq -ce '.references|.lookup[0],.actual[0],(.recent//empty)' "$d/55.json" >"$d/ref-requests"
"$z" 0 <"$d/ref-requests" >"$d/ref-replies"
jq -ce --slurpfile scope "$d/ref-scope" --slurpfile r "$d/ref-replies" --slurpfile b "$d/56.json" '
    .references as $p | $p.lookup as [$q,$a] | $p.actual as [$f,$g] |
    select($p.measurements_reused==0 and
        (if $p.v==1 then ($p|has("recent")|not) and ($r|length)==2
         elif $p.v==2 and ($p|has("recent")) then
            if $p.recent==null then $q[3]==null and ($r|length)==2
            else ($r|length)==3 and $p.recent[:3]==[55,5,$scope[0]] and $p.recent[3]!=null and
                $r[2][:4]==[55,5,$q,$a] and $r[2][5]==false end
         else false end) and
        $q[:3]==[55,4,$scope[0]] and $f[:3]==$q[:3] and $r[:2]==[$a,$g] and $a[:2]==[55,4] and $g[:2]==[55,4] and
        $f[3][2]==(.binary+.selected.binary) and $f[3][0]==$f[3][1] and $f[3][0]>0 and
        $b[0].binary==[.binary[1],.selected.binary[0]] and
        (if $a[3]==0 then $p.compiled==0 and $g[3]==0 and $q[3][2]==$f[3][2] and $q[3][1]<=$f[3][1]
        else $p.compiled==4 end))|
    {compiled:$p.compiled,reused:(4-$p.compiled),key:$a[2],reason:$a[3],mismatch:$a[4],trusted:$a[5],
        outputs:$f[3][2],eligible:($g[3]==0),measurements_reused:0}+
        (if $p.v==2 then {renewed:($r[2][4]//false),observed:$p.recent[3][:2]} else {} end)' "$d/55.json"
