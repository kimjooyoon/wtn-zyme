set -eu
proof=source/src/plan/decision.smt2
result=$(
    {
        cat "$proof"
        jq -er '
            select((.thresholds|length)==10 and (.targets|type)=="number" and
                .targets>0 and .targets==(.targets|floor) and
                all(.thresholds[]; type=="number" and .==floor and .>0) and
                all([.done,.outside,.progress,(.next//100),(.needed//0)][];type=="number" and .==floor and .>=0)) |
            .targets as $n | .thresholds as $cuts |
            "(assert (= n \($n)))", "(push)", "(assert (or",
            (range(1;11) as $i | $cuts[$i-1] as $k |
             "(xor (>= done \($k)) (>= (* 10 done) (* \($i) n)))",
             "(xor (< rank \($k)) (< (* 10 rank) (* \($i) n)))"),
            "))", "(check-sat)", "(pop)",
            "(assert (= done \(.done)))", "(assert (= outside \(.outside)))",
            "(assert (= demand (* n \(((.next//100)/10)))))",
            "(assert (or (not capacity) (not (= (- cut inside) \(.needed//0)))",
            "(not (= \(.progress) (* 10 (div (* inside 10) \($n)))))))", "(check-sat)"' "$1"
    } | z3 -T:5 -in
)
test "$result" = "$(printf '%s\n' unsat sat unsat sat unsat sat unsat unsat)"
test "$(z3 -T:5 -smt2 source/src/plan/batch.smt2)" = "$(printf '%s\n' unsat unsat sat sat sat)"
