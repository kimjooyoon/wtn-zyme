from contextlib import contextmanager
from hashlib import sha256
import json
import os
from pathlib import Path
from statistics import median
from struct import pack
import subprocess
from tempfile import TemporaryDirectory

import verify as order
from check import Channel, environment, wtn
from model import BASE, digest, packed, reference
from offers import sample, score

HERE = Path(__file__).resolve().parent
SPEC = (HERE / "review.json").read_bytes()
META = json.loads(SPEC)
DIRECTORY = BASE / "target/review"
BIN = DIRECTORY / "release/review"
ORDER = DIRECTORY / "release/zyme-order"
PINS = sha256(SPEC).digest()


def render(step):
    cond, _, op, *args = step
    if op <= 70:
        return order.decode(step, [])
    if op == 71:
        line = f'add dispute {args[0]} {args[1]} "{args[2]}"'
    elif op == 72:
        line = f"why {args[0]}"
    elif op in (73, 75):
        name, by, *sources, text = args
        extra = " from " + " ".join(sources) if sources else ""
        line = f'{"diff" if op == 75 else "add"} context {name} by {by}{extra} "{text}"'
    elif op == 74:
        line = f'add complaint {args[0]} by {args[1]} about {args[2]} "{args[3]}"'
    else:
        raise ValueError(op)
    return (("then " if cond else "") + line + "\n").encode(), [
        op + 128 * cond,
        [],
        [s.encode() for s in args],
    ]


def wrap(data):
    return pack("<I", len(data)) + data


def body(seed, calls):
    return [3, 5, PINS, *[sha256(b).digest() for b in seed], calls]


def frame(seed, calls):
    return wrap(order.binary(body(seed, calls)))


def read(root):
    return [(root / name).read_bytes() for name in META["ledger"]]


@contextmanager
def temporary(seed=None):
    with TemporaryDirectory(prefix="zyme-review-") as tmp:
        root = Path(tmp).resolve()
        if seed is not None:
            for name, doc in zip(META["ledger"], seed):
                path = root / name
                path.write_bytes(doc)
                path.chmod(0o600)
        yield root


def invoke(root, wire, exe=BIN, args=("3",)):
    return subprocess.run(
        [exe, *args], cwd=root, input=wire, env=environment(root), capture_output=True, timeout=30
    )


def cohort(n):
    steps = [[0, 1, 1, "mer", 100000], [0, 1, 64, "prod", "mer", 5, [], ["x"]]]
    for i in range(n):
        account = f"{i:03}"
        need = f"n{i}"
        claim = f"{need}.prod"
        steps.extend(
            [
                [0, 1, 1, account, 200],
                [0, 1, 65, need, account, [], ["x"]],
                [0, 1, 67, need],
                [0, 1, 6, claim, "mer", [3, "6869"]],
                [0, 1, 14, claim, account],
            ]
        )
    return steps


def setup(kind):
    if kind == 2:
        steps = cohort(102)
    else:
        assert kind in (0, 1)
        steps = json.loads((HERE / "cases.json").read_bytes())[0][1][:11]
        steps.extend([[0, 1, 1, p, 200] for p in ["jud", "alt", "dan"]])
        steps.extend([[0, 1, 12, p] for p in ["jud", "alt"]])
        if kind == 1:
            steps.extend(
                [
                    [0, 1, 4, "n.7.p", "ann", 10, "bob"],
                    [0, 1, 4, "solo", "ann", 7, "bob"],
                    [0, 1, 4, "z.p", "dan", 5, "bob"],
                ]
            )
    commands, raw = order.prepare(steps)
    with temporary() as w, temporary() as z:
        rc, receipt = wtn(w, "batch", b"".join(commands))
        assert rc == 0
        logs, totals = order.history(steps, commands, receipt)
        proc = invoke(z, order.frame(raw), ORDER)
        assert proc.returncode == 0 and not proc.stderr and proc.stdout == receipt, (
            kind,
            proc.stderr[:160],
        )
        assert logs == read(w) == read(z)
        return logs, [kind, len(steps), totals, digest(receipt), *map(digest, logs)]


def status(result):
    error = result.get("error") if isinstance(result, dict) else None
    return 2 if error == "previous_call_failed" else 0 if error else 1


def validate(step, cmd, receipt, prior, current):
    _, expected, op, *args = step
    assert status(receipt) == expected, (step, str(receipt)[:140])
    if expected != 1 or op in META["reads"] or op in (69, 70, 72, 75):
        assert prior == current
    elif op in META["events"]:
        assert receipt["added"] == 1
        assert current == [prior[0], prior[1] + reference([[op, *args]])]
    elif op in (68, 73, 74):
        assert receipt["added"] == 1
        assert current == [prior[0] + cmd.removeprefix(b"then ").removeprefix(b"add "), prior[1]]
    else:
        assert op == 71 and receipt == {"added": 2}
        id_, by, text = args
        assert current[1] == prior[1] + reference([[13, id_, by]])
        assert current[0].startswith(prior[0])
        note = current[0][len(prior[0]) :]
        assert note.startswith(f"context {id_}.{by}".encode())
        assert note.count(b"\n") == 1 and note.endswith(f' "{text}"\n'.encode())


def snapshot(w, z):
    for mode, rows in [("snapshot", b"audit\nphase_totals\noffers\n"), ("batch", b"gaps\nfind x\n")]:
        rc, answer = wtn(w, mode, rows)
        assert rc == 0 and (rc, answer) == wtn(z, mode, rows)
        if mode == "snapshot":
            audit = json.loads(answer.splitlines()[0])
            assert audit["adds_up"] and audit["issued"] == sum(audit["places"].values())


def replay(ident, steps, seed, prefix=True):
    commands, raw = zip(*map(render, steps))
    previous = seed
    trace = sha256()
    old = b""
    for end in range(1 if prefix else len(steps), len(steps) + 1):
        text = b"".join(commands[:end])
        wire = frame(seed, raw[:end])
        with temporary(seed) as w, temporary(seed) as z:
            rc, answer = wtn(w, "batch", text)
            assert (
                rc == 0
                and answer.startswith(old)
                and len(answer.splitlines()) == end
                and answer.endswith(b"\n")
            )
            proc = invoke(z, wire)
            assert not proc.returncode and not proc.stderr, (ident, end, steps[end - 1], proc.stderr[:140])
            if proc.stdout != answer:
                for k, (a, b) in enumerate(zip(answer.splitlines(), proc.stdout.splitlines())):
                    assert a == b, (ident, end, k, steps[k], a[:190], b[:190])
                raise AssertionError((ident, end, len(proc.stdout), len(answer)))
            logs = read(w)
            assert logs == read(z), (ident, end)
            if prefix:
                receipt = json.loads(answer[len(old) :])
                validate(steps[end - 1], commands[end - 1], receipt, previous, logs)
                old = answer
                previous = logs
            if end == len(steps):
                snapshot(w, z)
                assert logs == read(w) == read(z)
            for value in [answer, *logs]:
                trace.update(sha256(value).digest())
    rows = []
    counts = [0, 0, 0]
    queries = dual = 0
    last = False
    for i, (line, (conditional, expected, op, *_)) in enumerate(zip(answer.splitlines(), steps)):
        obj = json.loads(line)
        assert expected == status(obj) and (expected == 2) == bool(conditional and not last), (
            ident,
            i,
            op,
            str(obj)[:140],
        )
        counts[expected] += 1
        last = expected == 1
        queries += int(op in META["reads"] or op in (69, 70, 72, 75))
        dual += int(last and op == 71)
        rows.append([ident, i, op, obj])
    row = [
        ident,
        len(steps),
        counts[1],
        counts[0],
        counts[2],
        queries,
        dual,
        *map(digest, logs),
        digest(answer),
        trace.hexdigest(),
    ]
    return row, rows, [text, wire, answer, *logs]


def resume(seed, steps):
    commands, raw = zip(*map(render, steps))
    with temporary(seed) as w, temporary(seed) as z:
        rc, answer = wtn(w, "batch", b"".join(commands))
        assert rc == 0
        index = [i for i, step in enumerate(steps) if not step[0]] + [len(steps)]
        if index[0] != 0:
            index.insert(0, 0)
        stamps = []
        old = seed
        receipts = b""
        rejected = 0
        for start, end in zip(index, index[1:]):
            data = frame(old, raw[start:end])
            result = invoke(z, data)
            assert result.returncode == 0 and not result.stderr, (start, end, result.stderr)
            receipts += result.stdout
            current = read(z)
            if current != old:
                stale = invoke(z, data)
                assert stale.returncode == 1 and not stale.stdout and stale.stderr == b"[-1,31,0]\n", (
                    start,
                    end,
                    steps[start],
                    stale.returncode,
                    stale.stderr[:120],
                    [(p.name, oct(p.stat().st_mode)) for p in z.iterdir()],
                )
                assert read(z) == current
                rejected += 1
            stamps.append([start, end, *map(digest, current)])
            old = current
        assert receipts == answer and old == read(w)
        return [len(stamps), rejected, digest(packed(stamps))]


def malformed(seed):
    calls = [render([0, 1, 6, "n.p", "bob"])[1], render([0, 1, 71, "n.p", "ann", "x"])[1]]
    header = body(seed, calls)
    data = order.binary(header)
    packet = wrap(data)
    tests = [packet[:i] for i in range(len(packet))]
    tests.extend([packet + b"\0", wrap(data + b"\0"), wrap(b""), wrap(data + data), packet * 2])
    for i, values in enumerate(
        [
            [0, 52],
            [4, 6],
            [b"", b"\0" * 32],
            [b"\0" * 31, b"\0" * 32, header[4]],
            [b"\0" * 33, b"\0" * 32, header[3]],
            [[]],
        ]
    ):
        for value in values:
            tests.append(wrap(order.binary([*header[:i], value, *header[i + 1 :]])))
    for last in [
        [4, [1, 1], [b"a", b"b", b"c"]],
        [19, [], []],
        [42, [], []],
        [64, [], []],
        [67, [], []],
        [76, [], []],
        [127, [], []],
        [6, [0], [b"n.p", b"bob", b"x"]],
        [6, [1], [b"n.p", b"bob"]],
        [6, [0], [b"n.p", b"bob\n"]],
        [17, [0], [b"x"]],
        [34, [0], [b"x"]],
        [32, [], [b"x"]],
        [32, [], [], []],
        [33, [], []],
        [40, [], [b"a"] * 65],
        [68, [], [b"x"]],
        [69, [], []],
        [69, [], [b"x"] * 257],
        [70, [], [b"x"]],
        [71, [1], []],
        [71, [], [b"x", b"y"]],
        [72, [], [b"a b"]],
        [72, [], [b""]],
        [72, [], [b"p\nwhy q"]],
        [72, [], [b"\xff"]],
        [72, [], [b"a" * 501]],
        [73, [], [b"c", b"b", b"\n"]],
        [74, [], [b"c", b"bob", b"x"]],
        [75, [], []],
        *[
            [71, [], [b"n.p", b"ann", s]]
            for s in [b"\xff", b"x\ny", b"x\ry", b"\x00", b"\x1f", b"x" * 4097]
        ],
    ]:
        tests.append(frame(seed, [*calls, last]))
    failures = []
    for test in tests:
        with temporary(seed) as root:
            result = invoke(root, test)
            assert result.returncode == 1 and not result.stdout and read(root) == seed, (
                len(failures),
                result.stdout[:80],
            )
            reply = json.loads(result.stderr)
            assert reply[0] == -1
            failures.append([digest(test), reply])
    for name in META["ledger"]:
        for mode in range(3):
            with temporary(seed) as root, temporary() as outside:
                path = root / name
                if mode == 0:
                    path.chmod(0o644)
                elif mode == 1:
                    os.link(path, outside / name)
                else:
                    path.rename(outside / name)
                    path.symlink_to(outside / name)
                result = invoke(root, packet)
                assert result.returncode == 1 and not result.stdout and result.stderr == b"[-1,18,0]\n"
                assert read(root) == seed
                failures.append([name, mode, 18])
    for mode in range(4):
        with temporary(seed) as root, temporary() as outside:
            path = root / "cache"
            if mode == 0:
                path.symlink_to(outside, target_is_directory=True)
            elif mode == 1:
                path.write_bytes(b"")
            elif mode == 2:
                path.mkdir()
                path.chmod(0o755)
            else:
                (root / "keys").mkdir()
            result = invoke(root, packet)
            assert result.returncode == 1 and not result.stdout and result.stderr == b"[-1,18,0]\n"
            assert read(root) == seed and not list(outside.iterdir())
            failures.append(["cache", mode, 18])
    for args in [(), ("1",), ("3", "4"), ("52", "3")]:
        with temporary(seed) as root:
            result = invoke(root, packet, args=args)
            assert (
                result.returncode == 12 and not result.stdout and not result.stderr and read(root) == seed
            )
            failures.append([list(args), 12])
    return [len(failures), digest(packed(failures))]


def checkpoint(seed):
    run = [[0, 1, 17]] * 1024
    _, _, data = replay(1025, run, seed, False)
    long = data[3:]
    assert long == [seed[0], seed[1] + b"day\n" * 1024]
    with temporary(long) as w, temporary(long) as z:
        packet = frame(long, [[72, [], [b"n.p"]], [32, [], []]])
        rc, expected = wtn(w, "batch", b"why n.p\naudit\n")
        assert rc == 0
        result = invoke(z, packet)
        assert result.returncode == 0 and not result.stderr and expected == result.stdout
        cache = z / "cache"
        assert cache.is_dir()

        def frozen():
            return {p.name: digest(p.read_bytes()) for p in cache.iterdir() if p.is_file()}

        baseline = frozen()
        assert baseline
        restarted = invoke(z, packet)
        assert restarted.returncode == 0 and not restarted.stderr and restarted.stdout == expected
        assert read(z) == read(w) == long and baseline == frozen()
        call = frame(long, [[17, [0], []]])
        update = invoke(z, call)
        rc, answer = wtn(w, "batch", b"add day\n")
        assert rc == 0 and update.returncode == 0 and answer == update.stdout and not update.stderr
        stale = invoke(z, packet)
        assert stale.returncode == 1 and not stale.stdout and stale.stderr == b"[-1,31,0]\n"
        assert read(z) == read(w) and baseline == frozen()
        return [len(run), digest(expected), *map(digest, read(w))]


def work(n):
    changes = {
        n // 5: [74, "c1", "101", "prod", "1"],
        2 * n // 5: [74, "c2", "033", "prod", "2"],
        3 * n // 5: [68, "c2", "033"],
        4 * n // 5: [68, "c1", "101"],
    }
    steps = []
    for i in range(n):
        j = i * 17 % 101
        query = [[72, "prod"], [72, f"n{j}.prod"], [72, "prod"], [33, f"{j:03}"]][i % 4]
        steps.append([0, 1, *changes.get(i, query)])
    return steps


def measure(seed, n, data):
    text, wire, answer, *logs = data
    clock = META["clock"]
    result = {
        "n": n,
        "bytes": [len(v) for v in data],
        "requests": score(*clock["requests"], META["target"][2]),
    }
    exe = Path(os.environ["WTN"]).resolve()
    for key, rounds, peak in [("ns", "rounds", False), ("rss", "rss_rounds", True)]:
        samples = [[], []]
        for trial in range(clock[rounds]):
            for side in (trial % 2, 1 - trial % 2):
                with temporary(seed) as root:
                    command, source = [([exe, root, "batch", "-"], text), ([BIN, "3"], wire)][side]
                    samples[side].append(sample(root, command, source, environment(root), answer, peak))
                    assert read(root) == logs
        result[key] = score(*map(median, samples), META["target"][int(peak)])
        result[key + "_samples"] = samples
    return result


def evidence():
    import review_proof

    peers = order.versions()
    with Channel(os.environ["ZYME"]) as channel:
        proof = review_proof.verify(channel, META)
    origins = []
    seeds = {}
    for kind in META["origin"]:
        seeds[kind], origin = setup(kind)
        origins.append(origin)
    cases = []
    receipts = []
    resumed = []
    ops = set()
    for ident, kind, steps in json.loads((HERE / "review_cases.json").read_bytes()):
        assert ident == len(cases)
        row, rows, _ = replay(ident, steps, seeds[kind])
        cases.append(row)
        receipts.extend(rows)
        resumed.append([ident, *resume(seeds[kind], steps)])
        ops.update(step[2] for step in steps)
    assert ops == set(META["events"] + META["reads"] + [r[0] for r in META["ops"]])
    scores = [r["praise"] for ident, _, op, r in receipts if ident == 7 and op == 72]
    assert [(s["buyers"], s["count"], s["or_more"]) for s in scores] == [
        (100, 100, True),
        (102, 100, True),
        (102, 98, False),
        (102, 100, True),
        (100, 100, True),
    ]
    work_seed = seeds[2]
    batches = [replay(n, work(n), work_seed, False) for n in META["work"]]
    results = {
        "spec": digest(SPEC),
        "peers": peers,
        "origins": origins,
        "proof": proof,
        "malformed": malformed(seeds[0]),
        "checkpoint": checkpoint(seeds[0]),
        "cases": cases,
        "resume": resumed,
        "ops": sorted(ops),
        "prefixes": len(receipts),
        "receipts": digest(packed(receipts)),
        "work": [r for r, _, _ in batches],
    }
    return results, receipts, work_seed, [data for _, _, data in batches]


def verify():
    results, receipts, seed, batches = evidence()
    assert packed(results) == packed(json.loads((HERE / "review_expected.json").read_bytes()))
    metrics = [measure(seed, n, data) for n, data in zip(META["work"], batches)]
    totals = [sum(r[i] for r in results["cases"]) for i in range(1, 7)]
    summary = {
        "cases": len(results["cases"]),
        **dict(zip(META["coverage"], totals)),
        "ops": len(results["ops"]),
        "resume": sum(r[1] for r in results["resume"]),
        "stale": sum(r[2] for r in results["resume"]),
        "malformed": results["malformed"][0],
        "boundary": results["proof"][2],
        "checkpoint": results["checkpoint"][0],
        "sha256": digest(packed(results)),
    }
    assert summary["steps"] == results["prefixes"] == sum(totals[1:4])
    records = [
        [summary],
        results["cases"],
        receipts,
        metrics,
        [results["peers"], results["proof"], *results["origins"], *results["work"]],
        [results["malformed"], results["checkpoint"], *results["resume"]],
    ]
    data = packed(records) + b"\n"
    assert len(data) <= 262144
    target = DIRECTORY / "order-evidence.json"
    with TemporaryDirectory(dir=target.parent) as tmp:
        ready = Path(tmp) / "rows"
        ready.write_bytes(data)
        ready.replace(target)
    original = order.BIN
    try:
        order.BIN = BIN
        pages = order.check_archive(records)
    finally:
        order.BIN = original
    return {
        **summary,
        "pages": pages,
        "refs": list(map(len, records)),
        "metrics": [[e["n"], e["ns"], e["rss"], e["requests"]] for e in metrics],
    }


if __name__ == "__main__":
    print(packed(verify()).decode())
