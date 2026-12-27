set -eu
umask 077
test "$#" -eq 0
d=$(mktemp -d "./.zyme-period.XXXXXXXX")
trap 'rm -r "$d"' EXIT
trap 'exit 1' HUP INT TERM
cat proof/ledger/Period.smt2 >"$d/model"
z3 -T:8 -smt2 "$d/model" >"$d/verdicts" 2>"$d/diagnostics"
test ! -s "$d/diagnostics"
sha256sum <"$d/model" >"$d/hash"
read -r model rest <"$d/hash"
jq -nce --arg model "$model" --rawfile verdicts "$d/verdicts" '
    35 as $lemmas | 26 as $mutants |
    (("unsat\n"*$lemmas)+("sat\n"*$mutants)) as $expected |
    if ($model|test("^[0-9a-f]{64}$")) and $verdicts==$expected then
        {v:1,op:[64,98],model:$model,lemmas:$lemmas,mutants:$mutants,
         safety:"unsat",counterexamples:"sat",dispatch:false,promote:false}
    else
        ($expected|split("\n")) as $want | ($verdicts|split("\n")) as $seen |
        ([range(0;$want|length) | select($seen[.]!=$want[.])][0] // ($want|length)) as $i |
        error(["period_proof_rejected",$i+1,
            ($seen[$i]|if IN("timeout","unknown","unsat","sat") then . else "invalid" end)]|tojson)
    end'
