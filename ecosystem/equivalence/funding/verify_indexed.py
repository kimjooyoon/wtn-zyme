from hashlib import sha256
import json
import os
from statistics import median
from struct import pack
from tempfile import TemporaryDirectory

import maturity
import verify_funding as base
import verify_rank as rank
from verify_funding import (
    BIN,
    CASES,
    HERE,
    PROOF,
    create,
    digest,
    environment,
    packed,
    ref,
    reference,
    sample,
    score,
    snapshot,
    temporary,
    untouched,
)

SPEC = (HERE / "indexed.json").read_bytes()
META = json.loads(SPEC)
STAMP = sha256(SPEC).digest()
CASES_RAW = (HERE / "indexed_cases.json").read_bytes()
PLAN = json.loads(CASES_RAW)


def frame(pair, query, mode=0, ratio=None):
    packet = maturity.frame(pair, query, mode)
    assert packet[6] == 10 and packet[12:44].hex() == META["base"][1]
    select = b"\x00" if ratio is None else b"\x01" + pack("<HH", *ratio)
    wire = bytearray(base.payload(STAMP + packet[44:] + select))
    wire[6] = META["v"]
    return bytes(wire)


def fund(i):
    return ("나", "a", "가", "Z")[i % 4] + str(i)


def payer(i):
    return ("p", "가", "q")[i % 3]


def offer(i, size, width, form):
    n = size * width
    if form == 0:
        return str(i)
    if form == 1:
        return str(n - 1 - i)
    if form == 2:
        return ("한", "z", "A", "9", "가")[i % 5] + str(i)
    raise ValueError(form)


def orders(size, width, form, topups):
    if not topups:
        for who in ("p", "가", "q"):
            yield [1, who, 10**9]
    for i in range(size * width):
        who, key, j = payer(i), offer(i, size, width, form), i % width
        earned = 2 + i % 43
        free = 0
        if topups:
            yield [1, who, earned]
            if i % 7 in (1, 6):
                free = 1 + i % 9
                yield [0, who, free]
        yield [4, key, who, free + earned, *(["m"] if j % 2 else []), PROOF]
        yield [10, key, who, fund(j), 1, 3 + j % 3, 6 + j % 3, earned]


def suffix(size, width, form, phase):
    if phase == 0:
        return
    cancel = {i for i in range(size * width) if i // width in (2, 49, 51, 99)}
    for i in sorted(cancel, reverse=True):
        yield [5, offer(i, size, width, form), payer(i)]
    yield [17]
    if phase == 1:
        yield [18]
        return
    for i in reversed(range(width)):
        yield [11, fund(i), "m", f"r{i}"]
    first = offer(0, size, width, form)
    yield [8, first, "m", [3, "78"]]
    yield [18]
    for i in range(size * width - 1, 0, -1):
        if i not in cancel and i % 11 != 5:
            yield [9, offer(i, size, width, form), "m", first]
    if phase == 3:
        yield from [[17]] * 7


def run(shape, ratio=None):
    size, width, form, topups, phase = shape
    commands = reference(orders(size, width, form, topups)) + reference(suffix(size, width, form, phase))
    pair = create(commands)
    query = CASES[5] if phase != 3 else [1, [fund(0)], 4096, 0, 0, 0]
    row, pages, streams = base.compare(shape, pair, query, True, frame)
    assert row[2] == len(pages) and row[4] == (size if phase == 3 else size * width)
    seen = {}
    for line in streams[2].splitlines():
        page = json.loads(line)
        if isinstance(page, list):
            continue
        seen.setdefault(page["fund"], []).extend(r["offer"] for r in page["offers"])
    for j in range(width if phase != 3 else 1):
        ids = (offer(i, size, width, form) for i in range(j, size * width, width))
        assert seen[fund(j)] == sorted(ids)
    old = maturity.frame(pair, query, 1)
    if size >= 11 or width >= 2 or topups:
        with temporary(pair) as root:
            p = ref.run(root, [BIN, "3"], old)
            assert (p.returncode, p.stdout, p.stderr) == (1, b"", b"[-1,26,0]\n")
            untouched(root, pair)
    if ratio is not None:
        select(pair, query, streams, ratio)
    return row, pair, streams


def select(pair, query, streams, ratio, status=0):
    header, pairs = rank.exchanges(streams, ratio)
    wire = frame(pair, query, 0, ratio)
    reads, answer = rank.request(pair, wire, pairs, status)
    for mode in (1, 2):
        with temporary(pair) as root:
            p = ref.run(root, rank.CMD, frame(pair, query, mode, ratio) + reads)
            want = (1, b"", b"[-1,26,0]\n") if mode == 1 and status else (status, answer, b"")
            assert (p.returncode, p.stdout, p.stderr) == want
            untouched(root, pair)
    return [header, 1 + len(pairs), len(wire + reads), len(answer), digest(answer)]


def benchmark(shape):
    row, pair, streams = run(shape)
    receipts = select(pair, CASES[5], streams, [1, 2])
    prior = maturity.frame(pair, CASES[5], 0)
    with temporary(pair) as root:
        p = ref.run(root, [BIN, "3"], prior)
        assert (p.returncode, p.stdout, p.stderr) == (0, streams[2], b"")
        untouched(root, pair)
    assert receipts[0][:3] == [row[2], len(streams[2]), row[7]]
    return [row, receipts], pair, streams, prior


def measure(receipt, pair, streams, prior):
    row, page = receipt
    source, packet, answer = streams
    clock = maturity.META["clock"]
    ns, rss, calls = maturity.META["targets"]
    assert [digest(v) for v in [source, answer, pair[1]]] == row[6:]
    assert row[2] == source.count(b"\n")
    report = {
        "bytes": list(map(len, [source, packet, prior, answer, pair[1]])),
        "adaptive": score(row[2], 1, calls),
        "selected": score(row[2], page[1], calls),
        "static": score(1, 1, calls),
    }
    for key, count, peak, goal in [("ns", "rounds", False, ns), ("rss", "rss", True, rss)]:
        times = [[], [], []]
        assert clock[count] % 3 == 0 and clock[count] % 2 == 1
        for turn in range(clock[count]):
            rotate = 1 if (turn // 3) % 2 == 0 else -1
            for j in range(3):
                side = (turn + rotate * j) % 3
                with temporary(pair) as root, TemporaryDirectory(prefix="zyme-source-") as cache:
                    cmd = [ref.ORIGIN, root, "snapshot", "-"] if side == 0 else [BIN, "3"]
                    data = (source, packet, prior)[side]
                    times[side].append(sample(root, cmd, data, environment(root, cache), answer, peak))
                    untouched(root, pair)
        origin, indexed, previous = map(median, times)
        report[key] = score(origin, indexed, goal)
        report["prior_" + key] = score(previous, indexed, goal)
        report[key + "_samples"] = times
    return report


def contracts():
    assert META["base"] == ["maturity.json", digest(maturity.SPEC)]
    assert META["rank"] == ["rank.json", digest(rank.SPEC)]
    assert rank.META["base"] == META["base"]
    assert maturity.META["base"] == ["protocol.json", digest(base.SPEC)]
    assert PLAN["clock"] == ["maturity.json", "clock"]
    assert PLAN["order"] == ["wtn", "indexed", "auto10"]
    assert META["argv"] == [[3], [3, 52]]
    assert PLAN["channels"] == [[19], [44], [45], [46]]
    specs = {"protocol.json": base.META, "maturity.json": maturity.META, "rank.json": rank.META}
    programs = []
    with ref.Channel(os.environ["ZYME"]) as ch:
        assert ch(44)[1] == base.schema()
        for op, rel, source, i in META["links"]:
            assert rel == "uses"
            spec = specs[source]
            policy, code = spec["policy"], spec["code"]
            if source == "protocol.json":
                policy, code = policy[i], code[i]
            else:
                assert i == 0
            lowered = ch(19, policy)
            assert lowered[1] == code and lowered[3:5] == [[], 0]
            programs.append([op, digest(packed(lowered))])
        (key, _, _), (_, events, offsets) = base.lower(ch, base.schema(), PLAN["history"])
    assert len(programs) == 4
    return [key, programs], bytes(events), offsets


def transitions(events, offsets):
    source = create(events)
    values = []
    fallback = set(PLAN["fallback"])
    for i, end in enumerate([0, *(start + count for _, start, count in offsets)]):
        pair = [source[0], source[1][:end]]
        query = CASES[5] if i != len(offsets) else [1, ["b"], 4096, 0, 0, 0]
        row, _, streams = base.compare(i, pair, query, i not in fallback, frame)
        if i == len(offsets):
            page = json.loads(streams[2])
            assert page["state"] == "ended" and page["orders"] == 2
            assert [(o["offer"], o["phase"]) for o in page["offers"]] == [
                ("10", "paid"), ("3", "paid")
            ]
        values.append(row)
    assert sum(row[1] == 2 for row in values) == len(fallback)
    return values


def cursors():
    rows = []
    for shape in PLAN["cases"]:
        row, _, _ = run(shape, [1, 2])
        rows.append(row)
    for form in (0, 2):
        pair = create(reference(orders(101, 3, form, 1)) + reference(suffix(101, 3, form, 2)))
        ids = sorted(offer(i, 101, 3, form) for i in range(0, 303, 3))
        for start in PLAN["boundary"]:
            ident = ids[start] if start < len(ids) else ids[-1] + "z"
            for word in [ident, ident + "-"]:
                query = [1, [fund(0), word], 4096, 0, 0, 0]
                row, _, streams = base.compare([form, word], pair, query, True, frame)
                found = [
                    entry["offer"] for line in streams[2].splitlines() for entry in json.loads(line)["offers"]
                ]
                assert found == [key for key in ids if key >= word]
                rows.append(row)
    pair = create(reference(orders(3, 101, 2, 1)))
    for i in PLAN["query"]:
        row, pages, streams = base.compare(i, pair, CASES[i], True, frame)
        for at, (op, _, _, _) in enumerate(pages):
            if op == 0:
                select(pair, CASES[i], streams, [at, len(pages)])
        rows.append(row)
    return rows


def refused():
    rows = []
    for i, (mark, *bad) in enumerate(PLAN["invalid"]):
        events = PLAN["history"][:mark] + bad
        pair = [b"", reference(events + PLAN["tail"])]
        ask = b"funds 0\n"
        with temporary(pair) as root:
            oracle = snapshot(root, ask, ref.ORIGIN)
            assert oracle.returncode == 1 and not oracle.stderr
            result = json.loads(oracle.stdout)
            assert result["error"] == "refused"
            failures = result["because"].splitlines()
            at = [int(line.partition(": ")[0].split()[1]) for line in failures]
            assert at[0] == mark + 1 and at == sorted(set(at))
            assert at[-2:] == [len(events) + 1, len(events) + 2]
            expected = (1, oracle.stdout, b"")
            supplied = snapshot(root, ask, ref.WTN)
            assert (supplied.returncode, supplied.stdout, supplied.stderr) == expected
            untouched(root, pair)
        for mode in [0, 1, 2]:
            with temporary(pair) as root:
                proc = ref.run(root, [BIN, "3"], frame(pair, CASES[3], mode))
                want = (1, b"", b"[-1,26,0]\n") if mode == 1 else expected
                assert (proc.returncode, proc.stdout, proc.stderr) == want, (i, mode)
                untouched(root, pair)
        streams = ask, frame(pair, CASES[3]), oracle.stdout
        receipt = select(pair, CASES[3], streams, [1, 1], 1)
        rows.append([at, digest(pair[1]), digest(oracle.stdout), digest(packed(receipt))])
    assert len(rows) == len({row[1] for row in rows})
    return rows


def malformed():
    pair = create(reference(PLAN["history"]))
    source = frame(pair, CASES[5])
    wire = frame(pair, CASES[5], 0, [1, 2])
    denied = []

    def reject(msg, code, argv=rank.CMD):
        with temporary(pair) as root:
            proc = ref.run(root, argv, msg)
            assert (proc.returncode, proc.stdout, proc.stderr) == (1, b"", packed([-1, code, 0]) + b"\n")
            untouched(root, pair)
        denied.append([digest(msg), code, len(argv)])

    def rewrap(body):
        msg = bytearray(base.payload(body))
        msg[6] = META["v"]
        return msg

    for k in [4, 5, 6, 7, 11, 12, 43, 45, 76, 77, 108]:
        altered = bytearray(source)
        altered[k] ^= 1
        reject(altered, 27 if k < 12 else 31)
    reject(source + source, 27, [BIN, "3"])
    reject(rewrap(source[12:-1]), 27)
    reject(rewrap(source[12:-1] + b"\x02"), 26)
    reject(rewrap(source[12:] + b"\x01"), 27)
    reject(wire, 26, [BIN, "3"])
    reject(frame(pair, CASES[5], 3), 26)
    for n in [1, 2, 3, 4]:
        reject(rewrap(wire[12:-n]), 27)
    for ratio in ([1, 0], [0, 0], [65535, 65534]):
        reject(frame(pair, CASES[5], 0, ratio), 26)
    other = [b"", pair[1] + b"cancel unknown z\n"]
    reject(frame(other, CASES[5]), 31)
    reject(frame([b"day\n", pair[1]], CASES[5]), 31)
    pair = other
    reject(source, 31)
    return denied


def evidence():
    peers = ref.pinned.pins()
    graphs, events, offsets = contracts()
    cases = [transitions(events, offsets), cursors(), refused(), malformed()]
    work = [benchmark(shape) for shape in PLAN["work"]]
    result = {
        "peers": peers,
        "spec": digest(SPEC),
        "plan": digest(CASES_RAW),
        "graphs": graphs,
        "checks": [[len(rows), digest(packed(rows))] for rows in cases],
        "work": [bench[0] for bench in work],
    }
    return result, cases, work


def verify():
    if not __debug__:
        raise SystemExit(2)
    settings = ref.pinned.conditions(ref.ORIGIN, BIN, ref.WTN)
    data, cases, work = evidence()
    expected = json.loads((HERE / "indexed.expected.json").read_bytes())
    assert packed(data) == packed(expected), [
        name for name in set(data) | set(expected) if data.get(name) != expected.get(name)
    ]
    samples = [measure(*bench) for bench in work]
    assert settings == ref.pinned.conditions(ref.ORIGIN, BIN, ref.WTN)
    fields = PLAN["metrics"]
    scores = [[item[0][0], *[report[k] for k in fields]] for item, report in zip(data["work"], samples)]
    summary = {
        "sha256": digest(packed(data)),
        "checks": [n for n, stamp in data["checks"]],
        "pages": sum(row[2] for rows in cases[:2] for row in rows),
        "goals": [sum(int(r[k][3]) for r in samples) for k in fields],
    }
    assert len(work) == len(scores) == len(PLAN["work"])
    cases.append([[receipt, report] for receipt, report in zip(data["work"], samples)])
    return summary, scores, cases


def attach(records):
    summary, scores, cases = verify()
    rid, *labels = PLAN["sources"]
    assert len(labels) == len(cases) and base.META["evidence"]["refs"][rid - 1] == "sources"
    entries = records[rid - 1]
    summary["rows"] = [rid, len(entries), list(map(len, cases))]
    for tag, rows in enumerate(cases):
        for row in rows:
            entry = [META["v"], tag, row]
            assert len(packed(packed(entry).decode())) < 1850
            entries.append(entry)
    records[0][0]["indexed"] = summary
    assert len(packed(packed(records[0][0]).decode())) < 1910
    return scores


if __name__ == "__main__":
    import indexed_limits

    summary, scores, _ = verify()
    summary["limits"] = indexed_limits.verify(frame, META["limits"])
    print(packed({**summary, "fields": PLAN["metrics"], "metrics": scores}).decode())
