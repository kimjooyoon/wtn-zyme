set -eu
umask 077
unset CDPATH
export LC_ALL=C
test "$#" = 0
ci=$(cd "$(dirname "$0")" && pwd)
pin=$(jq -er '[.[]|select(.[:2]==["wtn","wtn"])|.[2]] |
    select(.==["e25740fe99f7447e15762a6a181f030563062232"])|.[0]' "$ci/peers.json")
case "$WTN" in /*) ;; *) WTN="$PWD/$WTN" ;; esac
case "$BRIDGE" in /*) ;; *) BRIDGE="$PWD/$BRIDGE" ;; esac
case "$PROGRAM" in /*) ;; *) PROGRAM="$PWD/$PROGRAM" ;; esac
case "$ZYME" in /*) ;; *) ZYME="$PWD/$ZYME" ;; esac
for bin in "$WTN" "$BRIDGE" "$PROGRAM" "$ZYME"; do test -f "$bin"; test -x "$bin"; done
d=$(mktemp -d "${TMPDIR:-/tmp}/zyme-retained.XXXXXXXX")
case "$d" in /*) ;; *) d="$PWD/$d" ;; esac
trap 'rm -r -- "$d"' EXIT
trap 'exit 1' HUP INT TERM
cd "$d"
export TMPDIR="$d"
rejected=0
isolated() {
    env -i HOME="$d" TMPDIR="$d" LC_ALL=C PATH=/usr/bin:/bin LINES_KEYS="$d/keys" \
        LINES_CACHE="$d/cache" "$@"
}
bytes() {
    count=$(wc -c <"$1")
    printf '%s\n' "$((count))"
}
digest() {
    sum=$(shasum -a 256 <"$1")
    printf '%s\n' "${sum%% *}"
}
fresh() {
    mkdir "$1"
    : >"$1/market.deals"
    : >"$1/market.needs"
}
ledger() {
    cmp -s "$1/market.deals" "$2"
    test -f "$1/market.needs"
    test ! -s "$1/market.needs"
}
seal() {
    jq -er -L "$ci" --argjson mode "$1" --arg rev "$2" \
        'include "retained-check"; binding($mode;$rev)' job >prefix || return 1
    xxd -r -p <prefix >bound || return 1
    cat frame writes questions >>bound || return 1
    digest bound
}
prepare() {
    jq -ce --arg k "$name" '.[$k]' jobs >job
    jq -er '[.mode,.rows,.period,(.need|join(" "))]|@tsv' job >fields
    read -r mode rows period grant <fields
    jq -ej '.frame' job >frame
    jq -er '.lines[]' job >writes
    jq -er -L "$ci" 'include "cycle-check"; .reads[1:]|queries' job >questions
    test "$(wc -l <questions)" -eq "$rows"
    cp "$root/market.deals" before
    ledger "$oracle" before
    rev=$(digest before)
    old=$(seal 78 "$rev")
    new=$(seal 101 "$rev")
    jq -ce -L "$ci" --arg rev "$rev" 'include "retained-check"; commands($rev)' job >commands
    isolated "$ZYME" 0 <commands >replies
    cut=$(bytes writes)
    denied=$(jq -ser -L "$ci" --slurpfile job job --arg rev "$rev" --arg old "$old" --arg new "$new" \
        --argjson cut "$cut" --argjson total "$((cut+$(bytes questions)))" \
        'include "retained-check"; verify($job[0];$rev;$old;$new;$cut;$total)' replies)
    rejected=$((rejected+denied))
    tag=$new
    if [ "$mode" = 78 ]; then tag=$old; fi
    ledger "$root" before
}
fault() {
    jq -se --arg codes "$2" 'length==1 and (.[0]|type=="array" and length==3 and .[0]==-1 and
        (.[1] as $n | $codes|split(" ")|map(tonumber)|index($n)!=null) and
        (.[2]|type=="number" and .>=0 and floor==.))' "$1" >/dev/null
}
refuse() {
    codes=$1
    input=$2
    shift 2
    if isolated "$@" <"$input" >refused 2>fault; then exit 1; else test "$?" = 1; fi
    test ! -s refused
    fault fault "$codes"
    ledger "$root" before
    rejected=$((rejected+1))
}
guard() {
    jq -er -L "$ci" 'include "retained-check"; grants|join(" ")' job >denials
    test "$(wc -l <denials)" -eq 10
    while IFS= read -r scope; do
        refuse 18 frame "$PROGRAM" 101 "$root" "$rev" "$tag" $scope
    done <denials
    refuse 27 frame "$PROGRAM" 101 "$root" "$rev" "$tag"
    refuse 27 frame "$BRIDGE" 101 "$root" "$rev" "$tag" $grant
    refuse 27 frame "$PROGRAM" 102 "$root" "$rev" "$tag" $grant
    refuse 31 frame "$PROGRAM" 78 "$root" "$rev" "$new" $grant
    refuse 31 frame "$PROGRAM" 101 "$root" "$rev" "$old" $grant
    alternate=$(digest writes)
    stale=$(seal 101 "$alternate")
    refuse 31 frame "$PROGRAM" 101 "$root" "$alternate" "$tag" $grant
    refuse 19 frame "$PROGRAM" 101 "$root" "$alternate" "$stale" $grant
    jq -cj '.[1][2][2][1]+=1' frame >altered
    refuse 31 altered "$PROGRAM" 101 "$root" "$rev" "$tag" $grant
    jq -cj '.[0][2][0][3]-=1' frame >altered
    refuse 31 altered "$PROGRAM" 101 "$root" "$rev" "$tag" $grant
    jq -c . frame >altered
    refuse 27 altered "$PROGRAM" 101 "$root" "$rev" "$tag" $grant
    jq -cj '.[1][1]=65537' frame >altered
    refuse 4 altered "$PROGRAM" 101 "$root" "$rev" "$tag" $grant
    jq -nj '"x"*65537' >altered
    refuse 4 altered "$PROGRAM" 101 "$root" "$rev" "$tag" $grant
    ln "$root/market.deals" alias
    refuse 18 frame "$PROGRAM" 101 "$root" "$rev" "$tag" $grant
    rm alias
}
contend() {
    fresh race
    isolated "$PROGRAM" 101 "$d/race" "$rev" "$tag" $grant <frame >a.out 2>a.err &
    a=$!
    isolated "$PROGRAM" 101 "$d/race" "$rev" "$tag" $grant <frame >b.out 2>b.err &
    b=$!
    if wait "$a"; then win=a; lose=b; else test "$?" = 1; win=b; lose=a; fi
    if wait "$b"; then test "$win" = b; else test "$?" = 1; test "$lose" = b; fi
    cmp -s reply "$win.out"
    test ! -s "$win.err"
    test ! -s "$lose.out"
    jq -se '.==[[-1,19,0]]' "$lose.err" >/dev/null
    ledger race writes
    rejected=$((rejected+1))
}
lost_output() {
    fresh lost
    mkfifo pipe
    (exec 3<pipe) &
    reader=$!
    exec 3>pipe
    wait "$reader"
    if isolated "$PROGRAM" 101 "$d/lost" "$rev" "$tag" $grant <frame >&3 2>lost.err; then
        exit 1
    else
        test "$?" = 1
    fi
    exec 3>&-
    fault lost.err 21
    ledger lost writes
}
window() {
    size=$(bytes "$3")
    jq -ner -L "$ci" --argjson at "$1" --argjson take "$2" --argjson size "$size" --argjson need "$4" \
        'include "retained-check"; descriptor($at;$take;$size;$need)' >prefix
    xxd -r -p <prefix >wanted
    cat "$3" >>wanted
    isolated "$BRIDGE" 100 "$1" "$((16+size))" <suffix >window
    cmp -s wanted window
    tail -c +17 window >>joined
}
recover() {
    jq -er -L "$ci" 'include "retained-check"; header' job >prefix
    xxd -r -p <prefix >packed
    head -n "$period" snapshot >>packed
    tail -c "+$(($(bytes ack)+1))" reply >suffix
    cmp -s packed suffix
    limit=$(bytes snapshot)
    isolated "$BRIDGE" 99 0 "$rows" "$limit" <suffix >decoded
    cmp -s snapshot decoded
    refuse 4 suffix "$BRIDGE" 99 0 "$rows" "$((limit-1))"
    head -n "$period" snapshot >first
    tail -n "+$((period+1))" snapshot >last
    head -n 1 last >next
    : >joined
    window 0 "$period" first "$(bytes next)"
    window "$period" "$((rows-period))" last 0
    cmp -s snapshot joined
    cat ack packed >expected
    cmp -s expected reply
}
compare() {
    isolated "$WTN" "$oracle" add - <writes >ack
    jq -se --argjson n "$(wc -l <writes)" '.==[{added:$n}]' ack >/dev/null
    isolated "$WTN" "$oracle" snapshot - <questions >snapshot
    test "$(wc -l <snapshot)" -eq "$rows"
    cat before writes >post
    ledger "$oracle" post
    cat ack snapshot >full
    isolated "$PROGRAM" "$mode" "$root" "$rev" "$tag" $grant <frame >reply 2>err
    test ! -s err
    ledger "$root" post
    cmp -s "$root/market.needs" "$oracle/market.needs"
    cp post before
    if [ "$mode" = 101 ]; then recover; else cmp -s full reply; fi
    refuse 19 frame "$PROGRAM" "$mode" "$root" "$rev" "$tag" $grant
    ledger "$root" post
    jq -nce --slurpfile job job --argjson stdout_bytes "$(bytes full)" --argjson wire_bytes "$(bytes reply)" \
        --arg sha256 "$(digest full)" --arg wire_sha256 "$(digest reply)" --arg ledger_sha256 "$(digest post)" \
        '$job[0]|{case,mode,rows,period,$stdout_bytes,$wire_bytes,$sha256,$wire_sha256,$ledger_sha256}' >>checks
}
jq -nce -L "$ci" 'include "retained-check"; jobs' >jobs
jq -er 'keys_unsorted[]' jobs >names
while IFS= read -r name; do
    if [ "$name" != revision ]; then
        root="$d/$name"
        oracle="$d/$name.wtn"
        fresh "$root"
        fresh "$oracle"
    fi
    prepare
    if [ "$name" = rollback ]; then
        refuse 7 frame "$PROGRAM" 101 "$root" "$rev" "$tag" $grant
        continue
    fi
    if [ "$name" = scope ]; then guard; fi
    if [ "$mode" = 78 ]; then
        refuse "4 27 31" frame "$PROGRAM" 101 "$root" "$rev" "$new" $grant
    fi
    compare
    case "$name" in
        scope)
            cp suffix retained
            cp snapshot original
            contend
            lost_output
            ;;
        revision)
            isolated "$BRIDGE" 99 0 "$rows" "$(bytes original)" <retained >restored
            cmp -s restored original
            if cmp -s original snapshot; then exit 1; fi
            ledger "$root" post
            ;;
    esac
done <names
jq -sce -L "$ci" --arg source "$pin" --argjson rejected "$rejected" \
    'include "retained-check"; result($source;$rejected)' checks >report
test "$(bytes report)" -le 4096
cat report
