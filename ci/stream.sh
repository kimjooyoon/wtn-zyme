set -eu
umask 077
z=${ZYME:-target/release/wtn-zyme}
d=$(mktemp -d)
trap 'rm -r "$d"' EXIT
case "$1" in
    guard)
        printf '%s\n' '[71,[["save_review",[null,0]]]]' >"$d/request"
        "$z" 0 <"$d/request" >"$d/value"
        "$z" 22 <"$d/request" |cmp - "$d/value"
        jq -e '.==[71,1,[[null]]]' "$d/value" >/dev/null
        if printf '%s\n' '[52,{}]' |"$z" 22 >"$d/rejected" 2>"$d/log"; then exit 1; fi
        test ! -s "$d/rejected"
        jq -e '.==[13,0]' "$d/log" >/dev/null
        sh ci/stream-proof.sh >"$d/proof"
        ZYME="$z" sh ci/stream-check.sh >"$d/wire"
        ZYME="$z" sh ci/renew.sh >"$d/renew"
        jq -nce --slurpfile p "$d/proof" --slurpfile w "$d/wire" --slurpfile r "$d/renew" --slurpfile s ci/stream.json '
            $s[0].gate|select($p==[.proof] and $w==[.matrix] and $r==[.renew])'
        exit ;;
    bench) "$ZYME_EVIDENCE" 22 >"$d/samples" ;;
    replay) jq -cse 'select(length==1)|.[0].samples' "$2" >"$d/samples" ;;
    *) exit 2 ;;
esac
jq -cse 'select(length==1)|[62,15,.[0]] |
    .,del(.[2][1]),(.[2]|=reverse),(.[2][0][0][3][1][1]="stale"),
    (.[2][1][1][0][1]=1),del(.[2][1][1][30]),(.[2][0][1][1][0]+=1),
    (.[2][2][1][1][2][0][0]=0),(.[2][1][1][0][2][1][1]=pow(2;39)),
    (.[2][0][1][0][2][1]+=[11]),(.[2][2][0][3][0][0]+=1)' "$d/samples" >"$d/query"
"$z" 0 <"$d/query" >"$d/response"
jq -cse --slurpfile a "$d/samples" --slurpfile s ci/stream.json '
    select(length==11 and all(.[1:][];.[0]==-1) and .[0][0]==62 and
          .[0][1].pairs==31 and .[0][1].dispatch==false and .[0][1].retry==false and
          .[0][1].promote==false and ($a[0]|map(.[0]))==$s[0].subjects) |
    {samples:$a[0],score:.[0][1],rejected:10}' "$d/response"
