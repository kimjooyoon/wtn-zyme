set -eu
umask 077
test "$#" -eq 0
model=proof/ledger/cycle.smt2
d=$(mktemp -d "./.zyme-cycle.XXXXXXXX")
trap 'rm -r "$d"' EXIT
cat "$model" >"$d/model"
z3 -T:8 -smt2 "$d/model" >"$d/verdicts" 2>"$d/diagnostics"
test ! -s "$d/diagnostics"
shasum -a 256 <"$d/model" >"$d/hash"
jq -nce --arg model "$(cut -d' ' -f1 "$d/hash")" --rawfile verdicts "$d/verdicts" '
    15 as $lemmas | 15 as $mutants |
    if ($model|length==64 and test("^[0-9a-f]+$")) and
       $verdicts==(("unsat\n"*$lemmas)+("sat\n"*$mutants)) then
        {v:1,model:$model,safety:"unsat",lemmas:$lemmas,mutants:$mutants,counterexamples:"sat",
         scope:"cycle_read_contract",op:[64,77],frame_version:1,rows:[1,65536],period:[1,256],
         frame_bytes:[10,1285],retry:false,dispatch:false,promote:false,authority:[]}
    else
        ($verdicts|split("\n")) as $seen |
        ([range(0;$lemmas+$mutants) |
          select($seen[.]!=(if .<$lemmas then "unsat" else "sat" end))][0] // ($lemmas+$mutants)) as $i |
        error(["cycle_proof_rejected",$i+1,
          ($seen[$i]|if IN("timeout","unknown","unsat","sat") then . else "invalid" end)]|tojson)
    end'
