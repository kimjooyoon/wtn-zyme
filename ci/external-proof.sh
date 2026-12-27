set -eu
umask 077
test "$#" -eq 0
d=$(mktemp -d "./.zyme-external.XXXXXXXX")
trap 'rm -r "$d"' EXIT
trap 'exit 1' HUP INT TERM
cat proof/ledger/External.smt2 >"$d/model"
z3 -T:8 -smt2 "$d/model" >"$d/verdicts" 2>"$d/diagnostics"
test ! -s "$d/diagnostics"
shasum -a 256 <"$d/model" >"$d/hash"
jq -nce --arg model "$(cut -d' ' -f1 "$d/hash")" --rawfile verdicts "$d/verdicts" '
    29 as $lemmas | 28 as $mutants |
    if ($model|test("^[0-9a-f]{64}$")) and
       $verdicts==(("unsat\n"*$lemmas)+("sat\n"*$mutants)) then
        {v:1,model:$model,lemmas:$lemmas,mutants:$mutants,safety:"unsat",counterexamples:"sat",
         scope:"external_listed_review",identity:"exact",amount:"u64",net_saved:"i128",sample:50,
         authority:[],dispatch:false,retry:false,promote:false}
    else
        ($verdicts|split("\n")) as $seen |
        ([range(0;$lemmas+$mutants) |
          select($seen[.]!=(if .<$lemmas then "unsat" else "sat" end))][0] // ($lemmas+$mutants)) as $i |
        error(["external_proof_rejected",$i+1,
          ($seen[$i]|if IN("timeout","unknown","unsat","sat") then . else "invalid" end)]|tojson)
    end'
