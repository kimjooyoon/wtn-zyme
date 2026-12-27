set -eu
umask 077
d=$1
z=${ZYME:-target/debug/wtn-zyme}
mkdir -p target
tmp=$(mktemp -d target/zyme-vectors.XXXXXXXX)
trap 'rm -r "$tmp"' EXIT
digest() {
    shasum -a 256 <"$1" | cut -d' ' -f1
}
jq -cse -L ci --slurpfile graph "$d/62.json" --slurpfile plan "$d/plan.json" \
    --slurpfile gate "$d/gate.json" --slurpfile checkpoint "$d/checkpoint.json" \
    --arg gh "$(digest "$d/62.json")" --arg ph "$(digest "$d/plan.json")" '
  include "vectors";
  ($graph|single) as $g | ($plan|single) as $p |
  ($checkpoint|single|origin($p;$g;($gate|single);$gh;$ph)) as $source |
  bound($p;$g) | {source:$source,calls:[frames]}' ci/vectors.jsonl >"$tmp/batch"
jq -ce '.calls[]' "$tmp/batch" >"$tmp/requests"
"$z" 0 <"$tmp/requests" >"$tmp/replies"
jq -cseS -L ci --slurpfile cases ci/vectors.jsonl '
  include "vectors";
  regression($cases)' "$tmp/replies" >"$tmp/checked"
jq -ce --slurpfile batch "$tmp/batch" --arg vectors "$(digest ci/vectors.jsonl)" \
    --arg requests "$(digest "$tmp/requests")" --arg responses "$(digest "$tmp/checked")" '
  {v:1,source:$batch[0].source,accepted:(map(select(has("data")))|length),
   rejected:(map(select(has("fault")))|length),hashes:{$vectors,$requests,$responses},
   authority:"none",dispatch:false,promote:false} |
  select(.accepted==110 and .rejected==110 and all(.hashes[]; test("^[a-f0-9]{64}$")))' "$tmp/checked"
