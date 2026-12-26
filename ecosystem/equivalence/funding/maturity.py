from copy import deepcopy
from hashlib import sha256
from itertools import product
import json
import os
import sys
from statistics import median
from tempfile import TemporaryDirectory

import verify_funding as base
from verify_funding import (
    BIN,
    CASES,
    HERE,
    PROOF,
    create,
    digest,
    environment,
    groups,
    lifecycle,
    lower,
    packed,
    ref,
    reference,
    sample,
    schema,
    score,
    snapshot,
    temporary,
    untouched,
)
from funding_proof import MAX, formula, solve

SPEC = (HERE / "maturity.json").read_bytes()
META = json.loads(SPEC)
STAMP = sha256(SPEC).digest()


def frame(pair, query, mode=0):
    wire = bytearray(base.frame(pair, query, mode))
    wire[6] = META["v"]
    wire[12:44] = STAMP
    return bytes(wire)


def proof(ch):
    policy = META["policy"]
    code = ch(19, policy)[1]
    assert code == META["code"]
    checks = [solve(formula(ch, code, 2), b"unsat")]
    for i, node in META["mutants"]:
        edit = deepcopy(policy)
        edit[3][i] = node
        changed = ch(19, edit)[1]
        checks.append(solve(formula(ch, changed, 2), b"sat"))
    rows = []
    for day, held, (raised, target), flags in product(
        [0, 1, 2, 3, 4, 5, MAX], range(2), [(33, 34), (34, 34), (MAX, 34)], product(range(2), repeat=5)
    ):
        maker, independent, active, payer, evidence = flags
        args = [day, 2, 4, held, raised, target, *flags]
        opened = not held and day < 2
        reserved = bool(held) and day < 4
        result = [
            opened,
            reserved,
            opened and raised >= target and maker and independent,
            opened and active and payer,
            reserved and maker and active and evidence,
            opened or reserved,
        ]
        expected = [[5, bool(x)] for x in result]
        assert packed(ch(34, code, args, [])[3]) == packed([1, expected])
        rows.append([args, expected])
    return [len(rows), digest(packed(rows)), checks]


def workflow(phase, funds, n):
    yield from groups([n] * funds)
    for i in range(funds):
        yield [5, f"o.{i:04}.000002", "p"]
    yield [17]
    if phase == 0:
        yield [18]
        return
    for i in range(funds):
        yield [11, f"f.{i:04}", "m", f"r.{i:04}"]
    yield [18]
    yield [8, "o.0000.000000", "m", [3, "78"]]
    for i in range(funds):
        for k in range(n):
            if k % 7 == 6 or k == 2 or i == k == 0:
                continue
            yield [9, f"o.{i:04}.{k:06}", "m", "o.0000.000000"]
    yield [17]
    if phase == 2:
        yield from [[17]] * 4


def compare(ident, pair, query, sparse=True):
    row, pages, streams = base.compare(ident, pair, query, sparse, frame)
    with temporary(pair) as root:
        check = ref.run(root, [BIN, "3"], base.frame(pair, query))
        assert (check.returncode, check.stdout, check.stderr) == (0, streams[2], b"")
        untouched(root, pair)
    return row, pages, streams


def sparse_orders():
    yield [1, "p", 9000]
    yield [1, "q", 9000]
    for i, (size, hash_hex, by) in enumerate(
        [(53, "deadbeef", ""), (51, "deadbeef", ""), (5, "ab", "m"), (9, "deadbeef", "k")]
    ):
        for j in range(size):
            key = f"a{i}.{j:03}"
            who = "p" if j % 2 == 0 else "q"
            yield [4, key, who, 21, *([by] if by else []), [4, hash_hex]]
            yield [10, key, who, f"f{i}", 19, 2 + i, 4 + i, 21]


def valid(ch):
    cases = []
    page_rows = []

    def run(pair, query, sparse=True):
        i = len(cases)
        row, pages, (_, _, data) = compare(i, pair, query, sparse)
        cases.append(row)
        page_rows.extend([[i, n, *r] for n, r in enumerate(pages)])
        return [json.loads(v) for v in data.splitlines()]

    life = list(lifecycle())
    (job, _, _), (_, data, offsets) = lower(ch, schema(), life)
    assert bytes(data) == reference(life)
    full = create(bytes(data))
    marks = [0] + [start + length for _, start, length in offsets]
    for i, end in enumerate(marks):
        pair = [full[0], full[1][:end]]
        mode = i <= 3 or i >= 11 or i % 2 == 1
        run(pair, CASES[5], mode)
        detail = run(pair, CASES[-1], mode)[0]
        if i >= 13:
            assert detail["orders"] == 3 and detail["counted"] == 63
            assert detail["reserved"] == {"by": "m", "day": 0, "request": "예약"}
            assert detail["state"] == ("reserved" if i < 20 else "ended")
    first = life[:11]
    for suffix, amount, phase, orders, counted in [
        ([[18]], 24, "cancelled", 3, 66),
        ([[18], [11, "기금", "m", "약"]], 24, "cancelled", 3, 66),
        ([[11, "기금", "m", "약"], [18], [18]], 20, "offered", 4, 85),
        ([[11, "기금", "m", "약"], [8, "공동0", "m", [3, "78"]], [18]], 24, "paid", 4, 85),
        ([[17], [17], [18]], 24, "cancelled", 0, 0),
        ([[5, "공동0", "p"], [11, "기금", "m", "약"], [18]], 24, "cancelled", 3, 66),
        ([[11, "기금", "m", "약"], [17], [17], [17], [17], [18]], 24, "ignored", 4, 85),
    ]:
        view = run(create(reference(first + suffix)), CASES[-1])[0]
        entry = view["offers"][0]
        assert (entry["amount"], entry["phase"], view["orders"], view["counted"]) == (
            amount,
            phase,
            orders,
            counted,
        )
    raw = list(sparse_orders())
    tail = [
        *[[5, f"a0.{i:03}", "p" if i % 2 == 0 else "q"] for i in [0, 48, 49, 50, 51]],
        [11, "f0", "m", "r"],
        [8, "a0.052", "m", [3, "deadbeef"]],
        [17],
        [11, "f1", "m", "b"],
        [11, "f2", "m", "c"],
        [11, "f3", "k", "r"],
        [8, "a2.002", "m", [3, "ab"]],
        [9, "a1.050", "m", "a0.052"],
        [9, "a1.049", "m", "a1.050"],
        [17],
        [17],
        [17],
        [9, "a1.000", "m", "a0.052"],
    ]
    for day in range(5):
        pair = create(reference(raw + tail + [[17]] * day))
        run(pair, CASES[5])
        for fund in ("f0", "f1", "f2", "f3"):
            record = run(pair, [1, [fund], 3, 0, 0, 0])[0]
            assert record["today"] == 4 + day
        if day == 0:
            for start in ("a0.048", "a0.049", "a0.050", "a0.051", "a0.052"):
                view = run(pair, [1, ["f0", start], 2, 0, 0, 0])[0]
                assert view["offers"][0]["phase"] == ("paid" if start == "a0.052" else "cancelled")
    for who in ("p", "q"):
        rest = [[5, f"a0.{j:03}", who] for j in range(int(who == "q"), 53, 2)]
        pair = create(reference(raw + rest + [[11, "f0", who, "r"]]))
        assert run(pair, [1, ["f0"], 1, 0, 0, 0])[0]["reserved"]["by"] == who
    for length in [1, 4096]:
        hexdata = "ac" * length
        contents = reference(
            [
                [1, "p", 30],
                [4, "k", "p", 30, [4, hexdata]],
                [10, "k", "p", "g", 20, 2, 3, 30],
                [11, "g", "m", "r"],
                [8, "k", "m", [3, hexdata]],
            ]
        )
        contents = contents.replace(
            b"prove k m " + hexdata.encode(), b"prove k m " + hexdata.upper().encode()
        )
        pair = [b"", contents]
        assert run(pair, [1, ["g"], 1, 0, 0, 0])[0]["offers"][0]["phase"] == "paid"
    long_name = "가" * 166 + "a"
    key = "n" * 500
    pair = create(
        reference(
            [
                [1, "p", 10**9],
                [4, key, "p", 10**9, PROOF],
                [10, key, "p", long_name, 950000000, 1, 10**9, 10**9],
                [11, long_name, "m", key],
                [8, key, "m", [3, "78"]],
            ]
        )
    )
    assert run(pair, [1, [long_name, key], 1, 0, 0, 0])[0]["offers"][0]["amount"] == 10**9
    pair = create(reference(workflow(1, 4, 101)))
    for q in [[0, ["0"], cap, selector, 0, 10] for cap in [1, 2, 3, 4, 8, 4096] for selector in [0, 1, 2]]:
        run(pair, q)
    return cases, page_rows, [job, digest(bytes(data)), len(marks)], pair


def refused():
    raw = list(sparse_orders())
    r0 = [11, "f0", "m", "r"]
    r1 = [11, "f1", "m", "b"]
    r2 = [11, "f2", "m", "c"]
    r3 = [11, "f3", "k", "r"]
    paid = [8, "a0.000", "m", [3, "deadbeef"]]
    again = [9, "a1.000", "m", "a0.000"]
    cancel = [5, "a0.000", "p"]
    failures = [
        [[5, "a0.000", "q"]],
        [cancel, cancel],
        [[17], [17], cancel],
        [[17], [17], r0],
        [[11, "f2", "wrong", "c"]],
        [[11, "f0", "p", "r"]],
        [r0, r0],
        [r0, [11, "f1", "m", "r"]],
        [r0, [11, "f0", "k", "b"]],
        [r0, cancel],
        [paid],
        [r0, [8, "a0.000", "k", [3, "deadbeef"]]],
        [r0, [8, "a0.000", "m", [3, "0012"]]],
        [r0, [8, "a0.000", "m", [3, "aa" * 4097]]],
        [r0, paid, paid],
        [r0, r1, again],
        [r0, paid, r1, again, again],
        [r0, paid, r2, [9, "a2.003", "m", "a0.000"]],
        [r0, paid, r3, [9, "a3.000", "k", "a0.000"]],
        [r0, [17], [17], [17], [17], paid],
        [r0, paid, r1, *[[17]] * 5, again],
        [r0, r1, [9, "a1.000", "m", "a0.099"]],
        [r0, [9, "a0.000", "m", "a0.000"]],
        [[5, "a0.053", "p"]],
        [[5, "z", "p"]],
        [[11, "missing", "m", "r"]],
        [cancel, r0, paid],
        [r0, paid, cancel],
        [[11, "f0", "m", "q" * 501]],
        [[11, "f0", "x" * 101, "r"]],
        [r0, [8, "a0.000", "m", "not_hex"]],
    ]
    trials = [raw + suffix for suffix in failures]
    life = list(lifecycle())
    trials.extend([life[:5] + [[11, "기금", "m", "r"]], life[:11] + [[18], [5, "공동0", "p"]]])
    results = []
    for trial in trials:
        whole = trial + [[11, "never", "m", "r"], [5, "bad", "p"]]
        pair = [b"", reference(whole)]
        cmd = b"funds 0\n"
        with temporary(pair) as root:
            o = snapshot(root, cmd, ref.ORIGIN)
            want = o.returncode, o.stdout, o.stderr
            assert o.returncode == 1 and not o.stderr, (len(results), o.stdout[:110])
            fail = json.loads(o.stdout)
            prefix, reason = fail["because"].split(": ", 1)
            assert prefix == f"line {len(trial)}" and fail["error"] == "refused", (len(results), fail)
            if ref.WTN != ref.ORIGIN:
                also = snapshot(root, cmd, ref.WTN)
                assert (also.returncode, also.stdout, also.stderr) == want
            untouched(root, pair)
        for encode, mode in [(base.frame, 0), (frame, 0), (frame, 1), (frame, 2)]:
            with temporary(pair) as root:
                p = ref.run(root, [BIN, "3"], encode(pair, CASES[5], mode))
                expected = (1, b"", b"[-1,26,0]\n") if mode == 1 else want
                assert (p.returncode, p.stdout, p.stderr) == expected, (
                    len(results),
                    mode,
                    p.stdout[:90],
                    p.stderr[:90],
                )
                untouched(root, pair)
        key, sep, _ = reason.partition(": ")
        results.append(
            [len(trial), key if sep and key.isidentifier() else None, digest(pair[1]), digest(o.stdout)]
        )
    assert len(results) == len({r[2] for r in results})
    return results


def contracts(pair):
    source = frame(pair, CASES[5])
    old = base.frame(pair, CASES[5])
    rows = []
    with temporary(pair) as root:
        for k in [6, 12, 43, 45, 76, 77, 108]:
            wire = bytearray(source)
            wire[k] ^= 1
            if k == 6:
                wire[k] = 9
            rows.append([bytes(wire), 31])
        rows.extend([(source[:12] + old[12:], 31), (source + source, 27), (source[:-1], 27)])
        for wire, code in rows:
            p = ref.run(root, [BIN, "3"], wire)
            assert (p.returncode, p.stdout, p.stderr) == (1, b"", packed([-1, code, 0]) + b"\n")
            untouched(root, pair)
    return [[digest(wire), code] for wire, code in rows]


def workload(phase, funds, n):
    events = reference(workflow(phase, funds, n))
    pair = create(events)
    query = CASES[12] if phase == 2 else CASES[5]
    row, observed, streams = compare([phase, funds, n], pair, query)
    pages = (funds + 49) // 50 if phase != 2 else 0
    assert row[2] == len(observed) == pages + funds * ((n + 49) // 50)
    assert row[3:6] == [0 if phase == 2 else funds, funds * n, 0]
    data = [json.loads(line) for line in streams[2].splitlines()]
    total = 0
    for group in data:
        if isinstance(group, list):
            continue
        fund = int(group["fund"].split(".")[1])
        assert group["state"] == META["phase"][phase]
        assert group["orders"] == n - (3 if phase == 0 else 1)
        assert group["today"] == [1, 2, 6][phase]
        if phase:
            assert group["reserved"] == {"day": 1, "by": "m", "request": f"r.{fund:04}"}
        for order in group["offers"]:
            k = int(order["offer"].split(".")[-1])
            if k == 2 or (phase == 0 and k < 2):
                expected = "cancelled"
            elif phase == 0:
                expected = "funding"
            elif k % 7 == 6:
                expected = "offered" if phase == 1 else "ignored"
            else:
                expected = "paid"
            assert order["phase"] == expected
            assert order["free"] == 0
            if expected not in ("funding", "offered"):
                assert order["earned"] == order["counted"] == 0
            total += 1
    assert total == funds * n
    return row, pair, streams


def mixed():
    sizes = [152, 151, 51, 50]
    special = {0, 1, 48, 49, 50, 51, 98, 99, 100, 101, 149, 150, 151}
    values = {}
    credits = []
    events = []
    for f, n in enumerate(sizes):
        for j in range(n):
            key = f"x{f}.{j:03}"
            who = f"p{f}.{j:03}"
            free = 1 + j % 6 if f == 3 or j in special else 0
            earned = 2 + (j * 11) % 47
            values[key] = (free, earned)
            credits.append([1, who, earned])
            if free:
                credits.append([0, who, free])
            events.extend([[4, key, who, free + earned, PROOF], [10, key, who, f"h{f}", 1, 2, 4, earned]])
    cancelled = {"x0.049", "x0.052", "x1.099", "x1.100", "x2.050"}
    paid = {"x1.000", "x1.050", "x1.149"}
    actions = [[5, k, "p" + k[1:]] for k in sorted(cancelled)]
    actions.extend(
        [
            [11, "h1", "m", "r"],
            [8, "x1.000", "m", [3, "78"]],
            [9, "x1.050", "m", "x1.000"],
            [9, "x1.149", "m", "x1.050"],
            [18],
            [18],
            [11, "h0", "m", "s"],
        ]
    )
    receipts = []
    for days in (0, 2, 4):
        pair = create(reference(credits + events + actions + [[17]] * days))
        for f, n in enumerate(sizes):
            query = [1, [f"h{f}"], 4096, 0, 0, 0]
            row, _, (_, _, out) = compare([days, f], pair, query)
            receipts.append(row)
            header, *rest = [json.loads(line) for line in out.splitlines()]
            entries = [item for page in [header, *rest] for item in page["offers"]]
            assert len(entries) == n
            orders = counted = 0
            for j, item in enumerate(entries):
                key = f"x{f}.{j:03}"
                free, earned = values[key]
                removed = key in cancelled or (f != 1 and free != 0)
                reserved = f < 2
                visible = days < (4 if reserved else 2)
                if not removed and (visible or reserved):
                    orders += 1
                    counted += earned - (earned + 19) // 20
                phase = (
                    "cancelled"
                    if removed
                    else (
                        "paid"
                        if key in paid
                        else (
                            ("offered" if visible else "ignored")
                            if reserved
                            else ("funding" if visible else "cancelled")
                        )
                    )
                )
                amount = earned if f == 1 and key not in paid and key not in cancelled else earned + free
                balance = earned if phase in ("offered", "funding") else 0
                assert [item[k] for k in ("offer", "phase", "amount", "earned", "free")] == [
                    key,
                    phase,
                    amount,
                    balance,
                    0,
                ]
            assert (header["orders"], header["counted"]) == (orders, counted)
    return receipts


def evidence():
    assert META["base"] == ["protocol.json", digest(base.SPEC)]
    peers = ref.pinned.pins()
    with ref.Channel(os.environ["ZYME"]) as channel:
        cert = proof(channel)
        cases, pages, life, pair = valid(channel)
    mixed_cases = mixed()
    faults = refused()
    bad = contracts(pair)
    live = base.pagination(pair, CASES[5], frame)
    benches = [workload(*case) for case in META["work"]]
    return (
        {
            "peers": peers,
            "spec": digest(SPEC),
            "proof": cert,
            "cases": cases,
            "rows": [len(pages), digest(packed(pages))],
            "life": life,
            "refused": faults,
            "faults": bad,
            "live": live,
            "work": [b[0] for b in benches],
            "mixed": mixed_cases,
        },
        pages,
        benches,
    )


def measure(row, pair, streams):
    source, packet, answer = streams
    phase, funds, n = row[0]
    query = CASES[12] if phase == 2 else CASES[5]
    replay = frame(pair, query, 2)
    assert len(packet) == len(replay) and [i for i, (a, b) in enumerate(zip(packet, replay)) if a != b] == [
        44
    ]
    assert row[2] == source.count(b"\n")
    assert [digest(v) for v in [source, answer, pair[1]]] == row[6:]
    clock = META["clock"]
    ns, rss, requests = META["targets"]
    report = {
        "phase": phase,
        "funds": funds,
        "orders_each": n,
        "bytes": list(map(len, [source, packet, answer, pair[1]])),
        "adaptive": score(row[2], 1, requests),
        "static": score(1, 1, requests),
        "output": row[7],
    }
    for key, count, peak, goal in [("ns", "rounds", False, ns), ("rss", "rss", True, rss)]:
        samples = [[], [], []]
        assert clock[count] % 3 == 0 and clock[count] % 2 == 1
        for turn in range(clock[count]):
            rotate = 1 if (turn // 3) % 2 == 0 else -1
            for slot in range(3):
                side = (turn + rotate * slot) % 3
                with temporary(pair) as root, TemporaryDirectory(prefix="zyme-source-") as cache:
                    cmd = [ref.ORIGIN, root, "snapshot", "-"] if side == 0 else [BIN, "3"]
                    data = (source, packet, replay)[side]
                    samples[side].append(sample(root, cmd, data, environment(root, cache), answer, peak))
                    untouched(root, pair)
        origin, project, control = map(median, samples)
        report[key] = score(origin, project, goal)
        report["replay_" + key] = score(control, project, goal)
        report[key + "_samples"] = samples
    return report


def verify():
    import terms

    settings = ref.pinned.conditions(ref.ORIGIN, BIN, ref.WTN)
    result, pages, benches = evidence()
    expected = json.loads((HERE / "maturity.expected.json").read_bytes())
    assert packed(result) == packed(expected), [
        k for k in set(result) | set(expected) if result.get(k) != expected.get(k)
    ]
    assert len(pages) == sum(case[2] for case in result["cases"])
    summary = {
        "cases": len(result["cases"]),
        "mixed": [len(result["mixed"]), sum(r[4] for r in result["mixed"])],
        "queries": len(pages),
        "sparse": sum(r[1] == 1 for r in result["cases"]),
        "refused": len(result["refused"]),
        "faults": len(result["faults"]),
        "proof": result["proof"][0],
        "terms": terms.verify(frame),
        "live": result["live"][:5],
        "sha256": digest(packed(result)),
    }
    reports = [measure(*bench) for bench in benches]
    summary["goals"] = [sum(row[k][3] for row in reports) for k in ("ns", "rss", "adaptive", "static")]
    assert settings == ref.pinned.conditions(ref.ORIGIN, BIN, ref.WTN)
    return summary, result, pages, reports


def metrics(reports):
    return [[r[k] for k in META["metrics"]] for r in reports]


def attach(records):
    import selection
    import verify_indexed
    import verify_rank

    summary, result, pages, reports = verify()
    names = base.META["evidence"]["refs"]
    assert all(names[rid - 1] == key for key, rid in META["evidence"])
    extra = {
        "cases": result["cases"],
        "rows": pages,
        "metrics": reports,
        "proof": [result["proof"], result["life"]],
        "faults": result["faults"],
        "live": [result["live"]],
        "sources": [*result["work"], *result["refused"], *result["mixed"]],
    }
    summary["from"] = list(map(len, records))
    for rid, name in enumerate(names[1:], 1):
        records[rid] = [*records[rid], *([10, entry] for entry in extra[name])]
    records[0][0]["maturity"] = summary
    return {
        "measure10": metrics(reports),
        "selected": selection.attach(records, workload, frame),
        "ranked": verify_rank.attach(records, frame, workload),
        "indexed_metrics": verify_indexed.attach(records),
    }


if __name__ == "__main__":
    if sys.argv[1:] == ["10"]:
        summary, _, _, reports = verify()
        out = {**summary, "metrics": metrics(reports)}
    else:
        assert len(sys.argv) == 1
        out = base.verify(attach)
    print(packed(out).decode())
