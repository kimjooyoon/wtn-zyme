set -eu
umask 077
test "$#" -eq 0
d=$(mktemp -d "./.zyme-stream.XXXXXXXX")
trap 'rm -r "$d"' EXIT
trap 'exit 1' HUP INT TERM
cat proof/ledger/bundle.smt2 >"$d/eager"
cat proof/ledger/stream.smt2 >"$d/model"
test "$(sed -n '1p' "$d/model")" = '(include "proof/ledger/bundle.smt2")'
cat "$d/eager" >"$d/check"
sed '1d' "$d/model" >>"$d/check"
z3 -T:8 -smt2 "$d/check" >"$d/verdicts" 2>"$d/diagnostics"
test ! -s "$d/diagnostics"
shasum -a 256 "$d/model" "$d/eager" >"$d/hashes"
jq -nce --rawfile hashes "$d/hashes" --rawfile verdicts "$d/verdicts" '
    31 as $lemmas | 24 as $mutants | 26 as $prior | 20 as $controls |
    ($hashes|split("\n")|map(select(length>0)|split(" ")[0])) as $sha |
    (("unsat\n"*$prior)+("sat\n"*$controls)+("unsat\n"*$lemmas)+("sat\n"*$mutants)) as $expected |
    if ($sha|length==2 and all(.[];test("^[0-9a-f]{64}$"))) and $verdicts==$expected then
        {v:1,model:$sha[0],eager:$sha[1],lemmas:$lemmas,mutants:$mutants,
         eager_lemmas:$prior,eager_mutants:$controls,safety:"unsat",counterexamples:"sat",
         scope:"stream_refinement",op:71,rows:[1,512],bytes:262144,dispatch:false,promote:false}
    else
        ($expected|split("\n")) as $want | ($verdicts|split("\n")) as $seen |
        ([range(0;$want|length) | select($seen[.]!=$want[.])][0] // ($want|length)) as $i |
        error(["stream_proof_rejected",$i+1,
          ($seen[$i]|if IN("timeout","unknown","unsat","sat") then . else "invalid" end)]|tojson)
    end'
