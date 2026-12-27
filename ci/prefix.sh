set -eu
umask 077
case "$#" in
    0) ;;
    1)
        test "$1" = gate
        d=$(mktemp -d)
        trap 'rm -r "$d"' EXIT
        sh ci/prefix-proof.sh >"$d/proof"
        sh ci/prefix.sh >"$d/matrix"
        jq -ce --slurpfile proof "$d/proof" --slurpfile matrix "$d/matrix" \
            'select($proof==[.proof] and $matrix==[.matrix] and .proof.safety=="unsat" and
               .matrix.op==100 and .matrix.rows==37 and .matrix.dispatch==false and .matrix.retry==false)' ci/prefix.json
        exit 0
        ;;
    *) exit 2 ;;
esac
export LC_ALL=C
ci=$(pwd)/ci
case "$WTN" in /*) ;; *) WTN="$PWD/$WTN";; esac
bridge=${BRIDGE:-bridge/target/release/wtn-zyme-bridge}
case "$bridge" in /*) ;; *) bridge="$PWD/$bridge";; esac
tmp=$(mktemp -d)
trap 'rm -r "$tmp"' EXIT
cd "$tmp"
root=$(pwd)
run() {
    env -i HOME="$root" TMPDIR="$root" LC_ALL=C PATH=/usr/bin:/bin LINES_KEYS="$root/keys" LINES_CACHE="$root/cache" "$@"
}
hash() {
    sum=$(shasum -a 256 <"$1")
    printf '%s\n' "${sum%% *}"
}
mkdir market
jq -nr -L "$ci" 'include "cycle-check";seed' >fixture
run "$WTN" "$root/market" add - <fixture >ack
jq -se --argjson count "$(wc -l <fixture)" '.==[{added:$count}]' ack >/dev/null
jq -nc -L "$ci" 'include "cycle-check"; plans.pages|.[0]=37' >job
jq -r -L "$ci" 'include "cycle-check";queries' job >query
run "$WTN" "$root/market" snapshot - <query >oracle
test "$(wc -l <oracle)" -eq 37
jq -r -L "$ci" 'include "cycle-check";octets|hex' job | xxd -r -p >request
run "$bridge" 98 "$root/market" <request >packet
jq -Rrse -L "$ci" '
    include "cycle-check";
    def u32: (.%65536|le), (./65536|floor|le);
    (split("\n")[:-1] | map(utf8bytelength+1)) as $lens |
    ($lens|length) as $n |
    def page($start;$budget):
        (reduce range($start;$n) as $i ([0,0];
            if .[0]+$start==$i and .[1]+16+$lens[$i]<=$budget
            then [.[0]+1,.[1]+$lens[$i]] else . end)) as $pair |
        ($start+$pair[0]) as $next |
        [$start,$budget,$pair[0],$pair[1],$next,($lens[$next]//0)];
    def walk($start;$i):
        if $start==$n then empty else
            page($start;([16+$lens[$start],8192,12288,16384][$i%4])) as $x |
            if $x[2]==0 then error("no_progress") else $x,walk($x[4];$i+1) end
        end;
    (page(0;16),page(0;15+$lens[0]),walk(0;0)) |
    . as [$start,$budget,$take,$size,$next,$need] |
    .+[[100,1,($take|u32),($size|u32),($next|u32),($need|le)]|hex]|@tsv' oracle >plan
: >joined
while read -r start cap count size next need header; do
    run "$bridge" 100 "$start" "$cap" <packet >page
    test "$(wc -c <page)" -le "$cap"
    printf '%s\n' "$header"|xxd -r -p >expected
    test "$(wc -c <expected)" -eq 16
    if test "$count" -gt 0; then
        sed -n "$((start+1)),${next}p" oracle >>expected
        tail -c +17 page >>joined
    fi
    cmp -s expected page
done <plan
cmp -s oracle joined
refused=0
reject() {
    input=$1
    shift
    if run "$bridge" 100 "$@" <"$input" >bad 2>fault; then exit 1; else test "$?" -eq 1; fi
    test ! -s bad
    refused=$((refused+1))
}
for args in "0" "0 16 0" "37 16" "-1 1000" "0 15" "0 8388609" "00 100" "0 016" "0 -1"; do
    reject packet $args
done
cp packet extra
printf '\000' >>extra
reject extra 0 16
head -c 5 packet >missing
reject missing 0 16
cmp -s market/market.deals fixture
test -f market/market.needs && test ! -s market/market.needs || exit 1
jq -Rse --argjson rejected "$refused" --arg source "$(jq -er '.[0][2]' "$ci/peers.json")" \
    --arg packet "$(hash packet)" --arg oracle "$(hash oracle)" --arg plan "$(hash plan)" '
    split("\n")[:-1]|map(split("\t")[:6]|map(tonumber)) |
    select(.[0][2]==0 and .[1][2]==0 and .[-1][5]==0 and .[-1][4]==37 and
        all(.[2:][];.[2]>0 and .[3]+16<=.[1]))|
    {v:1,source:$source,op:100,packet:$packet,oracle:$oracle,plan:$plan,
        calls:length,blocked:2,rows:(map(.[2])|add),bytes:(map(.[3])|add),
        max_B:(map(.[3]+16)|max),rejected:$rejected,retry:false,dispatch:false}' plan
