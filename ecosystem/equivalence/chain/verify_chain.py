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
from model import digest, packed, reference
from offers import sample, score
import chain_proof

SPEC = (HERE / "protocol.json").read_bytes()
META = json.loads(SPEC)
CASES = json.loads((HERE / "cases.json").read_bytes())
DEST = HERE.parent / "target/chain"
BIN = DEST / "release/zyme-chain"
ref.ORDER = DEST / "release/zyme-order"
MAX = 2**64 - 1


@contextmanager
def temporary(pair):
    with TemporaryDirectory(prefix="zyme-settle-chain-") as tmp:
        root = Path(tmp).resolve()
        for name, data in zip(ref.META["ledger"], pair):
            path = root / name
            path.write_bytes(data)
            path.chmod(0o600)
        yield root


def seedset():
    return [
        ref.origin(
            [
                [1, "p", 500],
                [1, "m", 120],
                [0, "p", 17],
                [1, "alice", 1000],
                [2, "p", "m", 11, "base"],
                [4, "work", "p", 27, "m"],
                [6, "work", "m"],
            ]
        ),
        ref.origin(ref.STEPS),
        ref.purchase(),
        ref.origin([[1, "가", 100], [0, "가", 21], [1, "나", 100]]),
    ]


def name(word):
    raw = word.encode()
    return pack("<H", len(raw)) + raw


def command(who, item, kept):
    conditional, _, op, *args = item
    if op == 0:
        text = " ".join(["settled", *args]).encode()
    elif op in (1, 2):
        receipt = args[0] if op == 1 else kept[args[0]]
        text = b"handover " + packed(receipt if type(receipt) == str else "")
    elif op >= 32:
        text = " ".join([["balance", "claim", "usage", "audit"][op - 32], *args]).encode()
    else:
        if op == 16:
            amount, key, to = args
            change = [2, who, to, amount, key]
        elif op == 17:
            amount, key = args
            change = [3, who, amount, key]
        elif op in (18, 19):
            amount, key, *to = args
            change = [4, key, who, amount, *to]
        else:
            change = [{20: 5, 21: 14}[op], args[0], who]
        text = b"add " + reference([change]).rstrip(b"\n")
    return (b"then " if conditional else b"") + text + b"\n"


def payload(data):
    return ref.wrap(bytes([147, 3, 7, 198]) + pack(">I", len(data)) + data)


def frame(pair, who, steps):
    bank = []
    ids = {}
    slots = []
    for i, (cond, status, op, *args) in enumerate(steps):
        if op < 3:
            if op == 2:
                args = [ids[args[0]]]
            ids[i] = len(bank)
            bank.append([cond, status, op, *args])
            slots.append(b"\0")
        else:
            body = bytes([op + 128 * cond])
            if 16 <= op < 20:
                body += pack("<Q", args.pop(0))
            slots.append(body + b"".join(map(name, args)))
    raw = ref.frame(pair, bank)[4:]
    return payload(
        sha256(SPEC).digest() + name(who) + ref.wrap(raw) + pack("<I", len(steps)) + b"".join(slots)
    )


def permit(who, steps):
    writes = [step for step in steps if 16 <= step[2] <= 21]
    mask = sum(1 << (op - 16) for op in {step[2] for step in writes})
    amount = sum(step[3] for step in writes if step[2] < 20)
    return [mask, len(writes), amount, *who.encode()]


def argv(auth, mode=0):
    return [BIN, "3", str(mode), *map(str, auth)]


def candidate(root, auth, packet):
    result = ref.run(root, argv(auth), packet)
    assert result.returncode == 0 and not result.stderr, (
        result.returncode,
        result.stderr[:120],
        result.stdout[-100:],
    )
    return result.stdout


def oracle(pair, who, steps):
    parts = []
    outputs = []
    commands = []
    kept = []
    with temporary(pair) as root:

        def flush():
            index = len(kept)
            if index == len(commands):
                return
            messages = commands[index:]
            if index and "error" not in (kept[-1] if type(kept[-1]) == dict else {}):
                messages[0] = messages[0].removeprefix(b"then ")
            chunk = b"".join(messages)
            reply = ref.original(root, chunk)
            assert len(reply.splitlines()) == len(messages)
            parts.append(chunk)
            outputs.append(reply)
            kept.extend(map(json.loads, reply.splitlines()))

        for step in steps:
            if step[2] == 2 and step[3] >= len(kept):
                flush()
            commands.append(command(who, step, kept))
        flush()
        final = ref.read(root)
    return commands, b"".join(outputs), kept, final, parts


def status(result):
    if isinstance(result, dict) and "error" in result:
        return 2 if result["error"] == "previous_call_failed" else 0
    return 1


def equal(left, right):
    if left != right:
        mismatch = next(
            (i for i, (a, b) in enumerate(zip(left, right)) if a != b), min(len(left), len(right))
        )
        raise AssertionError(
            (
                mismatch,
                left[max(0, mismatch - 20) : mismatch + 120],
                right[max(0, mismatch - 20) : mismatch + 120],
            )
        )


def compare(pair, who, steps, full=True):
    commands, answer, replies, after, parts = oracle(pair, who, steps)
    auth = permit(who, steps)
    packet = frame(pair, who, steps)
    text = b"".join(commands)
    status_codes = [status(r) for r in replies]
    assert len(replies) == len(steps)
    expected = list(pair)
    traces = []
    count = 0
    lines = answer.splitlines(keepends=True)
    for i, (step, s, cmd) in enumerate(zip(steps, status_codes, commands)):
        assert step[1] == s, (i, step, replies[i])
        if s == 1 and 16 <= step[2] <= 21:
            assert replies[i] == {"added": 1}
            expected[1] += cmd.removeprefix(b"then ").removeprefix(b"add ")
            count += 1
        if full:
            prefix = steps[: i + 1]
            wanted = b"".join(lines[: i + 1])
            with temporary(pair) as w, temporary(pair) as z:
                equal(ref.original(w, b"".join(commands[: i + 1])), wanted)
                equal(candidate(z, auth, frame(pair, who, prefix)), wanted)
                assert ref.read(w) == ref.read(z) == expected, (i, step)
            traces.append([i, s, len(expected[1]), digest(expected[1]), digest(wanted)])
    assert after == expected
    with temporary(pair) as w, temporary(pair) as z:
        equal(ref.original(w, text), answer)
        equal(candidate(z, auth, packet), answer)
        assert ref.read(w) == ref.read(z) == after
        snap = b"audit\nphase_totals\nbalance " + who.encode() + b"\nusage " + who.encode() + b"\n"
        equal(ref.original(w, snap, op="snapshot"), ref.original(z, snap, op="snapshot"))
        assert ref.read(w) == ref.read(z) == after
    if ref.WTN != ref.ORIGIN:
        with temporary(pair) as other:
            equal(ref.original(other, text, ref.WTN), answer)
            assert ref.read(other) == after
    row = [
        len(steps),
        *[status_codes.count(s) for s in [1, 0, 2]],
        count,
        len(after[1]),
        digest(after[1]),
        digest(answer),
        digest(packed(traces)),
    ]
    return row, replies, (text, packet, answer, after, auth, parts)


def branches(pair):
    who = "p"
    first = [1, 1, 16, 13, "first", "m"]
    second = [1, 1, 16, 22, "second", "m"]

    def future(steps):
        with temporary(pair) as root:
            script = b"".join(command(who, step, []) for step in steps)
            assert ref.original(root, script) == b'{"added":1}\n' * len(steps)
            after = ref.read(root)
        return after, ref.one(after, b"settled")

    one, kept = future([[0, *first[1:]]])
    two, later = future([[0, *first[1:]], second])
    _, other = future([[0, 1, 16, 14, "first", "m"]])
    split = kept.replace(f"bytes={len(one[1])}", f"bytes={len(one[1])-1}")
    shorter = later.replace(f"bytes={len(two[1])}", f"bytes={len(one[1])+1}")
    return [
        [0, 1, 0],
        [0, 0, 1, kept],
        [1, 2, 16, 8, "unseen", "m"],
        [0, *first[1:]],
        [1, 1, 1, kept],
        [1, 1, 2, 0],
        [0, 0, 1, split],
        [0, 0, 1, later],
        [0, 0, 1, other],
        [1, 2, 17, 2, "unsafe"],
        [0, 1, 0],
        second,
        [1, 1, 1, later],
        [1, 1, 2, 10],
        [1, 1, 1, kept],
        [0, 0, 1, shorter],
        [0, 0, 1, other],
        [1, 2, 18, 12, "fork"],
        [0, 1, 0],
        [1, 1, 2, 0],
        [1, 1, 2, 18],
        [1, 1, 35],
    ]


def workload(n, k):
    payments = [[2, "p", "m", 2 + (i * 23) % 971, f"s{i:05}"] for i in range(n)]
    pair = ref.origin([[1, "p", 100000000], *payments])
    steps = [[0, 1, 0, payments[-1][-1]]]
    for i in range(k):
        key = f"link{i:04}"
        prior = len(steps) - 1
        steps.extend([[1, 1, 16, 2 + (i * 19) % 91, key, "m"], [1, 1, 2, prior], [1, 1, 0, key]])
    row, results, data = compare(pair, "p", steps, False)
    text, wire, answer, after, _, parts = data
    assert len(parts) == k + 1 and len({*parts}) == k + 1
    assert row[3:5] == [0, k] and row[1] == len(steps) == 3 * k + 1
    for i, packet in enumerate(parts[1:]):
        receipt = results[3 * i]
        first = packet.splitlines()[0]
        assert first == b"handover " + packed(receipt)
        assert results[3 * i + 1] == {"added": 1} and results[3 * i + 2] == {"ok": True}
    lengths = [int(r.splitlines()[0].split("bytes=")[1]) for r in results[::3]]
    assert lengths == sorted(set(lengths)) and [lengths[0], lengths[-1]] == [len(pair[1]), len(after[1])]
    sizes = [len(x) for x in [text, wire, answer, pair[1], after[1]]]
    calls = score(len(parts), 1, 100)
    summary = [n, k, len(steps), sizes, digest(text), digest(answer), digest(after[1]), calls]
    return summary, pair, data


def measure(summary, pair, data):
    text, wire, answer, after, auth, parts = data
    metrics = {
        "n": summary[0],
        "k": summary[1],
        "bytes": summary[3],
        "adaptive": summary[-1],
        "static": score(1, 1, 100),
        "adaptive_bytes": [sum(map(len, parts)), len(wire)],
    }
    for key, count, peak in [("ns", "rounds", False), ("rss", "rss", True)]:
        samples = [[], []]
        for i in range(META["clock"][count]):
            for side in (i % 2, 1 - i % 2):
                with temporary(pair) as root:
                    cmd, source = (
                        ([ref.ORIGIN, root, "batch", "-"], text) if side == 0 else (argv(auth), wire)
                    )
                    samples[side].append(sample(root, cmd, source, ref.environment(root), answer, peak))
                    assert ref.read(root) == after
        metrics[key] = score(*map(median, samples), 1000)
        metrics[key + "_samples"] = samples
    return metrics


def failures(pair):
    who = "p"
    steps = [[0, 1, 0, "base"], [1, 1, 16, 7, "x", "m"], [1, 1, 0, "x"], [1, 1, 2, 2], [1, 1, 17, 20, "z"]]
    auth = permit(who, steps)
    msg = frame(pair, who, steps)
    raw = msg[12:]
    findings = []

    def reject(root, data, grant=auth, code=None):
        prior = ref.read(root)
        result = ref.run(root, argv(grant), data)
        assert result.returncode == 1 and not result.stdout, (
            len(data),
            result.stderr[:160],
            result.stdout[:120],
        )
        kind, n, at = json.loads(result.stderr)
        assert kind == -1 and (code is None or n == code), (code, n, at)
        assert ref.read(root) == prior
        findings.append([digest(data), grant, n, at])

    with temporary(pair) as root:
        for i in range(len(msg)):
            reject(root, msg[:i])
        for i in range(len(raw) - 50, len(raw)):
            reject(root, payload(raw[:i]))
        for offset in [4, 5, 6, 7, 8, 11, 12, 43, 44, 45, 47, 50, 51, 54, 58, 59, 90, 91, 122, 123, 154]:
            altered = bytearray(msg)
            altered[offset] ^= 1
            reject(root, bytes(altered))
        for bad in [
            msg + b"\0",
            msg * 2,
            payload(raw + b"\0"),
            pack("<I", 1 << 24),
            ref.wrap(msg[4:] + b"\0"),
        ]:
            reject(root, bad)
        for op in [3, 7, 15, 22, 23, 24, 31, 36, 37, 63, 127]:
            reject(root, frame(pair, who, [*steps, [0, 0, op]]), code=26)
        for idx, val in [(0, 0), (0, 1), (0, 2), (1, 1), (2, 26), (3, ord("m"))]:
            grant = auth.copy()
            grant[idx] = val
            reject(root, msg, grant, 18)
        for value in ["#", "x y", "x\nadd day", "", "a" * 501, "x\0", "x\r", "\t", "가*"]:
            reject(root, frame(pair, who, [*steps, [0, 0, 20, value]]), [63, 3, 27, 112], 27)
        for key in ["sha256-", "check-" + ("a" * 64)]:
            reject(root, frame(pair, who, [*steps, [0, 0, 19, 2, "key", key]]), [63, 3, 29, 112], 26)
        reject(root, frame(pair, who, [*steps, [0, 0, 2, 3]]), code=23)
        ahead = frame(pair, who, [*steps, [1, 0, 2, 0]])
        offset = 12 + 32 + len(name(who))
        prefix = offset + 4 + int.from_bytes(ahead[offset : offset + 4], "little")
        assert ahead[prefix - 5 : prefix] == b"\x82" + pack("<I", 0)
        for j in [3, 5, 2**32 - 1]:
            reject(root, ahead[: prefix - 4] + pack("<I", j) + ahead[prefix:], code=23)
        reject(root, frame(pair, who, [*steps, [0, 0, 16, MAX, "huge", "m"]]), [63, 3, MAX, 112], 18)
        reject(root, frame(pair, who, [*steps, [0, 0, 0, *(["x"] * 2049)]]), code=4)
        reject(root, frame(pair, who, [*steps, [0, 0, 1, "x" * 1025]]), code=4)
        reject(root, frame(pair, who, [*steps, *([[0, 0, 35]] * 4092)]), code=4)
        reject(root, frame(pair, who, [*steps, *([[0, 1, 32, who]] * 256)]), code=4)
        reject(
            root,
            frame(pair, who, [[0, 0, 0, "missing"], [1, 2, 16, 8, "blocked", "m"]]),
            [1, 1, 7, 112],
            18,
        )
        for args in [
            [],
            ["0"],
            ["3"],
            ["3", "1"],
            ["3", "0", "64", "2", "27", "112"],
            ["3", "0", "3", "2", "27", "255"],
            ["3", "0", "3", "2", "27", "35"],
        ]:
            proc = ref.run(root, [BIN, *args], msg)
            assert proc.returncode == 12 and not proc.stdout and not proc.stderr and ref.read(root) == pair
            findings.append([args, 12])
        assert sorted(p.name for p in root.iterdir()) == sorted(ref.META["ledger"])
        reply = candidate(root, auth, msg)
        assert len(reply.splitlines()) == 5 and all(
            status(r) == 1 for r in map(json.loads, reply.splitlines())
        )
        assert ref.read(root) == [pair[0], pair[1] + b"pay p m 7 x\nwithdraw p 20 z\n"]
        reject(root, msg, code=31)
    with ref.temporary(pair) as root:
        reject(root, msg, code=18)
    for data in [[b"\n", pair[1]], [pair[0], pair[1].replace(b"500", b"501")]]:
        with temporary(data) as root:
            reject(root, msg, code=31)
    with temporary(pair) as root:
        path = root / "market.deals"
        path.chmod(0o644)
        reject(root, msg, code=18)
    with temporary(pair) as root, temporary(pair) as neighbor:
        path = root / "market.deals"
        path.unlink()
        path.symlink_to(neighbor / "market.deals")
        reject(root, msg, code=18)
        path.unlink()
        os.link(neighbor / "market.deals", path)
        reject(root, msg, code=18)
        assert ref.read(neighbor) == pair
    return findings


def concurrent(pair):
    import subprocess

    left = [[0, 1, 0, "base"], [1, 1, 16, 3, "first", "m"], [1, 1, 2, 0]]
    right = [[0, 1, 0, "base"], [1, 1, 17, 8, "second"], [1, 1, 2, 0]]
    steps = [left, right]
    packets = [frame(pair, "p", s) for s in steps]
    outputs = [oracle(pair, "p", s) for s in steps]
    total = 8
    for i in range(total):
        with temporary(pair) as root, TemporaryDirectory() as tmp:
            pool = []
            try:
                for j in range(2):
                    source = Path(tmp) / str(j)
                    source.write_bytes(packets[(i + j) % 2])
                    with source.open("rb") as f:
                        pool.append(
                            subprocess.Popen(
                                argv(permit("p", steps[(i + j) % 2])),
                                cwd=root,
                                env=ref.environment(root),
                                stdin=f,
                                stdout=subprocess.PIPE,
                                stderr=subprocess.PIPE,
                            )
                        )
                result = [p.communicate(timeout=20) for p in pool]
                assert sorted(p.returncode for p in pool) == [0, 1]
                for j, proc in enumerate(pool):
                    success = proc.returncode == 0
                    observed, error = result[j]
                    _, wanted, _, after, _ = outputs[(i + j) % 2]
                    if success:
                        assert not error and observed == wanted and ref.read(root) == after
                    else:
                        assert json.loads(error) in ([-1, 31, 0], [-1, 31, 1]) and observed in (
                            b"",
                            wanted.splitlines(keepends=True)[0],
                        )
            finally:
                for proc in pool:
                    if proc.poll() is None:
                        proc.kill()
                        proc.wait()
    return [total, *[digest(data[3][1]) for data in outputs]]


def live(pair):
    import subprocess

    steps = [
        [0, 1, 0],
        [1, 1, 16, 28, "stage", "m"],
        [1, 1, 2, 0],
        [1, 1, 0],
        [1, 1, 0, "stage", "stage"],
        [1, 0, 2, 4],
        [1, 2, 17, 8, "blocked"],
        [0, 1, 35],
    ]
    _, replies, data = compare(pair, "p", steps, False)
    _, packet, _, after, auth, _ = data
    rows = []
    for value in replies:
        if type(value) == str:
            rows.append(value.splitlines())
        elif "found" in value:
            rows.append([{"error": value["error"]}, *value["found"]])
        else:
            rows.append([value])
    assert len(rows[0]) == 257 and len(rows[3]) == 258
    queries = []
    with temporary(pair) as root, subprocess.Popen(
        argv(auth, 52),
        cwd=root,
        env=ref.environment(root),
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
    ) as proc:

        def query(options):
            proc.stdin.write(packed([52, options]) + b"\n")
            proc.stdin.flush()
            tag, answer = json.loads(proc.stdout.readline())
            assert tag == 52
            queries.append([options, answer])
            return answer

        proc.stdin.write(packet)
        proc.stdin.flush()
        try:
            assert query({"get": 3, "take": 1})["data"] == [{"ok": True}]
            assert ref.read(root) == after
            assert query({"get": 4, "from": 257, "take": 1, "tokens": 1024})["data"] == rows[3][-1:]
            assert query({"get": 1, "from": 0, "tokens": 112})["next"]["from"] == 0
            assert query({"get": 4, "take": 0})["n"] == len(rows[3])
            for j, expected in enumerate(rows, 1):
                pos = {"get": j, "from": 0}
                answers = []
                while pos:
                    part = query({**pos, "remaining": 4096, "tokens": 2048, "reserve": 256, "take": 12})
                    cost = len(packed(packed({**part, "left": 4096}).decode())) + 5
                    assert part["ref"] == j and part["n"] == len(expected)
                    assert part["left"] == 4096 - cost and cost <= 2048 and 1 <= len(part["data"]) <= 12
                    answers += part["data"]
                    pos = part.get("next")
                    if pos:
                        assert pos == {"get": j, "from": len(answers)}
                assert answers == expected
            assert query({"get": 1, "from": 258})["fault"] == 25
            assert query({"get": 9})["fault"] == 36
            assert query({"get": 1, "take": 65})["fault"] == 27
            assert query({"call": 3})["fault"] == 27
            assert query({"get": 3, "remaining": 585, "reserve": 512})["need"] == 112
            assert query({"get": 3, "remaining": 512}) is None
        finally:
            proc.stdin.close()
            assert proc.wait(timeout=15) == 0 and not proc.stderr.read() and not proc.stdout.read()
        assert ref.read(root) == after
    return [len(queries), sum(map(len, rows)), digest(packed(queries))]


def large_balance():
    pair = ref.origin(
        [
            [1, "p", 5000],
            [1, "m", 200],
            [2, "p", "m", 23, "base"],
            *[[4, "task-" + str(i) + "-" + "a" * 100, "p", 7, "m"] for i in range(56)],
        ]
    )
    steps = [[0, 1, 0, "base"], [1, 1, 16, 17, "new", "m"], [1, 1, 32, "p"], [1, 1, 2, 0]]
    _, replies, (_, packet, answer, after, auth, _) = compare(pair, "p", steps, False)
    expected = answer.splitlines(keepends=True)[2]
    assert len(replies[2]["held"]) == 51 and len(expected) > 8192
    chunks = [expected[i : i + 1024] for i in range(0, len(expected), 1024)]
    queries = [
        {"get": 3, "from": i, "take": 1, "remaining": 8192, "tokens": 4096, "reserve": 512}
        for i in range(len(chunks))
    ]
    wire = packet + b"".join(packed([52, q]) + b"\n" for q in queries)
    with temporary(pair) as root:
        result = ref.run(root, argv(auth, 52), wire)
        assert result.returncode == 0 and not result.stderr and ref.read(root) == after
        pages = list(map(json.loads, result.stdout.splitlines()))
    assert len(pages) == len(chunks)
    restored = []
    for i, (op, part) in enumerate(pages):
        assert op == 52 and part["ref"] == 3 and part["n"] == len(chunks)
        assert part["data"] == [[i, chunks[i].hex()]]
        assert part.get("next") == ({"get": 3, "from": i + 1} if i + 1 < len(chunks) else None)
        cost = len(packed(packed({**part, "left": 8192}).decode())) + 5
        assert cost == 8192 - part["left"] <= 4096
        restored.append(bytes.fromhex(part["data"][0][1]))
    assert b"".join(restored) == expected
    return [len(chunks), len(expected), digest(expected)]


def evidence():
    seeds = seedset()
    cases = [*CASES, [0, "p", branches(seeds[0])]]
    observed = []
    records = []
    prefixes = []
    for i, (seed, who, steps) in enumerate(cases):
        row, replies, data = compare(seeds[seed], who, steps)
        observed.append([i, *row])
        records.extend([i, j, step[2], value] for j, (step, value) in enumerate(zip(steps, replies)))
        prefixes.append(
            [
                i,
                len(data[-1]),
                sum(map(len, data[-1])),
                digest(packed(steps)),
                digest(data[1]),
                digest(data[3][0]),
            ]
        )
    with ref.Channel(os.environ["ZYME"]) as channel:
        certificate = chain_proof.verify(channel, META)
    bad = failures(seeds[0])
    writers = concurrent(seeds[0])
    benchmarks = [workload(n, k) for n, k in META["work"]]
    assert all(b[0][3][1] < b[0][3][0] for b in benchmarks)
    assert benchmarks[-1][0][-1][-1]
    pages = live(benchmarks[0][1])
    result = {
        "peers": ref.pinned.pins(),
        "spec": digest(SPEC),
        "templates": digest((HERE.parent / "delivery.json").read_bytes()),
        "guard": digest((HERE.parent / "then.json").read_bytes()),
        "bank": digest(ref.SPEC),
        "sources": [list(map(digest, p)) for p in seeds],
        "cases": observed,
        "receipts": digest(packed(records)),
        "prefixes": prefixes,
        "proof": certificate,
        "faults": [len(bad), digest(packed(bad))],
        "conflicts": writers,
        "live": pages,
        "balance": large_balance(),
        "work": [b[0] for b in benchmarks],
    }
    return result, records, bad, benchmarks


def verify():
    builds = ref.pinned.conditions(ref.ORIGIN, BIN, ref.WTN)
    evidence_set, records, bad, benches = evidence()
    expected = json.loads((HERE / "expected.json").read_bytes())
    assert evidence_set == expected, [k for k, v in evidence_set.items() if expected.get(k) != v]
    metrics = [measure(*b) for b in benches]
    observed = evidence_set["cases"]
    counts = [sum(r[i] for r in observed) for i in range(1, 6)]
    assert counts[0] == sum(counts[1:4]) == len(records)
    summary = {
        "cases": len(observed),
        **dict(zip(["steps", "ok", "refused", "skipped", "writes"], counts)),
        "faults": len(bad),
        "conflicts": evidence_set["conflicts"][0],
        "proof": evidence_set["proof"][0],
        "live": evidence_set["live"][:2],
        "balance": evidence_set["balance"][:2],
        "sha256": digest(packed(evidence_set)),
    }
    archive = [
        [summary],
        observed,
        ref.expand(records),
        metrics,
        [evidence_set["proof"], evidence_set["conflicts"], evidence_set["live"], evidence_set["balance"]],
        bad,
        evidence_set["prefixes"],
        [evidence_set["peers"], builds, *evidence_set["sources"], *evidence_set["work"]],
    ]
    data = packed(archive) + b"\n"
    assert len(data) <= 262144
    with TemporaryDirectory(dir=DEST) as tmp:
        path = Path(tmp) / "evidence"
        path.write_bytes(data)
        path.replace(DEST / f"{BIN.name}-evidence.json")
    before = ref.order.BIN
    try:
        ref.order.BIN = BIN
        pages = ref.order.check_archive(archive)
    finally:
        ref.order.BIN = before
    return {
        **summary,
        "pages": pages,
        "refs": list(map(len, archive)),
        "metrics": [[r["n"], r["k"], r["ns"], r["rss"], r["adaptive"], r["static"]] for r in metrics],
    }


if __name__ == "__main__":
    print(packed(verify()).decode())
