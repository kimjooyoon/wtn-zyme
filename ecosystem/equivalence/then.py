from copy import deepcopy
from hashlib import sha256
import json
import os
from pathlib import Path
from statistics import median
import subprocess
from tempfile import TemporaryDirectory

from check import Channel, environment, wtn
from settlement.pinned import release_pins as pins
from holdings_proof import solve
from model import BASE, OPS, digest, lower, packed, reference, schema
from offers import sample, score


SPEC = json.loads((BASE / "then.json").read_bytes())
CASES = json.loads((BASE / "then.cases.json").read_bytes())
BINARY = BASE / "target/release/then"


def policy(channel):
    _, code, arity, reads, effects, _ = channel(19, SPEC["policy"])
    assert (code, arity, reads, effects) == (SPEC["code"], 2, [], 0)
    alternate = channel(19, SPEC["alternate"])[1]
    mutant = deepcopy(SPEC["policy"])
    mutant[3][6][0] = 41
    bad = channel(19, mutant)[1]
    result = []
    for candidate, expected in [(alternate, b"unsat"), (bad, b"sat")]:
        _, size, query = channel(27, code, candidate)
        assert size == 2
        result.append(solve(query, expected))
    for cond in range(2):
        for prior in range(2):
            run = cond == 0 or prior == 1
            for kernel in [code, alternate]:
                assert channel(34, kernel, [cond, prior], [])[3] == [1, [[5, run]]]
    return result


def packets(channel, steps):
    events, reads, schedule, commands = {}, {}, [], []
    for mode, expected, op, *args in steps:
        assert mode in range(4) and expected in range(3)
        kind, cond = divmod(mode, 2)
        if kind:
            body = (" ".join([SPEC["ops"][op], *args]) + "\n").encode()
            reads.setdefault(body, (len(reads), [op, [list(w.encode()) for w in args]]))
            slot = reads[body][0]
        else:
            event = [op, *args]
            body = b"add " + reference([event])
            events.setdefault(packed(event), (len(events), event))
            slot = events[packed(event)][0]
        schedule.append([cond, kind, slot])
        commands.append((b"then " if cond else b"") + body)
    writes = [v for _, v in events.values()]
    blocks = []
    for i in range(0, len(writes), SPEC["block_size"]):
        (pin, program, args), _ = lower(channel, schema(), writes[i : i + SPEC["block_size"]])
        blocks.append([list(bytes.fromhex(pin)), program, args])
    return commands, [1, SPEC["code"], blocks, [v for _, v in reads.values()], schedule]


def history(n):
    steps = [
        [0, 1, 1, "p", 25000000],
        [1, 1, 1, "m", 25000000],
        [1, 1, 0, "p", 625],
        [1, 1, 12, "j"],
        [1, 1, 12, "k"],
    ]
    for i in range(n):
        claim = f"c{i}"
        steps.extend(
            [[1, 1, 4, claim, "p", 2 + (37 * i) % 71, "m"], [1, 1, 6, claim, "m"], [3, 1, 2, claim]]
        )
        if i % 3 == 0:
            steps.append([1, 1, 14, claim, "p"])
        elif i % 3 == 1:
            steps.extend([[1, 1, 13, claim, "p"], [1, 1, 16, claim, "j"], [1, 1, 16, claim, "k"]])
        else:
            steps.extend([[1, 1, 13, claim, "p"], [1, 1, 15, claim, "j"]])
        steps.extend(
            [
                [3, 1, 2, claim],
                [1, 0, 5, claim, "p"],
                [1, 2, 1, "p", 1000],
                [3, 2, 1, "p"],
                [2, 1, 4, "p"],
                [1, 1, 2, "m", "p", 3],
            ]
        )
        if i % 16 == 15:
            steps.append([0, 1, 17])
    steps.append([2, 1, 0])
    return steps


def expected(steps, output):
    records = output.splitlines(keepends=True)
    assert len(steps) == len(records) and output.endswith(b"\n")
    previous = False
    log = bytearray()
    counts = [0, 0, 0, 0]
    for i, ((mode, status, *fields), row) in enumerate(zip(steps, records)):
        result = json.loads(row)
        error = result.get("error") if type(result) is dict else None
        actual = 1 if error is None else 2 if error == "previous_call_failed" else 0
        assert status == actual, (i, fields, row[:180])
        assert (status == 2) == bool(mode % 2 and not previous), (i, mode, status)
        previous = status == 1
        counts[status] += 1
        if mode < 2 and previous:
            assert result["added"] == 1
            log.extend(reference([fields]))
            counts[3] += 1
    return bytes(log), counts


def files(root, ledger):
    for name, body in zip(SPEC["ledger"], [ledger, b""]):
        assert (root / name).read_bytes() == body, (name, len(body))


def run(root, packet):
    return subprocess.run(
        [BINARY, "3"], input=packet, cwd=root, env=environment(root), capture_output=True, timeout=30
    )


def reproduce(commands, frame, steps, trace):
    with TemporaryDirectory() as tmp:
        source, target = [Path(tmp).resolve() / k for k in ("o", "z")]
        source.mkdir()
        target.mkdir()
        status, answer = wtn(source, "batch", b"".join(commands))
        assert status == 0
        ledger, counts = expected(steps, answer)
        files(source, ledger)
        output = run(target, packed(frame))
        assert not output.returncode and not output.stderr, (output.returncode, output.stderr[:120])
        if output.stdout != answer:
            for i, (a, b) in enumerate(zip(answer.splitlines(), output.stdout.splitlines())):
                assert a == b, (i, commands[i], a[:180], b[:180])
            raise AssertionError((len(answer), len(output.stdout)))
        files(target, ledger)
        query = b"audit\nphase_totals\noffers\nfunds\n"
        status, snapshot = wtn(source, "snapshot", query)
        assert status == 0 and wtn(target, "snapshot", query) == (status, snapshot)
        audit = json.loads(snapshot.splitlines()[0])
        assert audit["adds_up"] is True and audit["issued"] == sum(audit["places"].values())
        for d in [source, target]:
            files(d, ledger)
        trace.update(packed([len(steps), counts, digest(ledger), digest(answer), digest(snapshot)]))
        return ledger, answer, counts


def verify_one(channel, ident, steps, prefixes):
    commands, frame = packets(channel, steps)
    trace = sha256()
    for i in range(1 if prefixes else len(steps), len(steps) + 1):
        subset = [*frame[:4], frame[4][:i]]
        ledger, answer, counts = reproduce(commands[:i], subset, steps[:i], trace)
    return [ident, len(steps), *counts, len(ledger), digest(ledger), digest(answer), trace.hexdigest()], (
        b"".join(commands),
        packed(frame),
        answer,
        ledger,
    )


def malformed(channel):
    _, frame = packets(channel, [[0, 1, 1, "p", 9], [3, 1, 1, "p"]])
    mutations = [
        ([0], 2),
        ([1], []),
        ([1, 8], 41),
        ([2, 0, 0], [0] * 32),
        ([2, 0, 1, 1, 2, 2], [0, 0]),
        ([2, 0, 2], []),
        ([2, 0, 2, 0], list(b"p\nadd grant p 4")),
        ([2, 0, 2, 1], -1),
        ([3, 0, 0], len(SPEC["ops"])),
        ([3, 0, 1], []),
        ([3, 0, 1], [[]]),
        ([3, 0, 1, 0], [255]),
        ([3, 0, 1, 0], [97] * 501),
        ([3, 0, 1, 0], list(b"p\nadd grant p 4")),
        ([3, 0, 1, 0], list(b"p # new")),
        ([4], []),
        ([4], [[0, 0, 0]] * 65537),
        ([4, 1], [2, 0, 0]),
        ([4, 1], [0, 2, 0]),
        ([4, 1], [1, 1, 1]),
        ([4, 1], [1, 0, 1]),
        ([4, 1], [1, 0, 65536]),
        ([4, 1], [0, 0, 0, 0]),
    ]
    broken = [b"", packed(frame) + b"0", packed(frame)[:-1]]
    for path, value in mutations:
        candidate = deepcopy(frame)
        node = candidate
        for k in path[:-1]:
            node = node[k]
        node[path[-1]] = value
        broken.append(packed(candidate))
    failures = []
    with TemporaryDirectory() as tmp:
        root = Path(tmp).resolve()
        for i, packet in enumerate(broken):
            proc = run(root, packet)
            assert proc.returncode == 1 and not proc.stdout and not list(root.iterdir()), i
            code, reason, pos = json.loads(proc.stderr)
            assert code == -1 and reason and pos >= 0
            failures.append([reason, pos])
        (root / "market.deals").write_bytes(b"deposit p 7\n")
        proc = run(root, packed(frame))
        assert proc.returncode == 1 and not proc.stdout and json.loads(proc.stderr) == [-1, 18, 0]
        assert list(root.iterdir()) == [root / "market.deals"]
        assert (root / "market.deals").read_bytes() == b"deposit p 7\n"
        failures.append([18, 0])
    return [len(failures), digest(packed(failures))]


def measure(n, payload):
    source, target, answer, ledger = payload
    exe = Path(os.environ["WTN"]).resolve()
    result = {
        "n": n,
        "requests": score(1, 1, 100),
        "bytes": [len(source), len(target), len(answer), len(ledger)],
    }
    for label, key, peak in [("ns", "rounds", False), ("rss", "rss_rounds", True)]:
        samples = [[], []]
        for trial in range(SPEC["clock"][key]):
            for side in (trial % 2, 1 - trial % 2):
                with TemporaryDirectory() as tmp:
                    root = Path(tmp).resolve()
                    command, packet = [([exe, root, "batch", "-"], source), ([BINARY, "3"], target)][side]
                    samples[side].append(sample(root, command, packet, environment(root), answer, peak))
                    files(root, ledger)
        result[label] = score(*map(median, samples), 1000)
        result[label + "_samples"] = samples
    return result


def evidence(channel):
    _, table = channel(44)
    assert table == schema()
    covered = [set(), set()]
    for _, steps in CASES:
        for mode, status, op, *_ in steps:
            if status == 1:
                covered[mode // 2].add(op)
    assert covered[0] == set(range(len(OPS)))
    assert covered[1] == set(range(len(SPEC["ops"])))
    cases = [verify_one(channel, i, steps, True)[0] for i, steps in CASES]
    workloads = [verify_one(channel, n, history(n), False) for n in SPEC["work"]]
    proof = policy(channel)
    return {
        "schema": digest(packed(table)),
        "proof": proof,
        "cases": cases,
        "work": [r for r, _ in workloads],
        "malformed": malformed(channel),
        "coverage": list(map(len, covered)),
        "prefixes": sum(row[1] for row in cases),
    }, [p for _, p in workloads]


def verify():
    heads = pins()
    with Channel(os.environ["ZYME"]) as channel:
        results, inputs = evidence(channel)
    assert results == json.loads((BASE / "then.expected.json").read_bytes())
    return {"peers": heads, **results, "metrics": [measure(n, p) for n, p in zip(SPEC["work"], inputs)]}


if __name__ == "__main__":
    print(packed(verify()).decode())
