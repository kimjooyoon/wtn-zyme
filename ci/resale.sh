set -eu
umask 077
unset CDPATH
test "$#" = 0
for bin in "$WTN_TRIAL" "$ZYME"; do
    case "$bin" in /*) test -f "$bin" && test -x "$bin" || exit 2 ;; *) exit 2 ;; esac
done
d=$(mktemp -d "$PWD/.zyme-resale.XXXXXXXX")
trap 'rm -r -- "$d"' EXIT
trap 'exit 1' HUP INT TERM
cd "$d"
ulimit -f 128
mkdir -p trials/resale/mock outside
group() {
    model=$1
    shift
    n=0
    for kind do
        n=$((n+1))
        run=resale/mock/$model-$n
        mkdir "trials/$run"
        jq -cn --arg run "$run" --arg k "$kind" '
            [($k!="second" and $k!="neither"),($k!="first" and $k!="neither")] as $read |
            {run:$run,void:($k=="void"),right:($k!="failed"),tampered:($k=="tampered"),read_past:($k=="past"),
             resale_evidence:{v:1,use:"unverified",read_before_sale:$read,
               right_with_read:(($read|all) and $k!="inconsistent" and $k!="failed")}} |
            if $k=="legacy" then del(.resale_evidence) else . end' >"trials/$run/verdict"
    done
}
group a both first neither neither neither neither legacy legacy failed void
group b both second second second inconsistent inconsistent legacy tampered past void void
summary() {
    env -i PATH=/usr/bin:/bin HOME="$d" WTN_TRIALS="$d/trials" WTN_OUTSIDE="$d/outside" \
        "$@" "$WTN_TRIAL" sum resale </dev/null
}
summary >plain
summary WTN_RESALE_EVIDENCE=1 >enabled
jq -ce 'del(.resale_evidence)' enabled >restored
cmp -s plain restored
jq -cse '
    def counts($void;$invalid;$failed;$both;$first;$second;$neither;$unknown):
        ($both+$first+$second+$neither+$unknown) as $right |
        {v:1,use:"unverified",void:$void,invalid:$invalid,failed:$failed,both:$both,partial:($first+$second),
         neither:$neither,unknown:$unknown,by_sale:[($both+$first),($both+$second)],runs:($right+$failed),
         right:$right,right_with_read:$both};
    select(length==5 and all(.[];.case=="resale") and
      map([.operator,.model,.runs,.right,.void])==[["mock","a",9,8,1],["mock","b",9,9,2],["mock",null,18,17,null],
        ["agent",null,0,null,null],["outside",null,0,null,null]] and .[2].unjudged==0 and .[4].refused==0) |
    map(.resale_evidence) |
    select(.==[counts(1;0;1;1;1;0;4;2),counts(2;2;0;1;0;3;0;3),counts(3;2;1;2;1;3;4;5),
      counts(0;0;0;0;0;0;0;0),counts(0;0;0;0;0;0;0;0)]) |
    [62,17,.[:2],.[2]]' enabled >request
env -i PATH=/usr/bin:/bin HOME="$d" TMPDIR="$d" "$ZYME" 0 <request >answer
jq -cn '[62,17,2,[2,1,3,4,5],[1,2,3],"unverified",false]' >expected
cmp -s expected answer
cat answer
