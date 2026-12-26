set -eu
umask 077
here=proof/induction/choice
test "$#" = 2 || exit 2
case "$1" in 22|23|24|25) ;; *) exit 2 ;; esac
case "$2" in 0|1|2) ;; *) exit 2 ;; esac
bin=${ZYME:-target/release/wtn-zyme}
test -x "$bin"
case "$(file -Lb "$bin")" in *Mach-O*|*ELF*) ;; *) exit 2 ;; esac
bin=$(cd "$(dirname "$bin")" && pwd -P)/$(basename "$bin")
out=$(mktemp -d "${TMPDIR:-/tmp}/zyme-choice-read.XXXXXXXX")
trap 'rm -r "$out"' EXIT
out=$(cd "$out" && pwd -P)
host() {
    (cd "$out" && env -i HOME="$out" TMPDIR="$out" "$bin" 0)
}
digest() {
    openssl dgst -sha256 -r "$1" | cut -d' ' -f1
}
jq -ec --argjson m "$1" --argjson i "$2" '
    [.rows[]|select(.[1]==$m and .[2]==$i)] | select(length==1) | .[0]' "$here/observed.json" > "$out/row"
id=$(jq -er '.[0]' "$out/row")
jq -c --argjson m "$1" --argjson i "$2" '.metrics[] | [62,6,.,$m,$i]' "$here/probe.json" | host > "$out/details"
test "$(digest "$out/details")" = "$(jq -er --argjson id "$id" '.detail_sha256[$id]' "$here/probe.json")"
printf '[62,7]\n' | host > "$out/job"
jq -cj '.[1]' "$out/job" > "$out/job.json"
test "$(digest "$out/job.json")" = "$(jq -er '.program[0]' "$here/scope.json")"
host < "$out/job" > "$out/built"
jq -c '[12,.[1]]' "$out/built" | host > "$out/plan"
jq -scj '[.[0],.[1],.[2][1]]' "$out/job" "$out/built" "$out/plan" > "$out/packet"
test "$(digest "$out/packet")" = "$(jq -er '.program[5]' "$here/scope.json")"
jq -c --slurpfile row "$out/row" '[0,.[1]], [9,1,[$row[0][3]]]' "$out/built" | host > "$out/exec"
jq -ecs --slurpfile row "$out/row" --slurpfile result "$out/exec" \
    --slurpfile spec "$here/scope.json" --slurpfile observed "$here/observed.json" '
    $row[0] as $r | $spec[0].metric as $metrics | . as $details |
    $details[0][1][1] as $pin |
    select($result==[[0,1,[],8],[9,1,[$r[4]]]]) |
    select(length==4 and $pin[1]==$r[9] and $pin[4]==$spec[0].program[0]) |
    select(any($observed[0].sources[]; .==$pin[3])) |
    select(all(range(4); . as $i |
      $details[$i][1] as $d | $metrics[$i][4] as $bit |
      (($r[7]/$bit | floor)%2==1) as $chosen | (($r[8]/$bit | floor)%2==1) as $met |
      $d[1]==$pin and $d[0][:2]==$r[1:3] and $d[0][6]==$r[8] and
      $d[0][4]==(if $chosen then $r[1] else 0 end) and
      $d[2+$i]==[$metrics[$i][0],$r[3][2*$i:2*$i+2],$chosen,$met])) |
    {ok:true,program:$pin[4],source:$pin[3],scope:$r[9],sample:$r[:3],row:$r[3],
     raw:$r[4],wins:$r[5],resolved:$r[6],masks:$r[7:9],
     routes:map(.[1][0][4]),veto:map(.[1][0][5])}' "$out/details"
