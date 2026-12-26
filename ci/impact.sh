set -eu
umask 077
z=${ZYME:-target/release/wtn-zyme}
if [ "${1:-}" = ordered_reuse ]; then
    test "$#" = 2
    jq -sc --arg rev "$2" '[60,"ordered_reuse",$rev,.]' | "$z" 0 | jq -ce 'select(.[0]==60 and .[1][0]==189)'
    exit
fi
out=${1:-target/evidence}
test -x "$z"
ids=$(printf '[60]\n' | "$z" 0 | jq -er 'select(.[0]==60)|.[2][]|numbers')
set --
for id in $ids; do
    case "$id" in ''|*[!0-9]*) exit 1;; esac
    if [ -s "$out/$id.json" ]; then set -- "$@" "$id"; fi
done
test "$#" -gt 0 || exit 0
p=$(mktemp -d "$out/.impact-XXXXXXXX")
trap 'rm -r "$p"' EXIT
rev=${GITHUB_SHA:-$(git rev-parse HEAD)}
hash=$(shasum -a 256 "$z" | cut -d' ' -f1)
jq -cse --arg rev "$rev" --arg bin "$hash" --arg run "${GITHUB_RUN_ID:-local}" --arg job "${GITHUB_JOB:-local}" 'select(length==1)|[$rev,$bin,.[0],$run,$job]' "$out/21.json" >"$p/meta"
for id do
    jq -cse --argjson id "$id" 'select(length==1)|[$id,.[0]]' "$out/$id.json" >>"$p/rows"
done
jq -cs --slurpfile meta "$p/meta" '[60,$meta[0],.]' "$p/rows" >"$p/input"
"$z" 0 <"$p/input" >"$p/output"
jq -se 'length==1 and .[0][0]==60 and (.[0][1]|length)==64' "$p/output" >/dev/null
mv "$p/output" "$out/35.json"
