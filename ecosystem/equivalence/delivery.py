from copy import deepcopy
from hashlib import sha256
from itertools import product
import json
import os
from pathlib import Path
from statistics import median
from struct import pack
import subprocess
from tempfile import TemporaryDirectory

import then
from check import Channel, environment, wtn
from settlement.pinned import release_pins as pins
from holdings_proof import solve
from model import BASE, OPS, digest, packed, reference, schema, types
from offers import sample, score

DATA = (BASE / "delivery.json").read_bytes()
SPEC = json.loads(DATA)
CASES = json.loads((BASE / "delivery.cases.json").read_bytes())
BINARY = BASE / "target/release/delivery"


def word(text):
    data = text.encode()
    return pack("<H", len(data)) + data


def encode(step):
    cond, _, op, *args = step
    out = bytearray([op + 128 * cond])
    if op < 19:
        kinds = types(op, args)
        out.append(OPS[op][2].index("".join(map(str, kinds))))
        for kind, arg in zip(kinds, args):
            if not kind:
                out.extend(pack("<Q", arg if type(arg) == int else sum(arg[1:])))
            else:
                out.extend(word(arg if type(arg) == str else bytes.fromhex(arg[1]).decode()))
    elif op == 48:
        ident, who, n, rules = args
        out.extend(word(ident) + word(who) + pack("<Q", n) + word(rules))
    elif op == 49:
        ident, who, *texts = args
        out.extend(word(ident) + word(who) + pack("<H", len(texts)) + b"".join(map(word, texts)))
    else:
        out.append(len(args))
        out.extend(b"".join(map(word, args)))
    return bytes(out)


def envelope(data):
    return pack("<I", len(data) + 8) + bytes(SPEC["head"]) + pack(">I", len(data)) + data


def packet(steps):
    return envelope(sha256(DATA).digest() + pack("<I", len(steps)) + b"".join(map(encode, steps)))


def command(step):
    cond, _, op, *args = step
    prefix = b"then " if cond else b""
    if op < 19:
        return prefix + b"add " + reference([[op, *args]])
    if op in (48, 49):
        verb = "want" if op == 48 else "give"
        return prefix + (" ".join([verb, *map(str, args[:-1])]) + " ").encode() + packed(args[-1]) + b"\n"
    return prefix + (" ".join([then.SPEC["ops"][op - 32], *args]) + "\n").encode()


def native(root, wire):
    return subprocess.run(
        [BINARY, "3"], cwd=root, input=wire, capture_output=True, env=environment(root), timeout=30
    )


def status(row):
    error = row.get("error") if type(row) == dict else None
    return 1 if error is None else 2 if error == "previous_call_failed" else 0


def assertions(steps, answer):
    rows = answer.splitlines()
    assert len(rows) == len(steps) and answer.endswith(b"\n")
    previous = False
    counts = [0, 0, 0]
    ledger = bytearray()
    for i, (step, line) in enumerate(zip(steps, rows)):
        cond, expect, op, *args = step
        row = json.loads(line)
        got = status(row)
        assert got == expect and (got == 2) == bool(cond and not previous), (i, step[:5], line[:150])
        counts[got] += 1
        previous = got == 1
        if not previous:
            continue
        if op < 19:
            assert row["added"] == 1
            ledger.extend(reference([[op, *args]]))
        elif op == 48:
            ident, who, n, rules = args
            rules = rules.rstrip()
            assert (row["offered"], row["rules"]) == (ident, rules)
            value = rules.encode().hex()
            ledger.extend(reference([[7, [3, value]], [4, ident, who, n, [5, value]]]))
        elif op == 49:
            ident, who, text = args
            assert row["given"] == ident
            if "paid_on_day" in row:
                assert row["paid_on_day"] >= 1 and "paid_to" not in row
                event = 6
            else:
                assert row["paid_to"] == who
                event = 8
            ledger.extend(reference([[event, ident, who, [3, text.encode().hex()]]]))
    return bytes(ledger), counts


def compare(root, steps, source, binary, trace, replayed=None):
    a, b = root / "w", root / "z"
    a.mkdir()
    b.mkdir()
    rc, reply = wtn(a, "batch", source)
    assert rc == 0
    log, counts = assertions(steps, reply)
    then.files(a, log)
    result = native(b, binary)
    assert not result.returncode and not result.stderr, (result.returncode, result.stderr[:120])
    if result.stdout != reply:
        for i, (x, y) in enumerate(zip(reply.splitlines(), result.stdout.splitlines())):
            assert x == y, (i, steps[i][:5], x[:160], y[:160])
        raise AssertionError((len(reply), len(result.stdout)))
    then.files(b, log)
    roots = [a, b]
    if replayed:
        z, adaptive = replayed
        assert adaptive == reply
        roots.append(z)
    queries = b"audit\nphase_totals\noffers\nfunds\n"
    state, view = wtn(a, "snapshot", queries)
    assert state == 0
    audit = json.loads(view.splitlines()[0])
    assert audit["adds_up"] is True and audit["issued"] == sum(audit["places"].values())
    for root in roots:
        then.files(root, log)
        if root != a:
            assert wtn(root, "snapshot", queries) == (state, view)
            then.files(root, log)
    trace.update(packed([len(steps), counts, digest(log), digest(reply), digest(view)]))
    return [
        len(steps),
        counts[1],
        counts[0],
        counts[2],
        log.count(b"\n"),
        len(log),
        digest(log),
        digest(reply),
        trace.hexdigest(),
    ], (source, binary, reply, log)


def replay(ident, steps, prefixes=False):
    trace = sha256()
    for n in range(1 if prefixes else len(steps), len(steps) + 1):
        part = steps[:n]
        with TemporaryDirectory() as tmp:
            row, data = compare(
                Path(tmp).resolve(), part, b"".join(map(command, part)), packet(part), trace
            )
    return [ident, *row], data


def limits():
    return [
        [0, 1, 1, "p", 250],
        [1, 0, 48, "beyond", "p", 10, "has " + "x" * 4093],
        [0, 1, 48, "edge", "p", 17, "has " + "x" * 4092],
        [1, 0, 49, "edge", "m", "x" * 4097],
        [0, 1, 49, "edge", "m", "x" * 4096],
        [1, 1, 38, "edge"],
        [1, 1, 48, "a", "p", 4, "starts error"],
        [1, 1, 49, "a", "m", 'error: ok\nadd grant p 100\n말\x00\t"#'],
        [1, 1, 38, "a"],
        [1, 1, 17],
        [1, 1, 32],
    ]


def work(n):
    steps = [[0, 1, 1, "p", 25000000], [1, 1, 1, "m", 25000000], [1, 1, 12, "j"]]
    for i in range(n):
        key = f"t{i}"
        reward = 10 + (i * 97) % 143
        text = f"{key}\n내용 {i}"
        if i % 4 == 0:
            steps.extend(
                [
                    [1, 1, 4, key, "p", reward, "m"],
                    [1, 1, 49, key, "m", text],
                    [1, 1, 13, key, "p"],
                    [1, 1, 15, key, "j"],
                ]
            )
        else:
            rules = f"starts {key}; lines = 2"
            steps.extend(
                [
                    [1, 1, 48, key, "p", reward, rules],
                    [1, 0, 49, key, "m", key],
                    [1, 2, 38, key],
                    [0, 1, 49, key, "m", text],
                    [1, 1, 39, "check-" + digest(rules.encode())],
                ]
            )
        steps.extend([[1, 1, 38, key], [1, 1, 34, key]])
        if i % 32 == 31:
            steps.append([0, 1, 17])
    steps.append([1, 1, 32])
    return steps


def adaptive(n, winner):
    candidates = [f"id={i}\nanswer={i:04}" for i in range(1, n + 1)]
    rule = f"lines = 2; starts id=; ends ={winner:04}"
    setup = [[0, 1, 1, "p", 400], [1, 1, 48, "r", "p", 17, rule]]
    request = packet([*setup, [0, int(winner > 0), 49, "r", "m", *candidates]])
    expanded = setup[:]
    messages = []
    answers = []
    with TemporaryDirectory() as tmp:
        root = Path(tmp).resolve()
        w = root / "adaptive"
        w.mkdir()
        for i, text in enumerate(candidates, 1):
            attempt = [0, int(winner == i), 49, "r", "m", text]
            message = b"".join(map(command, setup if i == 1 else [])) + command(attempt)
            rc, out = wtn(w, "batch", message)
            assert rc == 0 and len(out.splitlines()) == (3 if i == 1 else 1)
            expanded.append(attempt)
            messages.append(message)
            answers.append(out)
            if status(json.loads(out.splitlines()[-1])) == 1:
                break
        assert len(messages) == (winner or n)
        row, _ = compare(root, expanded, b"".join(messages), request, sha256(), (w, b"".join(answers)))
    return {
        "n": n,
        "winner": winner,
        "dependent": score(len(messages), 1, 100),
        "static": score(1, 1, 100),
        "bytes": [sum(map(len, messages)), len(request)],
        "trace": row,
    }


def grouped():
    plans = [
        (
            [[0, 1, 1, "p", 500], [1, 1, 1, "m", 250], [1, 1, 4, "a", "p", 12]],
            ["a", "m"],
            ["x", "y"],
            [1],
            1,
        ),
        ([[0, 1, 1, "p", 500], [1, 1, 4, "a", "p", 12]], ["a", "m"], ["x", "y"], [0], 1),
        ([[0, 1, 1, "p", 500]], ["missing", "m"], ["x", "y"], [0], 1),
        (
            [[0, 1, 1, "p", 500], [1, 1, 48, "x", "p", 12, "has pass"]],
            ["x", "m"],
            ["fail", "pass", "pass"],
            [0, 1],
            1,
        ),
        ([[0, 1, 1, "p", 500], [1, 1, 48, "x", "p", 12, "has pass"]], ["x", "m"], ["", "no"], [0, 0], 1),
        (
            [[0, 1, 1, "p", 500], [1, 1, 48, "x", "p", 12, "has pass"], [1, 1, 5, "x", "p"]],
            ["x", "m"],
            ["pass", "pass"],
            [0],
            1,
        ),
        ([[0, 0, 48, "x", "p", 12, "has pass"]], ["x", "m"], ["pass", "no"], [2], 1),
    ]
    answers = []
    for setup, who, choices, expected, cond in plans:
        calls = [[cond if i == 0 else 0, v, 49, *who, choices[i]] for i, v in enumerate(expected)]
        end = [[1, 1 if expected[-1] == 1 else 2, 32], [0, 1, 32]]
        steps = [*setup, *calls, *end]
        binary = packet([*setup, [cond, expected[-1], 49, *who, *choices], *end])
        with TemporaryDirectory() as tmp:
            row, _ = compare(Path(tmp).resolve(), steps, b"".join(map(command, steps)), binary, sha256())
        answers.append(row)
    return answers


def previous():
    fixed = json.loads((BASE / "then.expected.json").read_bytes())
    results = []
    for ident, steps in then.CASES:
        converted = [[mode % 2, ok, op + 32 * (mode // 2), *args] for mode, ok, op, *args in steps]
        row, _ = replay(ident, converted)
        frozen = next(r for r in fixed["cases"] if r[0] == ident)
        assert [*row[:2], row[3], row[2], *row[4:9]] == frozen[:9]
        results.append(row)
    return results


def templates(channel):
    table = channel(44)[1]
    assert table == schema() and digest(packed(table)) == SPEC["schema"]
    seen = set()
    for op, variant, kinds, program, pin in SPEC["templates"]:
        assert (op, variant) not in seen
        seen.add((op, variant))
        _, key, (params, nodes, roots) = channel(45, program)
        assert key == bytes(pin).hex() == digest(packed([1, table, program]))
        assert params == [min(n, 3) for n in kinds]
        if op < 19:
            assert kinds == table[op][3][variant]
            events = [op]
        elif op == 48:
            events = [7, 4]
        else:
            events = [6] if variant else [6, 8]
        assert len(events) == len(roots)
        prior = None
        for event, index in zip(events, roots):
            assert nodes[index][2] == [event, table[event][2], prior]
            prior = index
    expected = {(i, v) for i, _, _, forms in table for v in range(len(forms))}
    assert seen == expected | {(48, 0), (49, 0), (49, 1)}
    return len(seen)


def decision(channel):
    _, code, arity, reads, effects, _ = channel(19, SPEC["job"])
    assert (code, arity, reads, effects) == (SPEC["code"], 6, [], 0)
    other = channel(19, SPEC["alternate"])[1]
    bad = deepcopy(SPEC["job"])
    index, replacement = SPEC["mutant"]
    bad[3][index] = replacement
    mutant = channel(19, bad)[1]
    proof = []
    for program, answer in [(other, b"unsat"), (mutant, b"sat")]:
        _, count, query = channel(27, code, program)
        assert count == 6
        proof.append(solve(query, answer))
    assert proof == SPEC["proof"]
    for flags in product([0, 1], repeat=4):
        for index, total in [[1, 1], [1, 4096], [4096, 4096], [2**64 - 1, 2**64 - 1]]:
            out = channel(34, code, [*flags, index, total], [])[3]
            assert out == [1, [[5, flags[:2] == (1, 1)], [5, flags == (1, 0, 1, 1) and index < total]]]
    return proof


def malformed():
    seed = [0, 1, 1, "a", 9]
    valid = packet([seed, [1, 1, 49, "x", "a", "one", "two"]])
    body = valid[12:]
    bad = [valid[:i] for i in range(len(valid))] + [envelope(body[:i]) for i in range(1, len(body))]
    bad += [valid + b"0", envelope(body + b"0"), valid + valid]
    for i in [0, 4, 5, 6, 7, 8, 12, 43, 44]:
        bad.append(valid[:i] + bytes([valid[i] ^ 1]) + valid[i + 1 :])
    for step in [
        [1, 1, 49, "x", "a"],
        [0, 1, 49, "x", "a", *([""] * 4097)],
        [1, 1, 49, "x", "\nadd day", "ok"],
        [1, 1, 49, "x", "a" * 101, "ok"],
        [1, 1, 48, "", "a", 5, "has x"],
        [1, 1, 48, "x" * 501, "a", 4, "has q"],
        [1, 1, 48, "x #", "a", 5, "has q"],
        [0, 1, 33, "a #"],
        [0, 1, 33],
        [0, 1, 32, "a"],
        [0, 1, 41, "a", "b"],
        [1, 1, 50],
        [0, 1, 7, [3, "0061736d"]],
    ]:
        bad.append(packet([seed, step]))
    bad.extend(
        [
            packet([]),
            valid[:-1] + b"\xff",
            envelope(body[:32] + pack("<I", 65537) + body[36:]),
            packet([seed])[:49] + b"\xff" + packet([seed])[50:],
        ]
    )
    with TemporaryDirectory() as tmp:
        root = Path(tmp).resolve()
        faults = []
        for i, wire in enumerate(bad):
            p = native(root, wire)
            assert p.returncode == 1 and not p.stdout and not list(root.iterdir()), (
                i,
                p.returncode,
                p.stderr[:120],
            )
            code, reason, at = json.loads(p.stderr)
            assert code == -1 and reason > 0 and at >= 0
            faults.append([reason, at])
        sentinel = root / "market.deals"
        sentinel.write_bytes(b"deposit p 3\n")
        p = native(root, valid)
        assert p.returncode == 1 and not p.stdout and json.loads(p.stderr) == [-1, 18, 0]
        assert list(root.iterdir()) == [sentinel] and sentinel.read_bytes() == b"deposit p 3\n"
        faults.append([18, 0])
    return [len(faults), digest(packed(faults))]


def committed():
    import model

    receipts = json.loads((BASE / "receipts.json").read_bytes())
    observed = set()
    rows = []
    for ident, actors, _, _, batches in model.CASES:
        events = [event for ok, *batch in batches if ok for event in batch]
        steps = [[int(i > 0), 1, *event] for i, event in enumerate(events)]
        steps.extend([[1, 1, 32], *[[1, 1, 33, actor] for actor in actors]])
        for op, *args in events:
            observed.add((op, tuple(types(op, args))))
        row, _ = replay(ident, steps)
        r = next(result for result in receipts if result[0] == ident)
        assert row[5:8] == [r[3], r[5], r[6]]
        rows.append(row)
    assert observed == {(op, tuple(f)) for op, _, _, forms in schema() for f in forms}
    return {"forms": len(observed), "rows": rows}


def measure(n, data):
    text, wire, answer, ledger = data
    clock = SPEC["clock"]
    result = {"n": n, "bytes": [len(v) for v in data], "requests": score(*clock["requests"], 100)}
    exe = Path(os.environ["WTN"]).resolve()
    for name, reps, peak in [("ns", "rounds", False), ("rss", "rss_rounds", True)]:
        samples = [[], []]
        for trial in range(clock[reps]):
            for side in (trial % 2, 1 - trial % 2):
                with TemporaryDirectory() as tmp:
                    root = Path(tmp).resolve()
                    cmd, source = [([exe, root, "batch", "-"], text), ([BINARY, "3"], wire)][side]
                    samples[side].append(sample(root, cmd, source, environment(root), answer, peak))
                    then.files(root, ledger)
        result[name] = score(*map(median, samples), 1000)
        result[name + "_samples"] = samples
    return result


def evidence():
    versions = pins()
    with Channel(os.environ["ZYME"]) as channel:
        count = templates(channel)
        proof = decision(channel)
    cases = [replay(ident, steps, True)[0] for ident, steps in [*CASES, [len(CASES), limits()]]]
    choices = [adaptive(*choice) for choice in SPEC["choice"]]
    assert any(item["dependent"][3] for item in choices)
    workloads = [replay(n, work(n)) for n in SPEC["work"]]
    return {
        "peers": versions,
        "spec": digest(DATA),
        "proof": proof,
        "templates": count,
        "cases": cases,
        "prefixes": sum(row[1] for row in cases),
        "choices": choices,
        "grouped": grouped(),
        "malformed": malformed(),
        "previous": previous(),
        "committed": committed(),
        "work": [r for r, _ in workloads],
    }, [d for _, d in workloads]


def verify():
    results, data = evidence()
    assert results == json.loads((BASE / "delivery.expected.json").read_bytes())
    return {**results, "metrics": [measure(n, batch) for n, batch in zip(SPEC["work"], data)]}


if __name__ == "__main__":
    print(packed(verify()).decode())
