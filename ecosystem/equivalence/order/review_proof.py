from copy import deepcopy
from itertools import product
from holdings_proof import solve
from model import digest, packed

MAX = 2**64 - 1


def obligation(channel, code):
    _, (version, reads, body, outputs, pool, graph) = channel(12, code)
    assert version == 4 and not reads and not pool and graph[:2] == [1, 0]
    nodes, roots = graph[2:]
    assert len(nodes) == len(body) + 7 and roots == list(range(len(body), len(nodes)))
    assert [r[0] for r in outputs] == [0, 0, 9, 0, 0, 0, 9]
    query = ["(set-logic QF_LIA)"]
    for i in range(5):
        query += [f"(declare-const p{i} Int)", f"(assert (<= 0 p{i} {1 if i>=3 else MAX}))"]
    query += [
        f"(assert (< (+ p0 p1) {MAX}))",
        "(define-fun good () Bool (and (= p3 1) (= p4 0)))",
        "(define-fun yes () Int (+ p0 (ite good 1 0)))",
        "(define-fun no () Int (+ p1 (ite good 0 1)))",
        "(define-fun loss () Int (- p2 no))",
        "(define-fun count () Int (- yes no))",
    ]
    errors = []
    for i, (op, x, y) in enumerate(body):
        tag, inst, kind, effects, value, deps = nodes[i]
        assert tag == 2 and op == inst and effects == 0
        if op in (1, 10):
            assert not deps and value == x and (op == 1 or x < 5)
            expr = str(x) if op == 1 else f"p{x}"
        else:
            assert deps == [x, y] and max(x, y) < i and value == 0
            a, b = f"v{x}", f"v{y}"
            expr = {
                32: f"(+ {a} {b})",
                35: f"(>= {a} {b})",
                40: f"(= {a} {b})",
                41: f"(and {a} {b})",
                43: f"(ite (>= {a} {b}) (- {a} {b}) 0)",
                45: f"(ite {a} {b} 0)",
            }[op]
        sort = {1: "Int", 4: "Bool"}[kind]
        query.append(f"(define-fun v{i} () {sort} {expr})")
        if kind == 1:
            errors.append(f"(not (<= 0 v{i} {MAX}))")
    wanted = [
        "yes",
        "no",
        "(>= (- count loss) 100)",
        "(ite (> count 0) count 0)",
        "(ite (< count 0) (- count) 0)",
        "(+ p0 p1 1)",
        "(>= count 100)",
    ]
    for root, (tag, index, _), expected in zip(roots, outputs, wanted):
        assert nodes[root] == [3, tag, 4 if tag == 9 else 1, 0, 0, [index]]
        errors.append(f"(distinct v{index} {expected})")
    query += ["(assert (or " + " ".join(errors) + "))", "(check-sat)", ""]
    return "\n".join(query)


def verify(channel, spec):
    code = channel(19, spec["policy"])[1]
    assert code == spec["code"]
    mutant = deepcopy(spec["policy"])
    constants = [node for node in mutant[3] if node == [1, 100]]
    assert len(constants) == 1
    constants[0][1] = 99
    alternate = channel(19, mutant)[1]
    assert alternate != code
    bound = solve(obligation(channel, code), b"unsat")
    witness = solve(obligation(channel, alternate), b"sat")
    trace = []
    for pos, neg, against, paid, opposed in product(
        [0, 1, 98, 99, 100, 101, MAX - 1], [0, 1, 2, MAX - 1], [0, 1, 2, 100, MAX], range(2), range(2)
    ):
        if pos + neg >= MAX:
            continue
        inputs = [pos, neg, against, paid, opposed]
        good = paid and not opposed
        up = pos + good
        down = neg + (not good)
        count = up - down
        stop = count - (against - down) >= 100
        expected = [
            [0, up],
            [0, down],
            [5, stop],
            [0, max(count, 0)],
            [0, max(-count, 0)],
            [0, up + down],
            [5, count >= 100],
        ]
        assert channel(34, code, inputs, [])[3] == [1, expected]
        trace.append([inputs, expected])
    return [bound, witness, len(trace), digest(packed(trace))]
