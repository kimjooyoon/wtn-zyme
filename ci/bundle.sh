set -eu
umask 077
z=${ZYME:-target/release/wtn-zyme}
if [ "$1" = guard ]; then
    ZYME="$z" exec "${ZYME_SOURCE:-target/debug/wtn-zyme-source}" 13 71 1
fi
d=$(mktemp -d)
trap 'rm -r "$d"' EXIT
case "$1" in
    bench) "$ZYME_EVIDENCE" 71 >"$d/samples" ;;
    replay) jq -cse 'select(length==1)|.[0].samples' "$2" >"$d/samples" ;;
    *) exit 2 ;;
esac
jq -cse 'select(length==1)|[62,13,.[0]] |
   .,del(.[2][0]),(.[2]|=reverse), (.[2][0][0][1]+=1),
   (.[2][0][1][0][1]=1), (.[2][1][1][2][0]+=1), del(.[2][1][1][30]),
   (.[2][0][1][2][2][0][1]=0), (.[2][2][1][30][2][1][0]=pow(2;39)),
   (.[2][0][1][0][2][1]+=[11]),(.[2][2][0][3][2][1]="stale")' "$d/samples" >"$d/req"
"$z" 0 <"$d/req" >"$d/res"
jq -cse --slurpfile a "$d/samples" --slurpfile s ci/bundle.json '
    select(length==11 and all(.[1:][];.[0]==-1) and .[0][0]==62 and
        .[0][1].pairs==31 and .[0][1].dispatch==false and .[0][1].retry==false and .[0][1].promote==false and
        ($a[0]|map(.[0]))==$s[0].subjects) |
    {samples:$a[0],score:.[0][1],rejected:10}' "$d/res"
