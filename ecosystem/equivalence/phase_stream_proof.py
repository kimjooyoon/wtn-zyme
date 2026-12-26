import copy

from holdings_proof import solve


def transition(channel, code):
    _, (_, reads, body, outputs, pool, graph) = channel(12, code)
    assert graph[:2] == [1, 0] and not reads and not pool
    assert [x[0] for x in outputs] == [0, 0, 0, 9]
    nodes, roots = graph[2:]
    assert roots == list(range(len(body), len(body) + 4))
    q = ["(set-logic QF_LIA)"] + [f"(declare-const p{i} Int)" for i in range(6)]
    q.extend(
        [
            "(assert (<= 0 p1 p0 32768))",
            "(assert (<= 0 p2 12))",
            "(assert (= (= p0 0) (= p2 0)))",
            "(assert (= (= p0 0) (= p1 0)))",
            "(assert (<= 1 p3 12))",
            "(assert (<= 1 p4 (- 32768 p0)))",
            "(assert (<= 0 p5 p0))",
            "(define-fun total () Int (+ p0 p4))",
            "(define-fun groups () Int (+ p1 (ite (= p2 p3) 0 1)))",
            "(define-fun compact () Bool (< (+ 10 (* 7 groups)) total))",
        ]
    )
    errors = []
    for j, (op, x, y) in enumerate(body):
        kind, inst, ty, effect, imm, refs = nodes[j]
        assert kind == 2 and op == inst and effect == 0
        if op in (1, 10):
            assert imm == x and not refs
            term = str(x) if op == 1 else f"p{x}"
        else:
            assert refs == [x, y] and max(refs) < j
            if op == 45:
                term = f"(ite v{x} v{y} 0)"
            else:
                if op == 34:
                    assert body[x][0] == 1 or body[y][0] == 1
                symbol = {32: "+", 33: "-", 34: "*", 35: ">=", 40: "="}[op]
                term = f"({symbol} v{x} v{y})"
        sort = {1: "Int", 4: "Bool"}[ty]
        q.append(f"(define-fun v{j} () {sort} {term})")
        if ty == 1:
            errors.append(f"(not (<= 0 v{j} 18446744073709551615))")
    expected = ["total", "groups", "(+ p5 p4)", "compact"]
    for root, (tag, n, _), ty, want in zip(roots, outputs, [1, 1, 1, 4], expected):
        assert nodes[root] == [3, tag, ty, 0, 0, [n]]
        errors.append(f"(distinct v{n} {want})")
    errors.extend(["(not (<= 1 groups total 32768))", "(not (<= 1 (+ p5 p4) total))"])
    q.append("(assert (or " + " ".join(errors) + "))")
    return "\n".join([*q, "(check-sat)", ""])


def prove(channel, code, job):
    alt = copy.deepcopy(job)
    alt[3] = alt[3][:17] + [[36, 16, 9], [40, 17, 16], [48, 9], [48, 13], [48, 14], [54, 18]]
    _, arity, query = channel(27, code, channel(19, alt)[1])
    assert arity == 6
    other = copy.deepcopy(job)
    other[3][8] = [1, 10]
    mutant = channel(19, other)[1]
    pair = [channel(34, p, [0, 0, 0, 1, 17, 0], [])[3][-1][-1] for p in [code, mutant]]
    assert pair == [[5, False], [5, True]]
    return [
        solve(transition(channel, code), b"unsat"),
        solve(query, b"unsat"),
        solve(transition(channel, mutant), b"sat"),
    ]
