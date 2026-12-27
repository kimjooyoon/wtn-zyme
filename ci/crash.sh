set -eu
umask 077
test "$#" -eq 0
z=${ZYME:-target/debug/wtn-zyme}
model=proof/ledger/crash.smt2
d=$(mktemp -d "./.zyme-crash.XXXXXXXX")
trap 'rm -r "$d"' EXIT
run_crash_batch() {
    jq -L ci -ce 'include "crash"; request' "$d/$1.cases" >"$d/requests"
    "$z" 0 <"$d/requests" >"$d/replies"
    jq -L ci -cse --slurpfile cases "$d/$1.cases" 'include "crash"; collect($cases)' "$d/replies" >"$d/$1"
}
jq -L ci -cne 'include "crash"; write_cases' >"$d/write.cases"
run_crash_batch write
jq -L ci -cne --slurpfile w "$d/write" 'include "crash"; select_cases(roots($w))' >"$d/select.cases"
run_crash_batch select
jq -L ci -cne --slurpfile w "$d/write" --slurpfile s "$d/select" '
    include "crash"; resume_cases(roots($w);$s)' >"$d/resume.cases"
run_crash_batch resume
jq -L ci -cne --slurpfile w "$d/write" --slurpfile s "$d/select" --slurpfile r "$d/resume" '
    include "crash"; open_cases($w;$s;$r)' >"$d/open.cases"
run_crash_batch open
jq -L ci -cse --slurpfile w "$d/write" '
    include "crash"; roots($w) as $roots |
    insist([.[]|select(.[0]==887 and .[2]!="shape")]|group_by([.[1][0],.[2][:3]])|
        all(.[];(map(.[2][3])|unique|length)==1)) |
    .[] | measure($roots)' "$d/write" "$d/select" "$d/resume" "$d/open" >"$d/tests"
jq -L ci -cse 'include "crash"; summary' "$d/tests" >"$d/counts"
cat "$model" >"$d/queries"
for mutant in retry-mutant skip-mutant early-mutant; do
    printf '%s\n' '(push)' "(assert $mutant)" '(check-sat)' '(pop)'
done >>"$d/queries"
printf '%s\n' '(assert (or' >>"$d/queries"
jq -er '.tests[]' "$d/tests" >>"$d/queries"
printf '%s\n' '))' '(check-sat)' >>"$d/queries"
z3 -T:8 -smt2 "$d/queries" >"$d/answers"
test "$(cat "$d/answers")" = "$(printf '%s\n' unsat sat sat sat unsat)"
shasum -a 256 <"$model" >"$d/hash"
jq -ce --arg model "$(cut -d' ' -f1 "$d/hash")" --rawfile answers "$d/answers" '
    ($answers|split("\n")) as $a |
    select($model|test("^[0-9a-f]{64}$")) |
    {v:1,model:$model,scope:"synthetic_74_bytes_10_frames_3_unique_groups",synthetic:true,
     safety:$a[0],mutant:$a[1],mutants:{retry:$a[1],skip_gap:$a[2],early_group:$a[3]},
     refinement:$a[4],retry:false,authority:[],dispatch:false,promote:false} + .' "$d/counts"
