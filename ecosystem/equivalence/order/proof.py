from copy import deepcopy
from hashlib import sha256
import os
from struct import pack
import subprocess

from holdings_proof import solve
from model import digest, packed

MAX = 2**64 - 1


def smt(job, body, outputs):
    constraints = ["(set-logic QF_LIA)"]
    for i in range(4):
        constraints.extend([f"(declare-const p{i} Int)", f"(assert (<= 0 p{i} {MAX}))"])
    constraints.append("(assert (<= p1 p0))")
    if job == 3:
        constraints.extend(["(assert (<= p3 1))", f"(assert (<= (+ p0 p2) {MAX}))"])
        expected = ["(+ p0 p2)", "(+ p1 (ite (= p3 1) 0 p2))"]
    else:
        constraints.extend(
            [
                "(assert (<= p2 p3))",
                f"(assert (<= (+ p0 p1) {MAX}))",
                "(define-fun free () Int (- p3 p2))",
                "(define-fun spent () Int (ite (< free p0) free p0))",
            ]
        )
        expected = [
            "p3",
            "(ite (< p3 (+ p0 p1)) (- (+ p0 p1) p3) 0)",
            "(>= p3 p0)",
            "(ite (>= p3 p0) spent 0)",
            "(ite (>= p3 p0) (- p0 spent) 0)",
        ]
    errors = []
    for i, (code, a, b) in enumerate(body):
        x, y = f"v{a}", f"v{b}"
        if code == 10:
            formula = f"p{a}"
        elif code == 16:
            assert job == 4 and a == 0
            formula = "p3"
        elif code == 1:
            formula = str(a)
        else:
            assert max(a, b) < i
            formula = {
                32: f"(+ {x} {y})",
                33: f"(- {x} {y})",
                35: f"(>= {x} {y})",
                36: f"(ite (< {x} {y}) {x} {y})",
                40: f"(= {x} {y})",
                43: f"(ite (> {x} {y}) (- {x} {y}) 0)",
                45: f"(ite {x} {y} 0)",
                46: f"(xor {x} {y})",
            }[code]
        sort = "Bool" if code in (35, 40, 46) else "Int"
        constraints.append(f"(define-fun v{i} () {sort} {formula})")
        if sort == "Int":
            errors.append(f"(not (<= 0 v{i} {MAX}))")
    assert len(outputs) == len(expected)
    errors.extend(f"(distinct v{idx} {expr})" for (_, idx, _), expr in zip(outputs, expected))
    return "\n".join([*constraints, "(assert (or " + " ".join(errors) + "))", "(check-sat)", ""])


def verify(channel, spec):
    shape = channel(51)
    assert shape[3][3:5] == spec["catalog"] and spec["compose"] in shape[4]
    proof = []
    for job in (3, 4):
        _, pin, source = channel(29, job)
        assert pin == bytes(shape[3][job][-1]).hex() == digest(packed(source))
        _, (arity, reads, body, outputs, _, graph) = channel(12, source[3])
        assert arity == 4 and reads == ([] if job == 3 else ["balance p"])
        assert graph[:2] == [1, len(reads)] and len(graph[2]) == len(reads) + len(body) + len(outputs)
        assert [entry[1] for entry in graph[2] if entry[0] == 2] == [item[0] for item in body]
        mutant = deepcopy(body)
        if job == 3:
            mutant[2][2] = 0
        else:
            mutant[4][1:] = mutant[4][:0:-1]
        proof.append(
            [job, solve(smt(job, body, outputs), b"unsat"), solve(smt(job, mutant, outputs), b"sat")]
        )
    batch = bytearray()
    answers = bytearray()
    count = 0
    for items in [[], [(2, 0)], [(2, 1)], [(15, 0), (11, 1), (5, 0)], [(MAX // 2, 0)], [(MAX, 1)]]:
        cost = sum(a for a, _ in items)
        stake = sum(a for a, proof in items if not proof)
        for balance in sorted({0, 1, max(0, cost - 1), cost, max(0, cost + stake - 1), cost + stake, MAX}):
            for earned in sorted({0, balance // 2, balance}):
                batch.extend(pack("<IQQ", len(items), earned, balance))
                for item in items:
                    batch.extend(pack("<QB", *item))
                free = min(cost, balance - earned) if cost <= balance else 0
                answers.extend(
                    pack(
                        "<7Q",
                        cost,
                        stake,
                        balance,
                        max(0, cost + stake - balance),
                        int(balance >= cost),
                        free,
                        cost - free if cost <= balance else 0,
                    )
                )
                count += 1
    prefix = bytes([147, 51, 68, 198])

    def frame(data):
        return pack("<I", len(data) + 8) + prefix + pack(">I", len(data)) + data

    proc = subprocess.run(
        [os.environ["ZYME"]], input=frame(batch), capture_output=True, timeout=20, check=True
    )
    assert proc.stdout == frame(answers) and not proc.stderr
    return [proof, count, sha256(proc.stdout).hexdigest()]
