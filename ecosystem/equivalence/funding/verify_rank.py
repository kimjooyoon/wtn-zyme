from hashlib import sha256
import json
import os
from select import select
from statistics import median
from struct import pack
import subprocess
from tempfile import TemporaryDirectory

import selection
import verify_funding as base
from verify_funding import (
    BIN,
    CASES,
    HERE,
    create,
    digest,
    environment,
    groups,
    packed,
    ref,
    reference,
    sample,
    score,
    temporary,
    untouched,
)

SPEC = (HERE / "rank.json").read_bytes()
META = json.loads(SPEC)
CHUNK = META["limits"]["chunk"]
CLOCK = {**json.loads((HERE / META["base"][0]).read_bytes())["clock"], "wire": META["argv"]}
SAMPLES = [[META["v"], 2], [META["v"], 0], [10, 0]]
CMD = [BIN, *map(str, META["argv"])]


def frame(packet, ratio, mode=0):
    assert packet[6] == 10 and packet[12:44].hex() == META["base"][1]
    body = sha256(SPEC).digest() + bytes([mode]) + packet[45:] + pack("<HH", *ratio)
    wire = bytearray(base.payload(body))
    wire[6] = META["v"]
    return bytes(wire)


def exchanges(streams, ratio):
    source, _, answer = streams
    commands = source.splitlines()
    pages = answer.splitlines(keepends=True)
    n = len(pages)
    assert len(commands) == n
    a, b = ratio
    index = min(n - 1, n * a // b)
    page = pages[index]
    op = int(commands[index].split()[0] == b"fund")
    mark = [index, op, sum(map(len, pages[:index])), len(page), digest(page)]
    header = [n, len(answer), digest(answer), mark]
    data = [[i, page[i : i + CHUNK].hex()] for i in range(0, len(page), CHUNK)]
    limit, left, reserve = selection.META["window"]
    left = max(left, 3 * len(page) + 2048)
    assert left <= 1 << 24
    pairs = []
    for rid, rows in enumerate([[header], data], 1):
        for i, row in enumerate(rows):
            q = {"get": rid, "from": i, "take": 1, "tokens": limit}
            if not pairs:
                q.update(remaining=left, reserve=reserve)
            out = {"data": [row], "left": left, "n": len(rows)}
            if i + 1 < len(rows):
                out["next"] = {"from": i + 1, "get": rid}
            out["ref"] = rid
            charge = len(packed(packed(out).decode())) + 5
            assert charge <= min(limit, left - reserve, 4096)
            left -= charge
            out["left"] = left
            pairs.append((packed([52, q]) + b"\n", packed([52, out]) + b"\n"))
    return header, pairs


def request(pair, packet, pairs, status=0):
    with temporary(pair) as root, TemporaryDirectory(prefix="zyme-source-") as cache, subprocess.Popen(
        CMD,
        cwd=root,
        env=environment(root, cache),
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
    ) as proc:

        def ask(i):
            wire, wanted = pairs[i]
            proc.stdin.write(wire)
            proc.stdin.flush()
            assert select([proc.stdout], [], [], 30)[0]
            line = proc.stdout.readline(4097)
            assert line == wanted
            return json.loads(line)[1]["data"][0]

        try:
            proc.stdin.write(packet)
            header = ask(0)
            _, _, _, length, stamp = header[3]
            page = bytearray()
            for i in range((length + CHUNK - 1) // CHUNK):
                pos, raw = ask(i + 1)
                assert pos == len(page)
                page.extend(bytes.fromhex(raw))
            assert len(page) == length and digest(page) == stamp
        finally:
            proc.stdin.close()
            assert proc.wait(timeout=30) == status and not proc.stdout.read() and not proc.stderr.read()
        untouched(root, pair)
    return b"".join(wire for wire, _ in pairs), b"".join(out for _, out in pairs)


def compare(pair, streams, ratio, sparse=True, status=0):
    header, pairs = exchanges(streams, ratio)
    packet = frame(streams[1], ratio)
    queries, reply = request(pair, packet, pairs, status)
    for mode in (1, 2):
        with temporary(pair) as root:
            data = frame(streams[1], ratio, mode) + queries
            proc = ref.run(root, CMD, data)
            wanted = (1, b"", b"[-1,26,0]\n") if mode == 1 and not sparse else (status, reply, b"")
            assert (proc.returncode, proc.stdout, proc.stderr) == wanted, (ratio, mode, proc.stderr[:60])
            untouched(root, pair)
    return [ratio, header, len(pairs) + 1, digest(packet + queries), digest(reply)]


def scenarios(encode):
    rows = []
    pair = create(reference(groups([152, 49, 50, 51] + [1] * 99)))

    def run(book, key, sparse):
        query = CASES[key]
        source, answer, pages = base.trace(book, query)
        streams = source, encode(book, query), answer
        n = len(pages)
        indices = {0, n // 2, n - 1, *(i for i, p in enumerate(pages) if not p[0])}
        receipts = [compare(book, streams, [i, n], sparse) for i in sorted(indices)]
        rows.append([key, int(sparse), n, len(receipts), digest(packed(receipts))])

    for i in range(len(CASES)):
        run(pair, i, True)
    for extra in [b"pay p x 20\n", b"withdraw p 20\n"]:
        book = [pair[0], pair[1] + extra]
        for i in (5, 6, 12, 13):
            run(book, i, False)
    run(create(reference(base.lifecycle())), 17, True)
    return rows


def faults(encode):
    faults = []

    def reject(pair, wire, code, cmd=CMD):
        with temporary(pair) as root:
            result = ref.run(root, cmd, wire)
            assert (result.returncode, result.stdout, result.stderr) == (
                1,
                b"",
                packed([-1, code, 0]) + b"\n",
            )
            untouched(root, pair)
        faults.append([digest(wire), code, len(cmd)])

    pair = create(reference(groups([51])))
    packet = encode(pair, CASES[5])
    wire = frame(packet, [1, 2])
    for ratio in ([0, 0], [1, 0], [2, 1], [65535, 65534]):
        reject(pair, frame(packet, ratio), 26)
    for i in (4, 5, 7, 11, 12, 43, 45, 76, 77, 108):
        bad = bytearray(wire)
        bad[i] ^= 1
        reject(pair, bad, 27 if i < 12 else 31)
    for i in (0, 1, 2, 3):
        short = bytearray(base.payload(wire[12:-4] + wire[-4:][:i]))
        short[6] = 11
        reject(pair, short, 27)
    reject(pair, wire, 26, [BIN, "3"])
    reject([pair[0], pair[1] + b"day\n"], wire, 31)
    return faults


def refused(encode):
    cases = []
    first = list(base.lifecycle())[:11]
    for bad in (
        [[5, "공동0", "z"]],
        [[11, "기금", "m", "예약"], [5, "공동1", "p"]],
        [[8, "공동0", "m", [3, "78"]]],
    ):
        events = first + bad
        pair = [b"", reference(events + [[5, "missing", "z"]])]
        src = b"funds 0\n"
        with temporary(pair) as root:
            proc = base.snapshot(root, src, ref.ORIGIN)
            assert proc.returncode == 1 and not proc.stderr
            value = json.loads(proc.stdout)
            assert (
                value["error"] == "refused" and value["because"].split(": ", 1)[0] == f"line {len(events)}"
            )
            untouched(root, pair)
        report = compare(pair, (src, encode(pair, CASES[5]), proc.stdout), [1, 1], False, 1)
        cases.append([len(events), digest(pair[1]), digest(packed(report))])
    return cases


def proof():
    checks = []
    with ref.Channel(os.environ["ZYME"]) as ch:
        code = ch(19, META["policy"])[1]
        assert code == META["code"]
        graph = ch(12, code)[1]
        assert graph[0] == 4 and graph[1] == graph[4] == [] and graph[5][:2] == [1, 0]
        for n in (1, 2, 3, 49, 50, 51, 200, 201, 202, 701, 702, 4095, 4096):
            for a, b in [
                (0, 1),
                (1, 1),
                (1, 2),
                (2, 3),
                (32767, 65535),
                (65534, 65535),
                (65535, 65535),
                *((x, n) for x in sorted({0, n // 2, n - 1})),
            ]:
                args = [n, a, b]
                value = min(n - 1, n * a // b)
                assert ch(34, code, args, [])[3] == [1, [[0, value]]]
                checks.append([args, value])
        assert ch(34, code, [3, 1, 0], [])[3][0] == -1
    return [len(checks), digest(packed(checks)), digest(packed(graph))]


def large(encode):
    pair = create(reference(groups([40001])))
    source, answer, pages = base.trace(pair, CASES[5])
    packet = encode(pair, CASES[5])
    limit = base.META["limits"]["live"]
    assert len(answer) > limit and len(pages) == 802
    i = answer[:limit].count(b"\n")
    with temporary(pair) as root:
        old = ref.run(root, CMD, packet)
        assert (old.returncode, old.stdout, old.stderr) == (1, b"", packed([-1, 4, i]) + b"\n")
        untouched(root, pair)
    receipts = [compare(pair, (source, packet, answer), r) for r in ([0, 1], [1, 2], [65535, 65535])]
    return [len(answer), len(pages), i, digest(answer), digest(packed(receipts))]


def bench(workload, work):
    shape, expected = work
    row, pair, streams = workload(*shape)
    prior, asks, reply = selection.select_page(row, pair, streams, selection.META["window"])
    assert digest(packed(prior)) == expected
    ratio = [1, 2]
    header, pairs = exchanges(streams, ratio)
    assert header == [row[2], len(streams[2]), row[7], prior[1]]
    auto = frame(streams[1], ratio)
    suffix, answer = request(pair, auto, pairs)
    assert len(pairs) + 1 < prior[2] and len(answer) < len(reply)
    with temporary(pair) as root:
        strict = ref.run(root, CMD, frame(streams[1], ratio, 1) + suffix)
        assert (strict.returncode, strict.stdout, strict.stderr) == (0, answer, b"")
        untouched(root, pair)
    inputs = [frame(streams[1], ratio, 2) + suffix, auto + suffix, streams[1] + asks]
    outputs = [answer, answer, reply]
    receipt = [
        row[4],
        header,
        [row[2], prior[2], len(pairs) + 1],
        list(map(len, [inputs[2], inputs[1], reply, answer])),
        digest(inputs[1]),
        digest(answer),
    ]
    return receipt, pair, inputs, outputs


def measure(receipt, pair, inputs, outputs):
    targets = base.META["targets"]
    origin, prior, ranked = receipt[2]
    r = {
        "adaptive": score(origin, ranked, targets[2]),
        "static": score(1, 1, targets[2]),
        "prior_calls": [prior, ranked],
    }
    assert [[data[6], data[44]] for data in inputs] == SAMPLES
    for key, rounds, peak, goal in [
        ("ns", CLOCK["rounds"], False, targets[0]),
        ("rss", CLOCK["rss"], True, targets[1]),
    ]:
        assert rounds % 3 == 0 and rounds % 2 == 1
        times = [[], [], []]
        for i in range(rounds):
            for j in range(3):
                slot = (i + (j if (i // 3) % 2 == 0 else -j)) % 3
                with temporary(pair) as root, TemporaryDirectory(prefix="zyme-source-") as cache:
                    times[slot].append(
                        sample(root, CMD, inputs[slot], environment(root, cache), outputs[slot], peak)
                    )
                    untouched(root, pair)
        replay, ranked, control = map(median, times)
        r["replay_" + key] = score(replay, ranked, goal)
        r["prior_" + key] = [control, ranked]
        r[key + "_samples"] = times
    return r


def evidence(encode, workload):
    assert META["base"] == ["maturity.json", digest((HERE / "maturity.json").read_bytes())]
    peers = ref.pinned.pins()
    policy = proof()
    cases = scenarios(encode)
    bad = faults(encode)
    denied = refused(encode)
    high = large(encode)
    benches = [bench(workload, w) for w in selection.META["work"]]
    return {
        "peers": peers,
        "spec": digest(SPEC),
        "proof": policy,
        "cases": [len(cases), sum(r[3] for r in cases), digest(packed(cases))],
        "faults": [len(bad), digest(packed(bad))],
        "refused": [len(denied), digest(packed(denied))],
        "large": high,
        "work": [b[0] for b in benches],
    }, benches


def verify(encode, workload):
    if not __debug__:
        raise SystemExit(2)
    settings = ref.pinned.conditions(ref.ORIGIN, BIN, ref.WTN)
    data, benches = evidence(encode, workload)
    expected = json.loads((HERE / "rank.expected.json").read_bytes())
    assert packed(data) == packed(expected), [k for k, v in expected.items() if data.get(k) != v]
    samples = [measure(*bench) for bench in benches]
    assert settings == ref.pinned.conditions(ref.ORIGIN, BIN, ref.WTN)
    fields = ["prior_ns", "prior_rss", "replay_ns", "replay_rss", "adaptive", "static"]
    summary = {
        "sha256": digest(packed(data)),
        "clock": CLOCK,
        "samples": SAMPLES,
        "fields": ["orders", *fields],
        "calls": ["snapshot.more", "live10", "live11"],
        "bytes": ["in10", "in11", "out10", "out11"],
        "cases": data["cases"][:2],
        "faults": data["faults"][0],
        "refused": data["refused"][0],
        "large": data["large"][:3],
        "proof": data["proof"][0],
    }
    scores = [[r[0], *(s[field] for field in fields)] for r, s in zip(data["work"], samples)]
    return summary, scores, [[META["v"], r, s] for r, s in zip(data["work"], samples)]


def attach(records, encode, workload):
    summary, scores, entries = verify(encode, workload)
    rid = base.META["evidence"]["refs"].index("live") + 1
    prior = records[rid - 1]
    summary["rows"] = [rid, len(prior), len(entries)]
    assert all(len(packed(packed(entry).decode())) < 1850 for entry in entries)
    prior.extend(entries)
    records[0][0]["rank"] = summary
    return scores


if __name__ == "__main__":
    from maturity import frame as encode, workload

    report, scores, _ = verify(encode, workload)
    print(packed({**report, "metrics": scores}).decode())
