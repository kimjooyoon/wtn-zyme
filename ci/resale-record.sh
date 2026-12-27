set -eu
test "$#" = 2
d=$1
rev=$2
tmp=$(mktemp -d "${TMPDIR:-/tmp}/zyme-resale-record.XXXXXXXX")
trap 'rm -r "$tmp"' EXIT
trap 'exit 1' HUP INT TERM
git --no-replace-objects show "$rev:ci/resale.json" >"$tmp/expected"
git --no-replace-objects show "$rev:proof/ledger/Resale.smt2" >"$tmp/model"
hash=$(shasum -a 256 <"$tmp/model")
jq -se --slurpfile expected "$tmp/expected" --slurpfile graph "$d/62.json" --arg model "${hash%% *}" '
    length==2 and ($expected|length)==1 and ($graph|length)==1 and
    ($expected[0]=={source:["wtn","wtn",$graph[0].repo.wtn[0]],observed:.[0],proof:.[1]}) and
    (.[0][:2]==[62,17] and .[0][-2:]==["unverified",false]) and
    (.[1]|.model==$model and .safety=="unsat" and .counterexamples=="sat" and
      .op==[62,17] and .authority==[] and .dispatch==false and .promote==false)' \
    "$d/resale.json" "$d/resale-proof.json" >/dev/null
