set -eu
umask 077
case "$1" in ''|*[!0-9]*) exit 2 ;; esac
api=repos/kimjooyoon/wtn-zyme/actions
d=$(mktemp -d "${TMPDIR:-/tmp}/zyme-receipt.XXXXXXXX")
trap 'rm -r "$d"' EXIT
gh api "$api/runs/$1" | jq -ce --arg run "$1" '
  select((.id|tostring)==$run and .event=="push" and .head_branch=="native/check" and
  .path==".github/workflows/2.yml" and .conclusion=="success" and (.head_sha|test("^[a-f0-9]{40}$"))) |
  [.head_sha,.id,.run_attempt]' >"$d/run"
gh api "$api/runs/$1/artifacts" | jq -ce --slurpfile run "$d/run" '
  [.artifacts[]|select(.expired==false and .size_in_bytes<1048576 and
      (.name=="z5-z0-\($run[0][2])" or .name=="z5-l0-\($run[0][2])"))] |
  select(length==1)|.[0]|[.id,.digest,.name]' >"$d/art"
id=$(jq -er '.[0]|numbers' "$d/art")
(
    ulimit -f 4096
    gh api "$api/artifacts/$id/zip" > "$d/a.zip"
    test "sha256:$(shasum -a 256 "$d/a.zip"|cut -d' ' -f1)" = "$(jq -er '.[1]' "$d/art")"
    for name in 37.json 38.json 22.jsonl; do unzip -p "$d/a.zip" "$name" >"$d/$name"; done
)
jq -nce --slurpfile run "$d/run" --slurpfile zip "$d/art" --slurpfile ticket "$d/37.json" \
 --slurpfile data "$d/38.json" --slurpfile raw "$d/22.jsonl" '
 select(($ticket|length)==1 and ($data|length)==1 and ($raw|length)==1) |
 $data[0] as $g | $ticket[0] as $t | $run[0][0] as $rev |
 select($t[0]==62 and $t[3]=="passed" and $t[2][1]==$rev and $g.source[2]==$rev and $g.ok==true and
        $g.comparisons[1]==true and $raw[0][:3]==[160,"test",0] and
        ($g.resources|map(.[0][0]))==[504,505] and ($g.resources|map(.[1]))==$raw[0][3:5]) |
 {v:1,source:$run[0],artifact:$zip[0],host:$g.host,receipt:$t[1],producer:$g.source[3:],
  group:$t[2][3],links:$t[2][4],coverage:$g.coverage,observed:$g.resources,edges:$g.edges}'
