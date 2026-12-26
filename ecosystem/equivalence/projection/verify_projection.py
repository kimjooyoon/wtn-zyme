from contextlib import contextmanager
from hashlib import sha256
import json
import os
from pathlib import Path
from statistics import median
from struct import pack
import sys
from tempfile import TemporaryDirectory

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / "settlement"))
import trial as ref
from model import packed, digest, reference
from offers import sample, score

DEST = HERE.parent / "target/projection"
BIN = DEST / "release/zyme-projection"
SPEC = (HERE / "protocol.json").read_bytes()
META = json.loads(SPEC)
CASES = json.loads((HERE / "cases.json").read_bytes())


@contextmanager
def temporary(pair):
    with TemporaryDirectory(prefix="zyme-projection-") as tmp:
        root = Path(tmp).resolve()
        for key, data in zip(ref.META["ledger"], pair):
            path = root / key
            path.write_bytes(data)
            path.chmod(0o600)
        yield root


def create(data):
    with temporary([b"", b""]) as root:
        if data:
            result = ref.original(root, data, op="add")
            assert json.loads(result) == {"added": data.count(b"\n")}, result[:160]
        logs = ref.read(root)
        assert logs == [b"", data]
        return logs


def text(queries):
    return b"".join((" ".join([META["ops"][op], *args]) + "\n").encode() for op, *args in queries)


def encode(query):
    op, *args = query
    values = [v.encode() for v in args]
    return pack("<BH", op, len(args)) + b"".join(pack("<H", len(s)) + s for s in values)


def payload(raw):
    return ref.wrap(bytes([147, 3, 8, 198]) + pack(">I", len(raw)) + raw)


def frame(pair, queries, mode=0):
    pins = b"".join(sha256(v).digest() for v in pair)
    return payload(
        sha256(SPEC).digest()
        + bytes([mode])
        + pins
        + pack("<H", len(queries))
        + b"".join(map(encode, queries))
    )


def requests(people, ids):
    return [
        [0],
        [6],
        [4],
        *[[1, actor] for actor in people],
        *[[3, actor] for actor in people],
        *[[2, key] for key in ids],
        *[[5, key] for key in ids],
        *[[op, *ids, *reversed(ids)] for op in [7, 8, 9]],
        [1],
        [2],
        [3],
        [5],
        [6, "x"],
        [7],
        [8],
        [9],
    ]


def original(root, source, exe=ref.ORIGIN):
    return ref.original(root, source, exe, "snapshot")


def equal(want, actual, queries, mode):
    if want == actual:
        return
    for i, (a, b) in enumerate(zip(want.splitlines(), actual.splitlines())):
        if a != b:
            j = next((j for j, (x, y) in enumerate(zip(a, b)) if x != y), min(len(a), len(b)))
            raise AssertionError(
                (mode, i, queries[i][:4], j, a[max(0, j - 30) : j + 128], b[max(0, j - 30) : j + 128])
            )
    raise AssertionError((len(want), len(actual)))


def compare(ident, pair, queries, sparse=True):
    source = text(queries)
    with temporary(pair) as root:
        want = original(root, source)
        assert ref.read(root) == pair and len(want.splitlines()) == len(queries)
    if ref.WTN != ref.ORIGIN:
        with temporary(pair) as root:
            equal(want, original(root, source, ref.WTN), queries, 3)
            assert ref.read(root) == pair
    for mode in (0, 1, 2):
        with temporary(pair) as root:
            proc = ref.run(root, [BIN, "3"], frame(pair, queries, mode))
            assert ref.read(root) == pair and len(list(root.iterdir())) == 2
            if mode == 1 and not sparse:
                assert proc.returncode == 1 and proc.stderr == b"[-1,26,0]\n" and not proc.stdout
                continue
            assert not proc.returncode and not proc.stderr, (mode, proc.returncode, proc.stderr[:128])
            equal(want, proc.stdout, queries, mode)
    responses = list(map(json.loads, want.splitlines()))
    bad = sum(isinstance(v, dict) and "error" in v for v in responses)
    assert all(v["adds_up"] for v in responses if isinstance(v, dict) and "adds_up" in v)
    row = [
        ident,
        1 if sparse else 2,
        pair[1].count(b"\n"),
        len(queries),
        len(queries) - bad,
        bad,
        len(pair[1]),
        digest(pair[1]),
        digest(source),
        digest(want),
    ]
    return row, responses, (source, frame(pair, queries), want)


def jobs(n):
    makers = ["m", "n", "k"]
    seed = [[1, "p", 750000000], [0, "p", 2451001]]
    for i, maker in enumerate(makers):
        seed.extend([[1, maker, 200000000], [0, maker, 791 * i + 40]])
    yield from seed
    for i in range(n):
        key = f"ord.{i:08}"
        maker = makers[i % 3]
        amount = 2 + (i * 17) % 199
        yield [4, key, "p", amount, *([maker] if i % 7 == 0 else [])]
        if i % 13 == 0:
            yield [5, key, "p"]
        else:
            yield [6, key, maker, *([[3, "efbfa10102"]] if i % 17 == 0 else [])]
            if i % 29 != 0:
                yield [14, key, "p"]
        if i % 16 == 0:
            yield [2, "p", maker, amount, f"bonus{i:08}"]
        if i % 100 == 0:
            yield [3, maker, 9, f"out.{i:08}"]
        if i % 512 == 511:
            yield [17]
    for _ in range(7):
        yield [17]


def workload(n):
    data = reference(jobs(n))
    pair = create(data)
    keys = [f"ord.{i:08}" for i in [0, 1, 2, 12, 13, 17, 29, 32, n // 2, n - 2, n - 1]]
    keys.extend(["bonus00000000", "out.00000000", "missing"])
    queries = requests(["p", "m", "n", "k"], keys)
    row, replies, streams = compare(n, pair, queries)
    assert replies[1]["counts"]["paid"] == n - (n + 12) // 13
    assert replies[1]["counts"]["cancelled"] == (n + 12) // 13
    assert replies[7]["paid_jobs"] == replies[1]["counts"]["paid"]
    return row, pair, streams


def measure(row, pair, streams):
    source, wire, answer = streams
    report = {
        "n": row[0],
        "events": row[2],
        "steps": row[3],
        "bytes": list(map(len, [source, wire, answer, pair[1]])),
        "requests": score(1, 1, 100),
    }
    for key, count, peak in [("ns", "rounds", False), ("rss", "rss", True)]:
        samples = [[], []]
        for i in range(META["clock"][count]):
            for side in [i % 2, 1 - i % 2]:
                with temporary(pair) as root:
                    command, raw = (
                        ([ref.ORIGIN, root, "snapshot", "-"], source) if side == 0 else ([BIN, "3"], wire)
                    )
                    samples[side].append(sample(root, command, raw, ref.environment(root), answer, peak))
                    assert ref.read(root) == pair
        report[key] = score(*map(median, samples), 1000)
        report[key + "_samples"] = samples
    return report


def histories():
    logs = []
    responses = []
    prefixes = []
    histories = [
        *CASES,
        [
            ref.STEPS,
            ["p", "n", "m", "j"],
            ["기록", "open", "sus", "goal", "ok", "wrong", "missing", "hash"],
        ],
    ]
    for i, (events, people, ids) in enumerate(histories):
        pair = create(reference(events))
        questions = requests(people, ids)
        row, values, _ = compare(i, pair, questions, i < 3)
        logs.append(row)
        responses.extend([[i, j, q[0], r] for j, (q, r) in enumerate(zip(questions, values))])
        if i >= len(CASES):
            continue
        raw = b""
        for j, line in enumerate(pair[1].splitlines(keepends=True), 1):
            raw += line
            short, _, _ = compare(i, [pair[0], raw], questions, i < 3 or j < len(events))
            prefixes.append([i, j, short[1], short[7], short[9]])
    return logs, responses, prefixes


def paged():
    offers = [[4, f"item{n:04}", "p", 2 + n * 31 % 100, "m"] for n in reversed(range(137))]
    pair = create(reference([[1, "p", 1000000], [1, "m", 1000000], *offers]))
    questions = [[4], [1, "p"], [1, "m"]]
    seen = [[], [], []]
    summary = []
    for page in range(3):
        row, replies, _ = compare(10 + page, pair, questions)
        summary.append(row)
        questions = []
        for i, reply in enumerate(replies):
            entries = reply if type(reply) == list else reply["held"]
            if page < 2:
                assert len(entries) == 51
                cmd, *args = entries[-1]["more"].split()
                questions.append([META["ops"].index(cmd), *args])
                entries = entries[:-1]
            seen[i] += [record["claim"] for record in entries]
    assert not questions
    assert seen[0] == [record[1] for record in sorted(offers, key=lambda r: (-r[3], r[1]))]
    assert seen[1] == seen[2] == sorted(set(seen[0])) and len(seen[1]) == 137
    return pair, summary


def boundaries():
    records = []
    question = [
        [0],
        [6],
        [1, "가"],
        [1, "m"],
        [2, "한글"],
        [3, "가"],
        [5, "한글"],
        [9, "한글", "다음", "a"],
    ]
    for offset in [-2, -1, 0, 1, 2]:
        prefix = reference([[1, "가", 1000000], [1, "m", 999999]])
        sample = reference([[0, "m", 1]])
        target = 65536 + offset - len(prefix) - len("offer ".encode())
        count, extra = divmod(target, len(sample))
        raw = prefix + sample * (count - 1) + reference([[0, "m", 10**extra]])
        assert len(raw) + 6 == 65536 + offset
        candidate = raw + reference(
            [[4, "한글", "가", 41], [6, "한글", "m", [3, "0a00" + "ff" * 4094]], [14, "한글", "가"]]
        )
        pair = create(candidate)
        row, answers, _ = compare(20 + offset, pair, question)
        assert len(answers[6]) == 8192
        records.append(row)
    n = 1025
    events = [[1, "p", 1000000], [1, "m", 2000000], [0, "p", 13], [0, "m", 44]]
    for i in reversed(range(n)):
        events.extend([[4, f"t{i}", "p", i % 100 + 2], [6, f"t{i}", "m"]])
    end = create(reference([*events, *([[17]] * 7)]))
    for pair in [[end[0], end[1][:-4]], end]:
        q = requests(["m", "p"], ["t0", "t15", "t1024"])
        row, r, _ = compare(30 + len(records), pair, q)
        assert r[1]["counts"] == {("paid" if pair == end else "open"): n}
        records.append(row)
    return records


def invalid(pair):
    wire = frame(pair, [[0], [1, "p"], [2, "x"], [9, "x", "y", "z"]])
    faults = []

    def reject(root, packet, code=None, args=("3",)):
        before = ref.read(root)
        proc = ref.run(root, [BIN, *args], packet)
        assert not proc.stdout and ref.read(root) == before
        if code == 12:
            assert proc.returncode == 12 and not proc.stderr
            faults.append([list(args), 12])
            return
        assert proc.returncode == 1, (len(packet), proc.returncode, proc.stderr[:100])
        tag, why, at = json.loads(proc.stderr)
        assert tag == -1 and (code is None or why == code), (why, code)
        faults.append([digest(packet), why, at])

    with temporary(pair) as root:
        for end in range(len(wire)):
            reject(root, wire[:end])
        for end in range(97, len(wire) - 12):
            reject(root, payload(wire[12 : 12 + end]))
        for i in [4, 5, 6, 7, 8, 11, 12, 43, 45, 76, 77, 108, 109, 110, 112]:
            packet = bytearray(wire)
            packet[i] ^= 1
            reject(root, bytes(packet))
        changed = bytearray(wire)
        changed[111] ^= 1
        assert changed == frame(pair, [[1], [1, "p"], [2, "x"], [9, "x", "y", "z"]])
        result = ref.run(root, [BIN, "3"], changed)
        assert not result.returncode and not result.stderr
        assert result.stdout == original(root, b"balance\nbalance p\nclaim x\nphase_runs x y z\n")
        assert ref.read(root) == pair
        for packet in [
            wire + b"\0",
            wire * 2,
            payload(wire[12:] + b"0"),
            pack("<I", 1 << 24),
            ref.wrap(wire[4:] + b"\0"),
        ]:
            reject(root, packet)
        for mode in [3, 52, 255]:
            reject(root, frame(pair, [[0]], mode), 26)
        for q in [[], [[2, "a", "b"]], [[1, "a", "b", "c"]], [[0]] * 4097, [[9, *(["x"] * 32770)]]]:
            reject(root, frame(pair, q), 4)
        for op in [10, 12, 38, 51, 52, 255]:
            reject(root, frame(pair, [[op]]), 26)
        for item in ["", "x\nadd day", "x y", "a\0", "x#", "가" * 167, "a" * 501]:
            reject(root, frame(pair, [[0], [2, item]]), 27)
        reject(root, wire[:-1] + b"\xff", 27)
        for args in [(), ("0",), ("3", "1"), ("52", "3")]:
            reject(root, wire, 12, args)
        assert len(list(root.iterdir())) == 2
    with ref.temporary(pair) as root:
        reject(root, wire, 18)
    for data in [[b"\n", pair[1]], [pair[0], pair[1] + b"day\n"]]:
        with temporary(data) as root:
            reject(root, wire, 31)
    split = [b"", b"deposit p 17"]
    with temporary(split) as root:
        reject(root, frame(split, [[0]]), 31)
    for seq in [
        [[1, "p", 5], [2, "p", "m", 6, "x"]],
        [[0, "p", 2], [3, "p", 1, "w"]],
        [[1, "p", 50], [4, "refund", "p", 23], [5, "refund", "m"]],
        [[1, "p", 50], [1, "m", 9], [4, "low", "p", 5], [6, "low", "m"]],
        [[1, "p", 50], [2, "p", "p", 5, "self"]],
        [[1, "p", 50], [2, "p", "m", 5, "id2"], [2, "p", "m", 5, "id1"], [2, "p", "m", 6, "id2"]],
        [[1, "p", 50], [4, "id3", "p", 20], [5, "id3", "p"], [3, "p", 3, "id3"]],
    ]:
        raw = reference(seq)
        rejected = [b"", raw]
        with temporary(rejected) as root:
            reject(root, frame(rejected, [[0]], 1), 26)
        with temporary([b"", b""]) as root:
            outcome = ref.run(root, [ref.ORIGIN, root, "add", "-"], raw)
            assert outcome.returncode == 1 and "error" in json.loads(outcome.stdout)
            assert ref.read(root) == [b"", b""]
    with temporary(pair) as root, temporary(pair) as outside:
        name = root / "market.deals"
        name.chmod(0o640)
        reject(root, wire, 18)
        name.unlink()
        name.symlink_to(outside / "market.deals")
        reject(root, wire, 18)
        name.unlink()
        os.link(outside / "market.deals", name)
        reject(root, wire, 18)
        assert ref.read(outside) == pair
    return faults


def pagination(pair):
    import subprocess

    payload_hex = "ed959c0a" + "61" * 4091 + "0a"
    data = pair[1] + reference([[6, "item0000", "m", [3, payload_hex]], [14, "item0000", "p"]])
    pair = create(data)
    ids = ["item0000", "item0001", "missing"] * 4096
    queries = [[1, "p"], [4], [0], [5, "item0000"], [2, "item0001"], [8, *ids], [3, "p"], [9, *ids]]
    _, values, (_, wire, raw) = compare(40, pair, queries)
    answers = raw.splitlines(keepends=True)
    expected = []
    for i, value in enumerate(values):
        if i == 0:
            expected.append([{k: v for k, v in value.items() if k != "held"}, *value["held"]])
        elif i == 1:
            expected.append(value)
        elif i in (3, 5, 7):
            expected.append(
                [[j // 1024, answers[i][j : j + 1024].hex()] for j in range(0, len(answers[i]), 1024)]
            )
        else:
            expected.append([value])
    assert len(expected[0]) == 52 and len(expected[1]) == 51 and values[3].endswith("\n")
    trace = []
    with temporary(pair) as root, subprocess.Popen(
        [BIN, "3", "52"],
        cwd=root,
        env=ref.environment(root),
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
    ) as proc:

        def ask(q):
            proc.stdin.write(packed([52, q]) + b"\n")
            proc.stdin.flush()
            op, answer = json.loads(proc.stdout.readline())
            assert op == 52
            trace.append([q, answer])
            return answer

        proc.stdin.write(wire)
        proc.stdin.flush()
        try:
            assert ask({"get": 2, "take": 1, "from": 23, "tokens": 1024})["data"] == expected[1][23:24]
            assert ask({"get": 4, "take": 0})["n"] == len(expected[3])
            assert ask({"get": 4, "take": 1, "tokens": 192})["next"]["from"] == 0
            assert ask({"get": 1, "from": 53})["fault"] == 25
            assert ask({"get": 9})["fault"] == 36
            assert ask({"call": 3})["fault"] == 27
            assert ask({"remaining": 575, "reserve": 512})["need"] == 112
            assert ask({"remaining": 512}) is None
            for j, items in enumerate(expected, 1):
                q = {"get": j, "from": 0}
                rows = []
                while q:
                    page = ask({**q, "remaining": 8192, "reserve": 512, "take": 11, "tokens": 4096})
                    cost = len(packed(packed({**page, "left": 8192}).decode())) + 5
                    assert 8192 - page["left"] == cost <= 4096
                    assert page["ref"] == j and page["n"] == len(items) and 1 <= len(page["data"]) <= 11
                    rows += page["data"]
                    q = page.get("next")
                    if q:
                        assert q == {"get": j, "from": len(rows)}
                assert rows == items
                if j in (4, 6, 8):
                    assert b"".join(bytes.fromhex(s) for _, s in rows) == answers[j - 1]
        finally:
            proc.stdin.close()
            assert proc.wait(timeout=15) == 0 and not proc.stderr.read() and not proc.stdout.read()
        assert ref.read(root) == pair
    return [len(trace), sum(map(len, expected)), digest(packed(trace))]


def evidence():
    import projection_proof

    peers = ref.pinned.pins()
    with ref.Channel(os.environ["ZYME"]) as channel:
        proof = projection_proof.verify(channel, META)
        phase = json.loads((HERE.parent / "phase_stream.json").read_bytes())
        assert channel(19, phase["job"])[1] == phase["code"]
    cases, responses, prefixes = histories()
    source, pages = paged()
    bounds = boundaries()
    live = pagination(source)
    faults = invalid(create(reference(CASES[1][0])))
    benches = [workload(n) for n in META["work"]]
    records = cases + pages + bounds
    assert {r[1] for r in records} == {1, 2}
    return (
        {
            "peers": peers,
            "spec": digest(SPEC),
            "phase": digest(packed(phase)),
            "events": digest(packed(CASES)),
            "proof": proof,
            "cases": records,
            "answers": digest(packed(responses)),
            "prefixes": [len(prefixes), digest(packed(prefixes))],
            "faults": [len(faults), digest(packed(faults))],
            "live": live,
            "work": [b[0] for b in benches],
        },
        responses,
        prefixes,
        faults,
        benches,
    )


def verify():
    settings = ref.pinned.conditions(ref.ORIGIN, BIN, ref.WTN)
    result, responses, prefixes, faults, benches = evidence()
    expected = json.loads((HERE / "expected.json").read_bytes())
    assert result == expected, [k for k, v in result.items() if expected.get(k) != v]
    reports = [measure(*bench) for bench in benches]
    cases = result["cases"]
    counts = [sum(r[i] for r in cases) for i in (3, 4, 5)]
    assert counts[0] == sum(counts[1:])
    summary = {
        "cases": len(cases),
        "sparse": sum(r[1] == 1 for r in cases),
        "queries": counts[0],
        "ok": counts[1],
        "refused": counts[2],
        "prefixes": len(prefixes),
        "faults": len(faults),
        "proof": result["proof"][0],
        "live": result["live"][:2],
        "sha256": digest(packed(result)),
    }
    records = [
        [summary],
        cases,
        responses,
        reports,
        [result["proof"], result["live"]],
        faults,
        prefixes,
        [result["peers"], settings, *result["work"]],
    ]
    serialized = packed(records) + b"\n"
    assert len(serialized) <= 262144
    with TemporaryDirectory(dir=DEST) as folder:
        path = Path(folder) / "result"
        path.write_bytes(serialized)
        path.replace(DEST / f"{BIN.name}-evidence.json")
    original_bin = ref.order.BIN
    try:
        ref.order.BIN = BIN
        pages = ref.order.check_archive(records)
    finally:
        ref.order.BIN = original_bin
    return {
        **summary,
        "refs": list(map(len, records)),
        "pages": pages,
        "metrics": [[r["n"], r["events"], r["ns"], r["rss"], r["requests"]] for r in reports],
    }


if __name__ == "__main__":
    print(packed(verify()).decode())
