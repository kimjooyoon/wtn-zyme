from hashlib import sha256
import json
import os
from pathlib import Path
from select import select
from statistics import median
from struct import pack
import subprocess
import sys
from tempfile import TemporaryDirectory

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / "projection"))
from verify_projection import temporary, create, ref
from model import digest, packed, reference, lower, schema
from offers import sample, score

SPEC = (HERE / "protocol.json").read_bytes()
META = json.loads(SPEC)
CASES = json.loads((HERE / "cases.json").read_bytes())
DEST = HERE.parent / "target/projection"
BIN = DEST / "release/zyme-funding"
PROOF = [4, "78"]


def payload(body):
    return ref.wrap(bytes([147, 3, 9, 198]) + pack(">I", len(body)) + body)


def frame(pair, query, mode=0):
    op, names, cap, selector, gap, until = query
    raw = [s.encode() for s in names]
    return payload(
        sha256(SPEC).digest()
        + bytes([mode])
        + b"".join(sha256(b).digest() for b in pair)
        + pack("<BHBQQB", op, cap, selector, gap, until, len(raw))
        + b"".join(pack("<H", len(s)) + s for s in raw)
    )


def untouched(root, pair):
    assert ref.read(root) == pair and len(list(root.iterdir())) == 2


def environment(root, cache):
    return dict(ref.environment(root), LINES_CACHE=str(cache))


def snapshot(root, data, exe):
    with TemporaryDirectory(prefix="zyme-source-") as cache:
        return subprocess.run(
            [exe, root, "snapshot", "-"],
            env=environment(root, cache),
            input=data,
            capture_output=True,
            timeout=90,
            cwd=root,
        )


def trace(pair, query):
    op, names, cap, selector, gap, until = query
    asks, answers, observed = [], [], []
    seen = set()
    with temporary(pair) as root, TemporaryDirectory(prefix="zyme-source-") as cache, subprocess.Popen(
        [ref.ORIGIN, root, "snapshot", "-"],
        cwd=root,
        env=environment(root, cache),
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
    ) as process:

        def ask(command):
            raw = (command + "\n").encode()
            assert raw not in seen and len(asks) < cap
            seen.add(raw)
            asks.append(raw)
            process.stdin.write(raw)
            process.stdin.flush()
            assert select([process.stdout], [], [], 60)[0]
            data = process.stdout.readline()
            assert data.endswith(b"\n"), data[:60]
            answers.append(data)
            value = json.loads(data)
            refused = isinstance(value, dict) and "error" in value
            fund_list = isinstance(value, list)
            n = (
                len(value) - (1 if value and "more" in value[-1] else 0)
                if fund_list
                else len(value.get("offers", []))
            )
            observed.append(
                [int(command.split()[0] == "fund"), 0 if refused else n, int(refused), digest(data)]
            )
            return value

        def orders(cmd):
            last = None
            while cmd and len(asks) < cap:
                result = ask(cmd)
                assert isinstance(result, dict)
                if "error" in result:
                    return
                assert result["fund"] == cmd.split()[1]
                for line in result["offers"]:
                    assert last is None or last < line["offer"]
                    last = line["offer"]
                    assert line["counted"] == line["earned"] - (line["earned"] * 5 + 99) // 100
                cmd = result.get("more")
                if cmd:
                    assert cmd.startswith("fund " + result["fund"] + " ") and len(result["offers"]) == 50

        try:
            command = " ".join([META["ops"][op], *names])
            if op == 1:
                orders(command)
            else:
                last = None
                while command and len(asks) < cap:
                    batch = ask(command)
                    if isinstance(batch, dict):
                        assert "error" in batch
                        break
                    command = batch.pop()["more"] if batch and "more" in batch[-1] else None
                    if command:
                        assert command.startswith("funds ") and len(batch) == 50
                    for record in batch:
                        status = record["state"]
                        assert status in ("open", "reserved")
                        end = record["due"] if status == "reserved" else record["closes"]
                        current = (end, record["fund"])
                        assert last is None or current > last
                        last = current
                        pick = selector == 0 or selector == {"open": 1, "reserved": 2}[status]
                        if (
                            pick
                            and record["counted"] + gap >= record["target"]
                            and end <= until
                            and len(asks) < cap
                        ):
                            orders("fund " + record["fund"])
        finally:
            process.stdin.close()
            assert process.wait(timeout=30) == 0 and not process.stdout.read() and not process.stderr.read()
        untouched(root, pair)
    assert 1 <= len(asks) <= cap
    return b"".join(asks), b"".join(answers), observed


def compare(ident, pair, query, sparse, encode=frame):
    asks, answer, rows = trace(pair, query)
    if ref.WTN != ref.ORIGIN:
        with temporary(pair) as root:
            check = snapshot(root, asks, ref.WTN)
            assert not check.returncode and not check.stderr and check.stdout == answer
            untouched(root, pair)
    for mode in [0, 1, 2]:
        with temporary(pair) as root:
            proc = ref.run(root, [BIN, "3"], encode(pair, query, mode))
            untouched(root, pair)
            if not sparse and mode == 1:
                assert proc.returncode == 1 and not proc.stdout and proc.stderr == b"[-1,26,0]\n"
                continue
            assert not proc.returncode and not proc.stderr, (ident, mode, proc.stderr[:120])
            if proc.stdout != answer:
                i = next(
                    (i for i, (a, b) in enumerate(zip(answer, proc.stdout)) if a != b),
                    min(len(answer), len(proc.stdout)),
                )
                raise AssertionError(
                    (
                        ident,
                        mode,
                        i,
                        answer[max(0, i - 35) : i + 100],
                        proc.stdout[max(0, i - 35) : i + 100],
                    )
                )
    row = [
        ident,
        1 if sparse else 2,
        len(rows),
        sum(n for op, n, _, _ in rows if not op),
        sum(n for op, n, _, _ in rows if op),
        sum(n for _, _, n, _ in rows),
        digest(asks),
        digest(answer),
        digest(pair[1]),
    ]
    return row, rows, (asks, encode(pair, query), answer)


def groups(sizes):
    yield [1, "p", 10**9]
    yield [1, "가", 10**9]
    yield [0, "p", 5]
    yield [0, "가", 3]
    for i, size in enumerate(sizes):
        name = f"f.{i:04}"
        closes = 3 + i % 4
        for j in range(size):
            who = "가" if j % 2 else "p"
            amount = [45, 40, 21, 20, 2, 19, 39, 22][j % 8]
            earned = amount - ([5, 3][j] if i == 0 and j < 2 else 0)
            key = f"o.{i:04}.{j:06}"
            yield [4, key, who, amount, *(["m"] if i % 3 else []), PROOF]
            yield [10, key, who, name, [21, 41, 100][i % 3], closes, closes + 3, earned]


def lifecycle():
    yield [1, "p", 1000]
    yield [1, "z", 1000]
    yield [0, "p", 4]
    for i, who in enumerate(["p", "p", "z", "p"]):
        yield [4, f"공동{i}", who, 24, PROOF]
        yield [10, f"공동{i}", who, "기금", 34, 2, 4, 20 if i == 0 else 24]
    yield [5, "공동3", "p"]
    yield [11, "기금", "m", "예약"]
    yield [18]
    yield [8, "공동0", "m", [3, "78"]]
    yield [9, "공동1", "m", "공동0"]
    yield from [[17]] * 5


def histories(channel):
    records = []
    pages = []

    def run(pair, query, sparse):
        i = len(records)
        row, observed, (_, _, output) = compare(i, pair, query, sparse)
        records.append(row)
        pages.extend([i, k, *r] for k, r in enumerate(observed))
        return list(map(json.loads, output.splitlines()))

    sizes = [152, 49, 50, 51] + [1] * 99
    source = create(reference(groups(sizes)))
    for index, query in enumerate(CASES):
        found = run(source, query, True)
        if index == 5:
            assert records[-1][3:6] == [len(sizes), sum(sizes), 0]
            names = [r["fund"] for page in found if isinstance(page, list) for r in page if "fund" in r]
            assert len(names) == len(set(names)) == len(sizes)
        if index in (12, 13, 14, 15):
            start = {12: 0, 13: 49, 14: 50, 15: 51}[index]
            expect = [f"o.0000.{i:06}" for i in range(start, 152)][: query[2] * 50]
            assert [e["offer"] for page in found for e in page["offers"]] == expect
    for width in [49, 50, 51, 99, 100, 101]:
        pair = create(reference(groups([1] * width)))
        values = run(pair, CASES[6], True)
        assert len(values) == (width + 49) // 50 and records[-1][3:5] == [width, 0]
    life = list(lifecycle())
    assert channel(44)[1] == schema()
    (job, _, _), (_, events, offsets) = lower(channel, schema(), life)
    assert bytes(events) == reference(life)
    full = create(bytes(events))
    marks = [0] + [start + length for _, start, length in offsets]
    states = []
    for i, mark in enumerate(marks):
        pair = [full[0], full[1][:mark]]
        sparse = i <= 3 or i <= 11 and i % 2 == 1
        listed = run(pair, CASES[5], sparse)
        detail = run(pair, CASES[-1], sparse)[0]
        assert (not listed[0]) == (i < 5 or i >= 20)
        if i < 5:
            assert detail["error"] == "fund_unknown"
            continue
        if i < 12:
            n = (i - 3) // 2
            assert (
                detail["state"] == "open"
                and detail["orders"] == n
                and detail["counted"] == 19 + 22 * (n - 1)
            )
        else:
            assert detail["state"] == ("open" if i == 12 else "reserved" if i < 20 else "ended")
            assert (detail["orders"], detail["counted"]) == (3, 63)
        states.append(
            [
                i,
                detail["state"],
                detail["orders"],
                detail["counted"],
                [o["phase"] for o in detail["offers"]],
            ]
        )
    assert states[-1][-1] == ["paid", "paid", "ignored", "cancelled"]
    closed = create(reference([*life[:11], [17], [17]]))
    assert run(closed, CASES[5], False) == [[]]
    detail = run(closed, CASES[-1], False)[0]
    assert detail["state"] == "closed" and detail["orders"] == detail["counted"] == 0
    assert all(o["phase"] == "cancelled" for o in detail["offers"])
    partial = create(reference(life[:5]))
    reserved = create(reference(life[:13]))
    for pair, sparse, op, gap, until, count in [
        (partial, True, 1, 14, 2, 1),
        (partial, True, 1, 15, 2, 2),
        (partial, True, 1, 16, 1, 1),
        (partial, True, 2, 16, 2, 1),
        (reserved, False, 2, 0, 3, 1),
        (reserved, False, 2, 0, 4, 2),
        (reserved, False, 1, 0, 4, 1),
        (reserved, False, 0, 0, 4, 2),
        (reserved, False, 3, 0, 4, 1),
    ]:
        assert len(run(pair, [0, ["0"], 4096, op, gap, until], sparse)) == count
    other = list(groups([4, 2]))
    combined = other[:4]
    for i in (0, 1, 4, 2, 5, 3):
        combined.extend(other[4 + 2 * i : 6 + 2 * i])
    pair = create(reference(combined))
    run(pair, CASES[5], False)
    assert records[-1][3:6] == [2, 6, 0]
    for prefix in ("n" * 499, "가" * 166):
        key = prefix + "0"
        by = "a" * 100
        order = prefix + "1"
        pair = create(
            reference(
                [[1, by, 10**9], [4, order, by, 10**9, PROOF], [10, order, by, key, 10**9, 1, 10**9, 10**9]]
            )
        )
        assert run(pair, [1, [key, order], 1, 0, 0, 0], True)[0]["counted"] == 950000000
    for bound in [8192, 8193]:
        for kind in range(2):
            load = groups([1] * bound) if kind else ([1, "u." + str(i), 1] for i in range(bound))
            run([b"", reference(load)], CASES[3], bound == 8192)
            assert records[-1][2:6] == [1, 50 * kind, 0, 0]
    return records, pages, [job, digest(full[1]), len(marks), states], source


def rejected():
    start = list(lifecycle())
    seed = start[:3]
    first = start[3]
    join = start[4]
    bad = [
        [[1, "p", 0]],
        [[0, "p", 10**9 + 1]],
        [[1, "p", 2], [4, "x", "p", 3, PROOF]],
        [*seed, [4, "a", "p", 2, "p", PROOF]],
        [*seed, first, [10, "공동0", "z", "기금", 34, 2, 4, 20]],
        [*seed, [4, "공동0", "p", 24], join],
        [*seed, [4, "공동0", "p", 4, PROOF], [*join[:-1], 0]],
        [*seed, [4, "공동0", "p", 5, PROOF], [*join[:-1], 1]],
        [*seed, first, [*join[:-1], 21]],
        [*seed, first, [*join[:-3], 2, 2, 20]],
        [*seed, first, [*join[:-4], 0, 2, 4, 20]],
        [*start[:5], first],
        [*start[:5], join],
        [*start[:6], [10, "공동1", "p", "기금", 35, 2, 4, 24]],
        [*start[:5], [11, "기금", "m", "예약"]],
        [*start[:11], [11, "기금", "p", "예약"]],
        [*start[:11], [8, "공동0", "m", [3, "78"]]],
        [*start[:13], [5, "공동0", "p"]],
        [*start[:13], [11, "기금", "z", "재예약"]],
        [*start[:11], [17], [17], [11, "기금", "m", "닫힘"]],
    ]
    histories = [reference(record) for record in bad]
    histories.extend(
        [
            reference(start[:5]).replace(b" 4 20\n", b" 4 020\n"),
            reference(start[:5]).replace(b"sha256-", b"sha256-X"),
            reference(start[:5]).replace(b"deposit p", b"deposit p!"),
        ]
    )
    result = []
    for raw in histories:
        pair = [b"", raw]
        with temporary(pair) as root:
            p = snapshot(root, b"funds 0\n", ref.ORIGIN)
            assert p.returncode == 1 and not p.stderr and json.loads(p.stdout)["error"], (
                raw[-100:],
                p.stdout,
            )
            wanted = (p.returncode, p.stdout, p.stderr)
            if ref.WTN != ref.ORIGIN:
                proc = snapshot(root, b"funds 0\n", ref.WTN)
                assert (proc.returncode, proc.stdout, proc.stderr) == wanted
            untouched(root, pair)
        for mode in (0, 1, 2):
            with temporary(pair) as root:
                proc = ref.run(root, [BIN, "3"], frame(pair, CASES[5], mode))
                untouched(root, pair)
                if mode == 1:
                    assert proc.returncode == 1 and not proc.stdout and proc.stderr == b"[-1,26,0]\n"
                else:
                    assert (proc.returncode, proc.stdout, proc.stderr) == wanted, (
                        raw[-100:],
                        p.stdout,
                        proc.stderr,
                    )
        fault = json.loads(p.stdout)
        prefix, reason = fault["because"].split(": ", 1)
        label, sep, _ = reason.partition(": ")
        assert prefix.startswith("line ") and fault["error"] == "refused"
        result.append(
            [
                digest(raw),
                digest(p.stdout),
                int(prefix[5:]),
                label if sep and label.isidentifier() else None,
            ]
        )
    return result


def malformed(pair):
    query = CASES[13]
    wire = frame(pair, query)
    faults = []

    def fail(root, data, code, argv=("3",)):
        prior = ref.read(root)
        proc = ref.run(root, [BIN, *argv], data)
        assert proc.returncode == (12 if code == 12 else 1) and not proc.stdout
        assert ref.read(root) == prior
        assert proc.stderr == (b"" if code == 12 else packed([-1, code, 0]) + b"\n"), (
            len(data),
            code,
            proc.stderr,
        )
        faults.append([digest(data), code, list(argv)])

    with temporary(pair) as root:
        for n in range(len(wire)):
            fail(root, wire[:n], 27)
        for n in range(97, len(wire) - 12):
            fail(root, payload(wire[12 : 12 + n]), 27)
        for raw in [wire + wire, wire + b"0", payload(wire[12:] + b"0"), wire[:-1] + b"\xff"]:
            fail(root, raw, 27)
        for index in [4, 5, 6, 7, 8, 11, 12, 43, 45, 76, 77, 108]:
            changed = bytearray(wire)
            changed[index] ^= 1
            fail(root, changed, 27 if index < 12 else 31)
        for n in [0, 4097, 65535]:
            fail(root, frame(pair, [1, ["f"], n, 0, 0, 0]), 4)
        for tag in [3, 9, 52, 255]:
            fail(root, frame(pair, query, tag), 26)
            fail(root, frame(pair, [tag, [], 1, 0, 0, 0]), 26)
        for selector in [4, 255]:
            fail(root, frame(pair, [0, ["0"], 2, selector, 0, 0]), 26)
        for name in ["", "a b", "a\nadd day", "가" * 167, "x" * 501, "\0", "*", "ab#"]:
            fail(root, frame(pair, [1, [name], 1, 0, 0, 0]), 27)
        for raw in [pack("<I", 2045), pack("<I", 2**32 - 1), frame(pair, [1, ["a", "b", "c"], 1, 0, 0, 0])]:
            fail(root, raw, 4)
        for argv in [(), ("0",), ("3", "0"), ("52", "3")]:
            fail(root, wire, 12, argv)
        untouched(root, pair)
    with ref.temporary(pair) as root:
        fail(root, wire, 18)
    for changed in [[b"\n", pair[1]], [pair[0], pair[1] + b"day\n"]]:
        with temporary(changed) as root:
            fail(root, wire, 31)
    partial = [b"", b"deposit p 100"]
    with temporary(partial) as root:
        fail(root, frame(partial, query), 31)
    with temporary(pair) as root:
        (root / "market.deals").chmod(0o644)
        fail(root, wire, 18)
    with temporary(pair) as root:
        (root / "extra").write_bytes(b"")
        fail(root, wire, 18)
    large = [b"", reference(groups([40001]))]
    with temporary(large) as root:
        data = frame(large, CASES[5], 1)
        proc = ref.run(root, [BIN, "3"], data)
        assert proc.returncode == 0 and not proc.stderr
        chunks = proc.stdout.splitlines(keepends=True)
        assert len(chunks) == 802 and len(proc.stdout) > META["limits"]["live"]
        used = 0
        for i, chunk in enumerate(chunks):
            used += len(chunk)
            if used > META["limits"]["live"]:
                break
        blocked = ref.run(root, [BIN, "3", "52"], data)
        assert (
            blocked.returncode == 1 and not blocked.stdout and blocked.stderr == packed([-1, 4, i]) + b"\n"
        )
        untouched(root, large)
        faults.append([digest(data), 4, ["3", "52"], i])
    return faults


def pagination(pair, query, encode=frame):
    _, answer, observed = trace(pair, query)
    pages = []
    pos = 0
    for i, raw in enumerate(answer.splitlines(keepends=True)):
        assert digest(raw) == observed[i][3]
        pages.append([i, observed[i][0], pos, len(raw), digest(raw)])
        pos += len(raw)
    assert len(pages) == len(observed) and pos == len(answer)
    expected = [
        [[len(pages), pos, digest(answer)]],
        pages,
        [[i, answer[i : i + 1024].hex()] for i in range(0, pos, 1024)],
    ]
    receipts = []
    with temporary(pair) as root, subprocess.Popen(
        [BIN, "3", "52"],
        cwd=root,
        env=ref.environment(root),
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
    ) as proc:

        def page(q):
            query = {"tokens": 4096, "remaining": 8192, "reserve": 512, **q}
            proc.stdin.write(packed([52, query]) + b"\n")
            proc.stdin.flush()
            assert select([proc.stdout], [], [], 15)[0]
            op, out = json.loads(proc.stdout.readline())
            assert op == 52
            left = query["remaining"]
            if out is not None:
                cost = len(packed(packed({**out, "left": left}).decode())) + 5
                assert (
                    cost <= min(4096, query["tokens"], left - query["reserve"])
                    and out["left"] == left - cost
                )
            receipts.append([query, digest(packed(out))])
            return out

        try:
            proc.stdin.write(encode(pair, query))
            for rid, expected_rows in enumerate(expected, 1):
                meta = page({"get": rid, "take": 0, "tokens": 256})
                assert meta["n"] == len(expected_rows) and meta["ref"] == rid and "data" not in meta
                rows = []
                cursor = {"get": rid, "from": 0}
                while cursor is not None:
                    value = page({**cursor, "take": 8})
                    assert value["n"] == len(expected_rows) and value["ref"] == rid
                    assert 1 <= len(value["data"]) <= 8
                    rows.extend(value["data"])
                    cursor = value.get("next")
                    if cursor is not None:
                        assert cursor == {"get": rid, "from": len(rows)}
                assert rows == expected_rows
            assert b"".join(bytes.fromhex(x) for _, x in rows) == answer
            i = len(pages) // 2
            selected = page({"get": 2, "from": i, "take": 1})["data"]
            assert selected == pages[i : i + 1]
            _, _, start, size, stamp = selected[0]
            clipped = b"".join(
                bytes.fromhex(page({"get": 3, "from": n, "take": 1})["data"][0][1])
                for n in range(start // 1024, (start + size - 1) // 1024 + 1)
            )
            assert digest(clipped[start % 1024 : start % 1024 + size]) == stamp
            retry = page({"get": 3, "take": 1, "tokens": 256})["next"]
            assert 256 < retry["tokens"] <= 4096 and page(retry)["data"] == expected[-1][:1]
            assert page({"get": 4})["fault"] == 36
            assert page({"get": 2, "from": len(pages) + 1})["fault"] == 25
            assert page({"get": 3, "take": 65})["fault"] == 27
            assert page({"remaining": 603})["need"] == 112
            assert page({"remaining": 512}) is None
        finally:
            proc.stdin.close()
            assert proc.wait(timeout=15) == 0 and not proc.stdout.read() and not proc.stderr.read()
        untouched(root, pair)
    return [len(receipts), *map(len, expected), len(answer), digest(packed(receipts))]


def workload(funds, n):
    pair = create(reference(groups([n] * funds)))
    row, observed, streams = compare([funds, n], pair, CASES[5], True)
    expected = (funds + 49) // 50 + funds * ((n + 49) // 50)
    assert row[2] == expected == len(streams[0].splitlines()) == len(observed)
    assert row[3:6] == [funds, n * funds, 0]
    return row, pair, streams


def measure(row, pair, streams):
    source, wire, answer = streams
    funds, n = row[0]
    report = {
        "funds": funds,
        "orders_each": n,
        "bytes": list(map(len, [source, wire, answer, pair[1]])),
        "adaptive": score(row[2], 1, 100),
        "static": score(1, 1, 100),
    }
    for key, count, peak in [("ns", "rounds", False), ("rss", "rss", True)]:
        samples = [[], []]
        for i in range(META["clock"][count]):
            for side in [i % 2, 1 - i % 2]:
                with temporary(pair) as root, TemporaryDirectory(prefix="zyme-source-") as cache:
                    cmd, raw = (
                        ([ref.ORIGIN, root, "snapshot", "-"], source) if side == 0 else ([BIN, "3"], wire)
                    )
                    samples[side].append(sample(root, cmd, raw, environment(root, cache), answer, peak))
                    untouched(root, pair)
        report[key] = score(*map(median, samples), 1000)
        report[key + "_samples"] = samples
    return report


def evidence():
    import funding_proof

    peers = ref.pinned.pins()
    with ref.Channel(os.environ["ZYME"]) as channel:
        proof = funding_proof.verify(channel, META)
        records, pages, states, source = histories(channel)
    assert {r[1] for r in records} == {1, 2}
    errors = rejected()
    assert len(errors) == len({row[0] for row in errors})
    faults = malformed(source)
    live = pagination(source, CASES[5])
    benches = [workload(*case) for case in META["work"]]
    return (
        {
            "peers": peers,
            "spec": digest(SPEC),
            "queries": digest(packed(CASES)),
            "proof": proof,
            "cases": records,
            "rows": [len(pages), digest(packed(pages))],
            "lifecycle": states,
            "rejected": errors,
            "faults": [len(faults), digest(packed(faults))],
            "live": live,
            "work": [b[0] for b in benches],
        },
        pages,
        faults,
        benches,
    )


def verify(attach=None):
    settings = ref.pinned.conditions(ref.ORIGIN, BIN, ref.WTN)
    result, rows, faults, benches = evidence()
    expected = json.loads((HERE / "expected.json").read_bytes())
    assert packed(result) == packed(expected), [
        k for k in set(result) | set(expected) if result.get(k) != expected.get(k)
    ]
    reports = [measure(*bench) for bench in benches]
    assert settings == ref.pinned.conditions(ref.ORIGIN, BIN, ref.WTN)
    cases = result["cases"]
    assert len(rows) == sum(r[2] for r in cases)
    summary = {
        "cases": len(cases),
        "sparse": sum(r[1] == 1 for r in cases),
        "queries": len(rows),
        "funds": sum(r[3] for r in cases),
        "orders": sum(r[4] for r in cases),
        "refused": sum(r[5] for r in cases),
        "prefixes": result["lifecycle"][2],
        "rejected": len(result["rejected"]),
        "faults": len(faults),
        "proof": result["proof"][0],
        "live": result["live"][:5],
        "sha256": digest(packed(result)),
    }
    life = result["lifecycle"]
    records = [
        [summary],
        cases,
        rows,
        reports,
        [result["proof"], life[:3], *life[3]],
        faults,
        [result["live"]],
        [result["peers"], settings, *result["work"], *result["rejected"]],
    ]
    assert len(records) == len(META["evidence"]["refs"])
    more = attach(records) if attach is not None else {}
    assert settings == ref.pinned.conditions(ref.ORIGIN, BIN, ref.WTN)
    assert digest(packed(result)) == summary["sha256"]
    assert records[3][: len(reports)] == reports and len(reports) == len(benches)
    serialized = packed(records) + b"\n"
    assert len(serialized) <= 262144
    with TemporaryDirectory(dir=DEST) as folder:
        path = Path(folder) / "result"
        path.write_bytes(serialized)
        path.replace(DEST / f"{BIN.name}-evidence.json")
    prior = ref.order.BIN
    try:
        ref.order.BIN = BIN
        count = ref.order.check_archive(records)
    finally:
        ref.order.BIN = prior
    return {
        **summary,
        **more,
        "refs": list(map(len, records)),
        "pages": count,
        "metrics": [[r[k] for k in META["metrics"]] for r in reports],
    }


if __name__ == "__main__":
    print(packed(verify()).decode())
