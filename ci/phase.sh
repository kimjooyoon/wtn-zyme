set -eu
umask 077
z=${ZYME:-target/release/wtn-zyme}
tmp=$(mktemp -d "${TMPDIR:-/tmp}/zyme-phase.XXXXXXXX")
trap 'rm -r "$tmp"' EXIT
api=repos/kimjooyoon/wtn-zyme/actions

capture() (
    d=$tmp/$1
    mkdir "$d"
    gh api "$api/runs/$1" | jq -ce --arg n "$1" '
        select((.id|tostring)==$n and .event=="push" and .head_branch=="main" and
          .conclusion=="success" and .path==".github/workflows/0.yml" and
          (.head_sha|test("^[0-9a-f]{40}$")))|[.head_sha,.id,.run_attempt]' >"$d/run"
    rev=$(jq -er '.[0]' "$d/run")
    git --no-replace-objects show "$rev:.github/workflows/0.yml" >"$d/plan"
    queue='[[160,"test"]]'
    if git --no-replace-objects cat-file -e "$rev:ci/bulk.sh" 2>/dev/null; then
        queue='[[161,"graph.original"],[162,"graph.execution"],[160,"test"]]'
    fi
    gh api "$api/runs/$1/artifacts?per_page=100" | jq -ce --slurpfile run "$d/run" '
        $run[0] as [$rev,$id,$n] |
        [.artifacts[]|select((.name|test("^z5-[zl][0-3]-\($n)$")) and .expired==false and
            .workflow_run.id==$id and .workflow_run.head_sha==$rev and
            .size_in_bytes<1048576 and (.digest|test("^sha256:[0-9a-f]{64}$")))|
            [.id,.digest,.name]]|sort_by(.[2])|
        select((map(.[2][4:5])==["0","1","2","3"]) and (map(.[2][3:4])|unique|length)==1)' >"$d/art"
    for i in 0 1 2 3; do
        id=$(jq -er ".[$i][0]|numbers" "$d/art")
        (ulimit -f 4096; gh api "$api/artifacts/$id/zip" >"$d/out.zip")
        test "sha256:$(shasum -a 256 <"$d/out.zip"|cut -d' ' -f1)" = "$(jq -er ".[$i][1]" "$d/art")"
        (ulimit -f 4096; for f in 21.json 22.jsonl 23.json; do unzip -p "$d/out.zip" "$f" >"$d/$f"; done)
        jq -cse --argjson queue "$queue" --slurpfile raw "$d/22.jsonl" --slurpfile ref "$d/run" --slurpfile host "$d/21.json" \
            --slurpfile art "$d/art" --slurpfile plan "$d/plan" --argjson i "$i" '
            select(length==1)|.[0] as [$now,$prior,$answer]|
            $art[0][$i] as $a | $a[2][3:5] as $job |
            [$plan[0].jobs[$job].steps[]|
                if .run=="sh ci/queue.sh" and .name=="test" then $queue[]
                elif (.run//""|startswith("sh ci/observe.sh ")) then
                    .name as $name | (.run|split(" ")) as $parts |
                    if ($parts|length)==4 and $parts[3]==$name then [($parts[2]|tonumber),$name] else error("plan") end
                else empty end] as $required |
            select($now[:3]==[1,($ref[0][1]|tostring),$job] and [$now[3]]==$host and
              $now[5]==$raw and all($raw[];.[2]==0) and ($raw|map(.[:2]))==$required)|
            {zip:$a,job:$job,cpu:$now[3],phase:$raw,req:[55,[$raw[]|[.[0],.[3],.[4]]],$prior[2]],answer:$answer}' "$d/23.json" >>"$d/jobs"
    done
    jq -ce .req "$d/jobs" | "$z" 0 >"$d/rank"
    jq -cse --slurpfile input "$d/run" --slurpfile out "$d/rank" '
        select(length==4 and map(.answer)==$out and all($out[];.[0]==55)) |
        [.[] as $j | $j.phase[]|[$j.job]+.] as $r |
        {source:$input[0],jobs:.,columns:["job","phase","tag","code","elapsed_ms","max_rss_B"],
        slowest:($r|max_by(.[4])),peak:($r|max_by(.[5]))}' "$d/jobs"
)

case "${1-}:$#" in record:2|pin:2|compare:3|sites:3|check:3|request:3) ;; *) exit 2 ;; esac
for n in "$2" "${3-1}"; do case "$n" in ''|*[!0-9]*) exit 2 ;; esac; done
window='[.source,[.jobs[]|[.job,.zip[0],.zip[1][7:],.cpu,.phase]]]'
if [ "$1" = record ]; then capture "$2"; exit; fi
if [ "$1" = pin ]; then
    capture "$2" >"$tmp/base"
    jq -cje "$window" "$tmp/base" >"$tmp/canonical"
    shasum -a 256 <"$tmp/canonical" | cut -d' ' -f1 | jq -Rce 'select(test("^[0-9a-f]{64}$"))'
    exit
fi
test "$2" != "$3"
if [ "$1" = check ]; then
    jq -cse 'select(length==1)|.[0]|select(type=="array" and length==2)' >"$tmp/policy"
else
    jq -nc 'null' >"$tmp/policy"
fi
capture "$2" >"$tmp/base"
capture "$3" >"$tmp/latest"
jq -cse --slurpfile policy "$tmp/policy" "[55,3,map($window),\$policy[0]]" "$tmp/base" "$tmp/latest" >"$tmp/req"
if [ "$1" = request ]; then cat "$tmp/req"; exit; fi
"$z" 0 <"$tmp/req" >"$tmp/receipt"
jq -cse --arg mode "$1" 'select(length==1)|.[0]|select(.[:2]==[55,3] and .[9]==false)|
    if $mode=="sites" then . else .[:8]+[false] end' "$tmp/receipt"
if [ "$1" = check ]; then jq -e '.[7]==true' "$tmp/receipt" >/dev/null; fi
