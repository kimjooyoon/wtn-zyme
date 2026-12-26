from contextlib import contextmanager
from hashlib import sha256
import json
import os
from pathlib import Path
from statistics import median
from struct import pack
import subprocess
import sys
from tempfile import TemporaryDirectory

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / "order"))
import verify as order
from check import Channel, environment
from model import digest, packed, reference
from offers import sample, score
import pinned

SPEC = (HERE / "protocol.json").read_bytes()
META = json.loads(SPEC)
DEST = pinned.BUILD
BIN = DEST / "release/zyme-settlement"
ORDER = DEST / "release/zyme-order"
ORIGIN = pinned.build()
WTN = Path(os.environ.get("WTN") or ORIGIN).resolve()
os.environ["WTN"] = str(ORIGIN)
STEPS = json.loads((HERE / "events.json").read_bytes())


def read(root):
    return [(root / name).read_bytes() for name in META["ledger"]]


@contextmanager
def temporary(pair=None):
    with TemporaryDirectory(prefix="zyme-settle-") as tmp:
        root = Path(tmp).resolve()
        if pair is not None:
            for key, data in zip(META["ledger"], pair):
                path = root / key
                path.write_bytes(data)
                path.chmod(0o600)
        yield root


def run(root, argv, data):
    return subprocess.run(
        argv, cwd=root, input=data, capture_output=True, env=environment(root), timeout=90
    )


def invoke(root, data, exe=BIN, args=("3",)):
    return run(root, [exe, *args], data)


def original(root, data, exe=ORIGIN, op="batch"):
    proc = run(root, [exe, root, op, "-"], data)
    assert not proc.returncode and not proc.stderr, (proc.returncode, proc.stderr[:160])
    return proc.stdout


def origin(events):
    steps = [[0, 1, *ev] for ev in events]
    commands, raw = order.prepare(steps)
    program = b"".join(commands)
    wanted = [b"", reference(events)]
    with temporary() as a, temporary() as b:
        reply = original(a, program)
        assert all(b'"error"' not in line for line in reply.splitlines()), [
            (i, line[:110]) for i, line in enumerate(reply.splitlines()) if b'"error"' in line
        ][:2]
        assert len(reply.splitlines()) == len(events)
        proc = invoke(b, order.frame(raw), ORDER)
        assert not proc.returncode and not proc.stderr, (proc.returncode, proc.stderr[:150])
        assert reply == proc.stdout and read(a) == read(b) == wanted
        assert original(a, b"audit\nphase_totals\n", op="snapshot") == original(
            b, b"audit\nphase_totals\n", op="snapshot"
        )
        if WTN != ORIGIN:
            with temporary() as c:
                assert original(c, program, WTN) == reply and read(c) == wanted
    return wanted


def one(pair, cmd):
    with temporary(pair) as root:
        data = original(root, cmd + b"\n")
        assert len(data.splitlines()) == 1 and read(root) == pair
        return json.loads(data)


def tag(item):
    conditional, _, op, *args = item
    start = bytes([op + 128 * conditional])
    if op == 0:
        names = [x.encode() for x in args]
        return start + pack("<H", len(names)) + b"".join(pack("<H", len(n)) + n for n in names)
    if op == 1:
        data = packed(args[0])
        return start + pack("<I", len(data)) + data
    assert op == 2
    return start + pack("<I", args[0])


def wrap(body):
    return pack("<I", len(body)) + body


def payload(data):
    return wrap(bytes([147, 3, 6, 198]) + pack(">I", len(data)) + data)


def frame(pair, steps):
    pins = b"".join(sha256(x).digest() for x in [SPEC, *pair])
    return payload(pins + pack("<I", len(steps)) + b"".join(map(tag, steps)))


def batch(pair, steps):
    cmds = []
    for conditional, _, op, *args in steps:
        if op == 0:
            text = " ".join(["settled", *args]).encode()
        else:
            if op == 1:
                kept = args[0]
            else:
                prior = original_prefix(pair, cmds)
                saved = prior[args[0]]
                kept = saved if isinstance(saved, str) else ""
            text = b"handover " + packed(kept)
        cmds.append((b"then " if conditional else b"") + text + b"\n")
    return cmds


def original_prefix(pair, cmds):
    with temporary(pair) as root:
        result = original(root, b"".join(cmds))
        assert read(root) == pair and len(result.splitlines()) == len(cmds)
        return list(map(json.loads, result.splitlines()))


def status(v):
    if isinstance(v, str) or v == {"ok": True}:
        return 1
    return 2 if v["error"] == "previous_call_failed" else 0


def seedset():
    seeds = [
        origin(STEPS[:16]),
        origin(STEPS),
        origin([*STEPS, [2, "p", "n", 9, "after"], [14, "open", "p"]]),
        origin([[1, "p", 11000], *STEPS[1:]]),
        [b"", b""],
    ]
    with temporary(seeds[1]) as root:
        counts = json.loads(original(root, b"phase_totals\n", op="snapshot"))["counts"]
        assert set(counts) == set(META["phase"]) | {"doubted"}
        assert sum(counts.values()) == 12
    return seeds


def vectors(seeds):
    early, current, later, other, empty = [one(seed, b"settled") for seed in seeds]
    sample = one(seeds[1], b"settled hash ok")
    subset = one(seeds[1], "settled 기록 late".encode())
    lines = current.splitlines()
    all_rows = lambda rows: "\n".join(rows)
    assert len(lines) == 8 and len(early.splitlines()) == 5 and len(later.splitlines()) == 10
    head = lines[0]
    blank = digest(b"")
    length = len(seeds[1][1])
    make = lambda s: [0, 0, 1, s]
    return [
        (
            1,
            [
                [0, 1, 0],
                [1, 1, 2, 0],
                [0, 1, 0, "기록", "ok", "wrong", "hash", "stop", "late", "lost"],
                [0, 1, 2, 2],
                [0, 1, 0, "hash", "hash"],
                [0, 0, 2, 4],
                [1, 2, 0, "hash"],
                [0, 1, 0, "late", "stop"],
                [1, 1, 2, 7],
                [1, 1, 2, 0],
                [0, 1, 1, subset],
                [0, 1, 1, sample],
            ],
        ),
        (
            1,
            [
                *[[0, 0, 0, name] for name in ["held", "open", "sus", "goal", "pending", "absent"]],
                [1, 2, 2, 5],
                [1, 2, 0],
                [0, 0, 2, 5],
                [0, 0, 0, "기록", "held", "absent"],
                [0, 0, 0, "absent", "pending"],
                [0, 1, 0, "hash"],
                [1, 1, 2, 11],
                [0, 1, 0, "wrong", "lost"],
            ],
        ),
        (
            2,
            [
                [0, 1, 1, early],
                [0, 1, 1, current],
                [0, 1, 1, sample],
                [0, 1, 1, subset],
                [0, 1, 1, later],
                [0, 1, 1, empty],
                make(other),
                [1, 2, 0],
                [0, 1, 0, "after", "open"],
                [0, 1, 2, 8],
            ],
        ),
        (
            0,
            [
                make(current),
                make(later),
                make(other),
                make(sample),
                [0, 1, 1, early],
                [0, 1, 1, empty],
                make(subset),
                [0, 1, 0],
            ],
        ),
        (3, [make(current), make(sample), make(early), make(later), [0, 1, 1, other], [0, 1, 1, empty]]),
        (4, [[0, 1, 0], [1, 1, 2, 0], [0, 0, 0, "missing"], [0, 1, 1, empty], make(current), make(early)]),
        (
            1,
            [
                make(all_rows(lines[:-1])),
                make(all_rows([*lines, lines[1]])),
                make(all_rows([head, lines[3], lines[3], "absent x", "held y", "open z"])),
                make(current.replace("maker=m", "maker=n", 1)),
                make(current.replace("paid=38 fee=2", "paid=40 fee=0", 1)),
                make(current.replace("payer=p maker=m", "maker=m payer=p", 1)),
                make(current.replace("content=243", "content=244", 1)),
                make(current.replace("judge=j", "judge=k", 1)),
                make(current.replace("phase=refuted", "phase=paid", 1)),
                make(current.replace("proof=sha256-", "proof=-", 1)),
                make(current.replace("기록 ", "없는 ", 1)),
                make(current + "\nmissing\nmissing\nopen\nopen"),
                make(current.replace("ledger=", "ledger=0", 1).replace("wrong payer", "z payer", 1)),
                [0, 1, 1, all_rows([head, *reversed(lines[1:])])],
                [0, 1, 1, "\n" + "\r\n".join("   " + line + "  " for line in lines) + "\n"],
                [0, 1, 1, current],
            ],
        ),
        (
            1,
            [
                *[
                    make(s)
                    for s in [
                        "",
                        " ",
                        "0",
                        "x",
                        f"ledger={blank}",
                        f"ledger={blank}  bytes=0",
                        f"ledger={blank} bytes=0 more=1",
                        f"ledger={blank} bytes=-1",
                        f"ledger={blank} bytes=18446744073709551616",
                        f"ledger={blank} bytes=0 finished=t",
                        f"ledger={blank} bytes=0 finished=1 x",
                        f"ledger=0 bytes=0",
                        f"ledger={blank} bytes=1",
                        f"ledger={blank} bytes={length-1}",
                        f"ledger={blank} bytes={length+1}",
                        f"ledger={blank} bytes=18446744073709551615",
                        f"ledger={blank} bytes=0 finished=18446744073709551615",
                    ]
                ],
                [0, 1, 1, f"ledger={blank} bytes=+0"],
                [0, 1, 1, f"ledger={blank} bytes=000 finished=0"],
            ],
        ),
    ]


def scenario(ident, seed, steps, prefix=True):
    cmds = batch(seed, steps)
    trace = sha256()
    old = b""
    for end in range(1 if prefix else len(steps), len(steps) + 1):
        text = b"".join(cmds[:end])
        wire = frame(seed, steps[:end])
        with temporary(seed) as a, temporary(seed) as b:
            answer = original(a, text)
            assert answer.startswith(old) and len(answer.splitlines()) == end
            old = answer
            proc = invoke(b, wire)
            assert not proc.returncode and not proc.stderr, (ident, end, proc.returncode, proc.stderr[:200])
            if answer != proc.stdout:
                for i, (w, z) in enumerate(zip(answer.splitlines(), proc.stdout.splitlines())):
                    assert w == z, (ident, end, i, steps[i][:3], w[:220], z[:220])
                raise AssertionError((ident, end, len(answer), len(proc.stdout)))
            assert read(a) == read(b) == seed
            if WTN != ORIGIN and end == len(steps):
                with temporary(seed) as c:
                    assert original(c, text, WTN) == answer and read(c) == seed
            for row in [answer, *seed]:
                trace.update(sha256(row).digest())
    results = list(map(json.loads, answer.splitlines()))
    counts = [0, 0, 0]
    ok = False
    for i, ((cond, expected, op, *args), value) in enumerate(zip(steps, results)):
        assert status(value) == expected and (expected == 2) == bool(cond and not ok), (
            ident,
            i,
            expected,
            str(value)[:160],
        )
        ok = expected == 1
        counts[expected] += 1
        if ok and op == 0:
            header, *rows = value.splitlines()
            assert header.startswith("ledger=") and f"bytes={len(seed[1])}" in header
            if args:
                assert args == [r.split(" ", 1)[0] for r in rows]
            else:
                assert header.endswith(f" finished={len(rows)}")
            for row in rows:
                fields = dict(f.split("=", 1) for f in row.split(" ")[1:])
                gross = int(fields["amount"]) if fields["phase"] in ("paid", "given") else 0
                assert (
                    int(fields["fee"]) == (gross + 19) // 20
                    and int(fields["paid"]) + int(fields["fee"]) == gross
                )
        if ok and op in (1, 2):
            assert value == {"ok": True}
    return (
        [ident, len(steps), counts[1], counts[0], counts[2], digest(answer), trace.hexdigest()],
        results,
        (text, wire, answer),
    )


def boundaries(pair):
    ledger = pair[1]
    at = 0
    ends = {0}
    for line in ledger.splitlines(keepends=True):
        at += len(line)
        ends.add(at)
    keys = list(range(len(ledger) + 2)) + [2**64 - 1]
    keys = keys[::2] + keys[1::2][::-1]
    steps = [[0, 0, 1, f"ledger=0 bytes={key}"] for key in keys]
    row, answers, _ = scenario(100, pair, steps, False)
    for key, reply in zip(keys, answers):
        assert reply["error"] == "differs"
        if key in ends:
            assert reply["found"][0].startswith("other ledger=")
        else:
            point = max(n for n in ends if n < key)
            assert reply["found"] == [f"short ledger bytes={point}"]
    return [len(keys), len(ends), row[5]]


def many(n):
    steps = [[1, "p", 10000000], [1, "m", 10000000]]
    for j in reversed(range(n)):
        key = f"k{j:04}"
        steps.extend([[4, key, "p", 2 + (j * 11) % 97], [6, key, "m"]])
    steps.extend([[17]] * 7)
    return origin(steps)


def work(n, k):
    pay = [[2, "p", "m", 2 + (i * 23) % 971, f"id{i:05}"] for i in range(n)]
    actions = [[1, "p", 100000000], *pay]
    pair = origin(actions)
    kept = []
    length = []
    for stage in range(1, 5):
        m = n * stage // 4
        historical = [pair[0], reference(actions[: m + 1])]
        assert pair[1].startswith(historical[1])
        length.append(len(historical[1]))
        names = [pay[(i * 19 + stage) % m][-1] for i in range(k // 8)]
        cmds = [("settled " + key + "\n").encode() for key in names]
        receipts = original_prefix(historical, cmds)
        assert all(isinstance(entry, str) and f"bytes={length[-1]}\n" in entry for entry in receipts)
        kept.append(receipts)
    steps = []
    for i in range(k // 2):
        steps.extend([[0, 1, 0, pay[i * 11 % n][-1]], [0, 1, 1, kept[i % 4][i // 4]]])
    assert len(steps) == k and len({tag(s) for s in steps}) == k
    row, _, data = scenario(n, pair, steps, False)
    return [n, k, length, row[5], digest(pair[1])], pair, data


def measure(pair, meta, data):
    text, wire, answer = data
    n, k = meta[:2]
    result = {
        "n": n,
        "k": k,
        "bytes": [len(text), len(wire), len(answer), len(pair[1])],
        "requests": score(1, 1, 100),
    }
    for metric, count, peak in [("ns", "rounds", False), ("rss", "rss", True)]:
        observed = [[], []]
        for trial in range(META["clock"][count]):
            for side in (trial % 2, 1 - trial % 2):
                with temporary(pair) as root:
                    cmd, source = [([ORIGIN, root, "batch", "-"], text), ([BIN, "3"], wire)][side]
                    observed[side].append(sample(root, cmd, source, environment(root), answer, peak))
                    assert read(root) == pair
        result[metric] = score(*map(median, observed), 1000)
        result[metric + "_samples"] = observed
    return result


def faulty(pair):
    calls = [[0, 1, 0, "ok"], [0, 1, 2, 0], [0, 1, 1, "ledger=0 bytes=0"]]
    wire = frame(pair, calls)
    bare = wire[12:]
    tests = [wire[:i] for i in range(len(wire))]
    tests.extend(
        [
            wire + b"\0",
            wire * 2,
            wrap(wire[4:] + b"\0"),
            payload(bare + b"\0"),
            frame(pair, []),
            pack("<I", 1 << 24),
        ]
    )
    for offset in (4, 5, 6, 7, 8, 11, 12, 43, 44, 75, 76, 107):
        bad = bytearray(wire)
        bad[offset] ^= 1
        tests.append(bytes(bad))
    for entry in [
        b"\x03",
        b"\x7f",
        b"\xff",
        b"\x00\xff\xff",
        b"\x00\x01\x00\x00\x00",
        b"\x01\xff\xff\xff\xff",
        b"\x01\x01\x00\x00\x00\xff",
        b"\x02\xff\xff\xff\xff",
    ]:
        tests.append(payload(bare[:96] + pack("<I", 4) + bare[100:] + entry))
    tests.extend(
        frame(pair, [*calls, [0, 0, 0, name]])
        for name in ["x y", "x\nadd day", "x\r", "#", "\x00", "a" * 501]
    )
    tests.extend(frame(pair, [*calls, [0, 0, 2, x]]) for x in [1, 2, 3, 4, 2**32 - 1])
    tests.append(payload(bare[:96] + pack("<I", 65537)))
    faults = []
    for data in tests:
        with temporary(pair) as root:
            proc = invoke(root, data)
            assert proc.returncode == 1 and not proc.stdout and read(root) == pair, (
                len(faults),
                proc.returncode,
                proc.stdout[:130],
            )
            err = json.loads(proc.stderr)
            assert err[0] == -1 and err[1] in (4, 23, 26, 27, 31)
            faults.append([digest(data), err])
    for mode in range(7):
        with temporary(pair) as root, temporary() as other:
            path = root / META["ledger"][mode % 2]
            if mode < 2:
                path.rename(other / path.name)
                path.symlink_to(other / path.name)
            elif mode < 4:
                os.link(path, other / path.name)
            elif mode == 4:
                path.chmod(0o640)
            elif mode == 5:
                root.chmod(0o750)
            else:
                (root / "keys").mkdir()
            proc = invoke(root, wire)
            assert proc.returncode == 1 and not proc.stdout and proc.stderr == b"[-1,18,0]\n"
            assert read(root) == pair
            faults.append([mode, 18])
    for args in [(), ("0",), ("3", "0"), ("52", "3")]:
        with temporary(pair) as root:
            proc = invoke(root, wire, args=args)
            assert proc.returncode == 12 and not proc.stdout and not proc.stderr and read(root) == pair
            faults.append([args, 12])
    with temporary(pair) as root:
        proc = invoke(root, frame(pair, [[0, 1, 0, "ok"]] * 9), args=("3", "52"))
        assert (
            proc.returncode == 1 and not proc.stdout and proc.stderr == b"[-1,4,0]\n" and read(root) == pair
        )
        faults.append([9, 4])
    return [len(faults), digest(packed(faults))]


def live(pair):
    steps = [
        [0, 1, 0],
        [0, 1, 2, 0],
        [0, 1, 0, "k0011", "k0011"],
        [0, 0, 2, 2],
        [1, 2, 0, "k0001"],
        [0, 0, 0, "absent"],
    ]
    row, results, _ = scenario(102, pair, steps, False)
    expected = [
        results[0].splitlines(),
        [results[1]],
        results[2].splitlines(),
        [{"error": "differs"}, *results[3]["found"]],
        [results[4]],
        [results[5]],
    ]
    assert len(expected[0]) == 302
    count = 0
    with temporary(pair) as root, subprocess.Popen(
        [BIN, "3", "52"],
        cwd=root,
        env=environment(root),
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
    ) as proc:

        def ask(query):
            nonlocal count
            proc.stdin.write(packed([52, query]) + b"\n")
            proc.stdin.flush()
            op, answer = json.loads(proc.stdout.readline())
            assert op == 52
            count += 1
            return answer

        proc.stdin.write(frame(pair, steps))
        proc.stdin.flush()
        try:
            assert ask({"get": 2, "take": 1})["data"] == [{"ok": True}]
            assert ask({"get": 1, "from": 179, "take": 1, "tokens": 1024})["data"] == expected[0][179:180]
            assert ask({"get": 1, "from": 0, "tokens": 112})["next"]["from"] == 0
            for rid, rows in enumerate(expected, 1):
                q = {"get": rid, "from": 0}
                decoded = []
                while q is not None:
                    answer = ask({**q, "take": 13, "tokens": 2048, "remaining": 4096, "reserve": 512})
                    charge = len(packed(packed({**answer, "left": 4096}).decode())) + 5
                    assert answer["left"] == 4096 - charge and charge <= 2048
                    assert (
                        answer["ref"] == rid and answer["n"] == len(rows) and 1 <= len(answer["data"]) <= 13
                    )
                    decoded += answer["data"]
                    q = answer.get("next")
                    if q is not None:
                        assert q == {"get": rid, "from": len(decoded)}
                assert decoded == rows
            assert ask({"get": 7})["fault"] == 36
            assert ask({"get": 1, "from": 303})["fault"] == 25
            assert ask({"take": 65})["fault"] == 27
            assert ask({"get": 1, "remaining": 575, "reserve": 512})["need"] == 112
            assert ask({"get": 1, "remaining": 512}) is None
        finally:
            proc.stdin.close()
            assert proc.wait(timeout=15) == 0 and not proc.stderr.read()
        assert read(root) == pair
    return [count, list(map(len, expected)), digest(packed(expected)), row[5]]


def linked(pair):
    entries = [
        [0, 1, 0],
        [0, 1, 0, "기록", "ok", "late"],
        [0, 1, 0, "hash", "wrong"],
        [0, 1, 0, "lost", "stop"],
    ]
    exports = b"".join(batch(pair, entries))
    with temporary(pair) as root:
        first = original(root, exports)
        reuse = b"".join(b"handover " + v + b"\n" for v in first.splitlines())
        second = original(root, reuse)
        assert (
            list(map(json.loads, second.splitlines())) == [{"ok": True}] * len(entries)
            and read(root) == pair
        )
    steps = [*entries, *[[0, 1, 2, i] for i in range(len(entries))]]
    packet = frame(pair, steps)
    with temporary(pair) as root:
        result = invoke(root, packet)
        assert (
            not result.returncode
            and not result.stderr
            and result.stdout == first + second
            and read(root) == pair
        )
    return {
        "requests": score(2, 1, 100),
        "sent": [len(exports) + len(reuse), len(packet)],
        "reply": digest(first + second),
    }


def simultaneous(n):
    jobs = [[0, "p", 100000], [1, "p", 500000], [1, "m", 100000]]
    for i in reversed(range(n)):
        jobs.append([4, f"s{i:04}", "p", 2 + i % 25])
    jobs.append([18])
    return origin(jobs)


def pooled(n):
    jobs = [[1, "p", 100000], [1, "m", 100000]]
    for i in range(n):
        key = f"v{i:04}"
        pool = ["fu", "fv"][i % 2]
        closes, due = [(4, 7), (7, 10)][i % 2]
        jobs.extend([[4, key, "p", 7, [4, "78"]], [10, key, "p", pool, 10, closes, due, 7]])
    jobs.extend([[11, "fu", "m", "r"], [4, "open", "p", 30], [6, "open", "m"], *[[17]] * 7])
    return origin(jobs)


def purchase():
    steps = json.loads((order.HERE / "cases.json").read_bytes())[0][1][:11]
    steps.extend([[0, 1, 6, "n.p", "bob", [3, "6869"]], [0, 1, 14, "n.p", "ann"], [0, 1, 5, "n.q", "ann"]])
    commands, raw = order.prepare(steps)
    text = b"".join(commands)
    with temporary() as a, temporary() as b:
        answer = original(a, text)
        logs, _ = order.history(steps, commands, answer)
        proc = invoke(b, order.frame(raw), ORDER)
        assert proc.returncode == 0 and not proc.stderr and answer == proc.stdout
        assert logs == read(a) == read(b) and all(logs)
    return logs


def receipt_arguments(pair):
    summary = one(pair, b"settled")
    checks = [
        (b"", b""),
        (b"  ", b"  "),
        (b'""', b'""'),
        (summary.encode(), packed(summary)),
        (packed(summary), packed(summary)),
    ]
    first = summary.splitlines()[0].split(" finished=")[0].encode()
    checks.append((first, first))
    logs = []
    for supplied, argument in checks:
        with temporary(pair) as w, temporary(pair) as z:
            src = b"handover " + argument + b"\n"
            expected = original(w, src)
            raw = (
                frame(pair, [])[12:108] + pack("<I", 1) + bytes([1]) + pack("<I", len(supplied)) + supplied
            )
            result = invoke(z, payload(raw))
            assert not result.returncode and not result.stderr and result.stdout == expected, (
                supplied[:80],
                result.stderr[:120],
                result.stdout[:110],
                expected[:110],
            )
            assert read(w) == read(z) == pair
            logs.append([digest(supplied), digest(expected)])
    return [len(logs), digest(packed(logs))]


def evidence():
    import settle_proof

    peers = pinned.pins()
    with Channel(os.environ["ZYME"]) as channel:
        proof = settle_proof.verify(channel, META)
    seeds = seedset()
    cases = vectors(seeds)
    seeds.append(purchase())
    cases.append((5, [[0, 1, 0], [1, 1, 2, 0], [0, 1, 0, "n.q", "n.p"], [0, 1, 2, 2]]))
    observed = []
    receipts = []
    for ident, (index, steps) in enumerate(cases):
        row, answers, _ = scenario(ident, seeds[index], steps)
        observed.append(row)
        receipts.extend(
            [[ident, i, step[2], actual] for i, (step, actual) in enumerate(zip(steps, answers))]
        )
    ranges = boundaries(seeds[1])
    faults = faulty(seeds[1])
    transfers = linked(seeds[1])
    encodings = receipt_arguments(seeds[5])
    bulk = []
    pages = None
    for serial, (kind, n) in enumerate(META["bulk"]):
        source = {"day": many, "season": simultaneous, "fund": pooled}[kind](n)
        row, values, _ = scenario(200 + serial, source, [[0, 1, 0], [1, 1, 2, 0]], False)
        count = len(values[0].splitlines()) - 1
        assert count == n + int(kind == "fund") and values[1] == {"ok": True}
        bulk.append([kind, n, count, row[5], digest(source[1])])
        if kind == "day" and n == 301:
            pages = live(source)
    assert pages
    benches = [work(n, k) for n, k in META["work"]]
    result = {
        "spec": digest(SPEC),
        "peers": peers,
        "sources": [[len(p[1]), *map(digest, p)] for p in seeds],
        "events": digest(packed(STEPS)),
        "proof": proof,
        "cases": observed,
        "receipts": digest(packed(receipts)),
        "boundaries": ranges,
        "faults": faults,
        "bulk": bulk,
        "linked": transfers,
        "arguments": encodings,
        "live": pages,
        "work": [rec for rec, _, _ in benches],
    }
    return result, receipts, benches


def expand(receipts):
    rows = []
    for ident, index, op, reply in receipts:
        if isinstance(reply, str):
            entries = reply.split("\n")
            parts = [{"line": i, "n": len(entries), "text": text} for i, text in enumerate(entries)]
            assert "\n".join(p["text"] for p in parts) == reply
        elif reply.get("error") == "differs":
            entries = reply["found"]
            parts = [
                {"line": i, "n": len(entries), "error": "differs", "found": text}
                for i, text in enumerate(entries)
            ]
            assert {"error": "differs", "found": [p["found"] for p in parts]} == reply
        else:
            parts = [reply]
        assert parts
        rows.extend([ident, index, op, piece] for piece in parts)
    return rows


def verify():
    settings = pinned.conditions(ORIGIN, BIN, WTN)
    results, receipts, benches = evidence()
    expected = json.loads((HERE / "expected.json").read_bytes())
    assert results == expected, [k for k, v in results.items() if v != expected.get(k)]
    metrics = [measure(pair, meta, data) for meta, pair, data in benches]
    counts = [sum(row[i] for row in results["cases"]) for i in range(1, 5)]
    assert counts[0] == sum(counts[1:]) == len(receipts)
    summary = {
        "cases": len(results["cases"]),
        **dict(zip(["steps", "ok", "refused", "skipped"], counts)),
        "offsets": results["boundaries"][0],
        "faults": results["faults"][0],
        "boundaries": results["proof"][2],
        "bulk": sum(s[2] for s in results["bulk"]),
        "live": results["live"][0],
        "sha256": digest(packed(results)),
    }
    records = [
        [summary],
        results["cases"],
        expand(receipts),
        metrics,
        [results["peers"], results["proof"], *results["sources"], *results["work"], settings],
        [results["faults"], results["boundaries"], results["arguments"]],
        [results["linked"], results["live"], *results["bulk"]],
    ]
    archive = packed(records) + b"\n"
    assert len(archive) <= 262144
    with TemporaryDirectory(dir=DEST) as tmp:
        ready = Path(tmp) / "stage"
        ready.write_bytes(archive)
        ready.replace(DEST / f"{BIN.name}-evidence.json")
    prior = order.BIN
    try:
        order.BIN = BIN
        pages = order.check_archive(records)
    finally:
        order.BIN = prior
    return {
        **summary,
        "refs": list(map(len, records)),
        "pages": pages,
        "linked": [results["linked"]["requests"], results["linked"]["sent"]],
        "metrics": [[m["n"], m["k"], m["ns"], m["rss"], m["requests"]] for m in metrics],
    }


if __name__ == "__main__":
    print(packed(verify()).decode())
