set -eu
umask 077
test "$#" -eq 0
z=${ZYME:-target/debug/wtn-zyme}
model=proof/ledger/race.smt2
d=$(mktemp -d "./.zyme-race.XXXXXXXX")
trap 'rm -r "$d"' EXIT
race_batch() {
    jq -L ci -ce 'include "race"; request' "$d/$1.cases" >"$d/requests"
    "$z" 0 <"$d/requests" >"$d/answers"
    jq -L ci -cse --slurpfile cases "$d/$1.cases" 'include "race"; collect($cases)' "$d/answers" >"$d/$1"
}
jq -L ci -cne 'include "race"; queue' >"$d/queue.cases"
race_batch queue
jq -L ci -cne --slurpfile scheduled "$d/queue" '
    include "race"; races($scheduled),examples,rejected' >"$d/check.cases"
race_batch check
cat "$d/queue" "$d/check" >"$d/trace"
jq -L ci -ce 'include "race"; observations' "$d/trace" >"$d/checks"
jq -L ci -cse 'include "race"; summary' "$d/checks" >"$d/counts"
cat "$model" >"$d/query"
for mutant in compare-only partial-write stale-write retry-unknown replay-id inverted-tie; do
    printf '%s\n' '(push)' "(assert $mutant)" '(check-sat)' '(pop)'
done >>"$d/query"
printf '%s\n' '(push)' '(assert (or' >>"$d/query"
jq -r '.tests[]' "$d/checks" >>"$d/query"
printf '%s\n' '))' '(check-sat)' '(pop)' >>"$d/query"
jq -L ci -rse 'include "race"; "(assert \(changed_tip))","(check-sat)"' "$d/checks" >>"$d/query"
z3 -T:8 -smt2 "$d/query" >"$d/results"
test "$(cat "$d/results")" = "$(printf '%s\n' unsat sat sat sat sat sat sat unsat sat)"
shasum -a 256 <"$model" >"$d/model"
shasum -a 256 <"$d/trace" >"$d/native"
jq -ce --arg model "$(cut -d' ' -f1 "$d/model")" --arg native "$(cut -d' ' -f1 "$d/native")" \
    --rawfile results "$d/results" '
    ($results|split("\n")) as $z |
    select([$model,$native]|all(.[];test("^[0-9a-f]{64}$"))) |
    {v:1,model:$model,native:$native,scope:"synthetic_queue_and_revision_guards",synthetic:true,
     safety:$z[0],mutants:{compare_only:$z[1],partial_write:$z[2],stale_write:$z[3],
     retry_unknown:$z[4],duplicate_id:$z[5],inverted_tie:$z[6]},
     refinement:$z[7],changed_tip:$z[8],retry:false,dispatch:false,promote:false,authority:[]} + .' "$d/counts"
