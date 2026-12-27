set -eu
umask 077
test "$#" -eq 0
unset CDPATH
export LC_ALL=C
case "$NEEDS" in /*) ;; *) NEEDS="$PWD/$NEEDS" ;; esac
case "$ZYME" in /*) ;; *) ZYME="$PWD/$ZYME" ;; esac
test -x "$NEEDS"
test -x "$ZYME"
d=$(mktemp -d "$PWD/.zyme-external-check.XXXXXXXX")
trap 'rm -r "$d"' EXIT
trap 'exit 1' HUP INT TERM
cd "$d"
export TMPDIR="$d"
fixture() {
    {
        printf 'product x by %s gives part cost=8\n' "$1"
        printf 'product y by bob takes part gives report cost=7\n'
        if test "$6" = 1; then
            printf 'need n by ann wants report cost<=15\n'
        else
            awk 'BEGIN {for (i=1; i<=51; i++) print "need n" i " by ann wants report cost<=15"}'
        fi
    } >seed
    cp seed market.needs
    change="product z by $2 gives part cost=$3"
    if test "$3" = 8; then
        change="$change
retract x by $1"
    fi
    env -i HOME="$d" TMPDIR="$d" PATH=/usr/bin:/bin LC_ALL=C \
        "$NEEDS" market.needs diff "$change" >diff
    cmp -s seed market.needs
    jq -cse --argjson price "$3" --argjson was "$4" --argjson now "$5" --argjson n "$6" '
        if length==1 and (.[0]|type=="object") then
            {price:$price,was:$was,now:$now,n:$n,diff:.[0]}
        else error("external_diff_shape") end' diff >>cases
}
fixture ann dan 7 7 14 1
fixture ann ann 7 7 7 1
fixture eve ann 7 15 7 1
fixture eve dan 7 15 14 1
fixture ann dan 8 7 15 1
fixture ann ann 8 7 7 1
fixture eve ann 8 15 7 1
fixture eve dan 8 15 15 1
fixture ann dan 7 7 14 51
jq -cse '
    def validate:
        .n as $n | .was as $a | .now as $b | (.price+7) as $listed |
        [range(1;([$n,50]|min)+1) | if $n==1 then "n" else "n\(.)" end] as $names |
        (if $listed==14 then
            {saves:$n,cheaper:{count:$n,first:($names|map({need:.,was:15,now:14}))}}
         else {} end) as $base |
        if (.diff|del(.external_listed))!=$base then error("external_listed_diff") else . end |
        .diff.external_listed as $s |
        if ($a==15 and $b==$listed) or ($listed==15 and $a==$b) then
            if $s!=null then error("external_unaffected") else
                {signal:null,summary:null,flags:1,names:null}
            end
        else
            (if $b>$a then [$n,0,0] elif $b<$a then [0,$n,0] else [0,0,$n] end) as $counts |
            (($a-$b)*$n) as $saved |
            ($n-($names|length)) as $omitted |
            if $s==null then error("missing_external_listed")
            elif ([$s.increased,$s.decreased,$s.unchanged]!=$counts or $s.net_saved!=$saved or
                  ($s|has("unknown") and .unknown!=0) or $s.first!=($names|map([.,15,$listed,$a,$b]))) then
                error("external_signal_mismatch")
            else
                {signal:$s,summary:[$counts,$saved,0,$omitted],
                 flags:((if $b>$a then 8 else 0 end)+(if $omitted>0 then 4 else 0 end)),
                 names:(if $omitted>0 then null else $names end)}
            end
        end;
    if length!=9 then error("external_fixture_count") else map(validate) end |
    . + [ (.[1] | .signal.unknown=1 | .summary[2]=1 | .flags=2 | .names=null) ] |
    [ .[] as $case | (7,15) as $cap |
      [65,6,[("a"*64),("b"*64)],$cap,$case.signal] as $request |
      {request:$request,expected:[$case.summary,$case.flags,$cap,
        (if $case.names==null then null else [65,3,$request[2][0],$case.names] end),false,false]} ]' cases >checks
jq -ce '.[].request' checks >requests
mkdir agent
(
    cd agent
    env -i HOME="$PWD" TMPDIR="$PWD" PATH=/usr/bin:/bin LC_ALL=C "$ZYME" 0
) <requests >replies
jq -cse --slurpfile checks checks '
    $checks[0] as $c | . as $r |
    if length!=20 or length!=($c|length) then error("external_reply_count") else . end |
    if all(range(0;length); . as $i |
        $r[$i] as $v | ($v|type=="array" and length==9) and $v[:2]==[65,6] and
        ($v[2]|type=="string" and length==64 and test("^[0-9a-f]+$")) and $v[3:]==$c[$i].expected)
    then
        {v:1,scope:"needs_external_listed",diffs:9,input_preserved:true,caps:[7,15],
         requests:length,flags:[range(0;length;2) as $i | $r[$i][4]],
         summaries:[range(0;length;2) as $i | $r[$i][3]],
         next:(map(select(.[6]!=null))|length),synthetic_unknown:1,dispatch:false,retry:false}
    else error("external_reply_mismatch") end' replies
