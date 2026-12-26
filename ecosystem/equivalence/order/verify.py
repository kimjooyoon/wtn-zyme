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
sys.path.insert(0, str(HERE.parent))
from check import Channel, environment, wtn
from settlement.pinned import release_pins as pins
from model import BASE, OPS, digest, packed, reference, types
from offers import sample, score
import then

SPEC = (HERE / "spec.json").read_bytes()
META = json.loads(SPEC)
BIN = BASE / "target/release/zyme-order"
MAX = 2**64 - 1


def binary(obj):
    if isinstance(obj, bytes):
        return b"\xc5" + pack(">H", len(obj)) + obj
    if isinstance(obj, int):
        if obj < 128:
            return bytes([obj])
        if obj < 256:
            return pack(">BB", 204, obj)
        if obj < 65536:
            return pack(">BH", 205, obj)
        if obj < 4294967296:
            return pack(">BI", 206, obj)
        return pack(">BQ", 207, obj)
    prefix = bytes([144 + len(obj)]) if len(obj) < 16 else b"\xdc" + pack(">H", len(obj))
    return prefix + b"".join(map(binary, obj))


def decode(step, prior):
    cond, _, op, *args = step
    numbers = []
    words = []
    if op < 19:
        kinds = types(op, args)
        numbers.append(OPS[op][2].index("".join(map(str, kinds))))
        for t, v in zip(kinds, args):
            if t == 0:
                numbers.append(v if type(v) == int else sum(v[1:]))
            else:
                words.append(v.encode() if type(v) == str else bytes.fromhex(v[1]))
        line = "add " + reference([[op, *args]]).decode().rstrip("\n")
    elif op < 42:
        line = " ".join([then.SPEC["ops"][op - 32], *args])
        words = [x.encode() for x in args]
    elif op in (64, 65):
        if op == 64:
            key, by, cost, inputs, outputs = args
            numbers = [cost, len(inputs)]
            kind, take, give = "product", "takes", "gives"
            suffix = f" cost={cost}"
        else:
            key, by, inputs, outputs, *limits = args
            numbers = [
                len(inputs),
                *(v if v is not None else MAX for v in limits),
                *[MAX] * (3 - len(limits)),
            ]
            kind, take, give = "need", "has", "wants"
            suffix = "".join(
                f" {k}{v}" for k, v in zip(["cost<=", "liked=", "every="], limits) if v is not None
            )
        words = [w.encode() for w in [key, by, *inputs, *outputs]]
        line = f"add {kind} {key} by {by}"
        if inputs:
            line += f" {take} " + " ".join(inputs)
        line += f" {give} " + " ".join(outputs) + suffix
    else:
        words = [str(x).encode() for x in args]
        if op == 66:
            line = f"quote {args[0]}"
        elif op == 67:
            line = f"buy {args[0]}"
            if len(args) == 2:
                token = args[1]
                if type(token) == int:
                    numbers = [1, token]
                    words = words[:1]
                    token = prior[token].get("quote_id") or ""
                else:
                    numbers = [0]
                    words[1] = bytes.fromhex(token)
                line += f" if={token}"
        elif op == 68:
            line = f"add retract {args[0]} by {args[1]}"
        elif op == 69:
            line = "find " + " ".join(args)
        elif op == 70:
            line = "gaps"
        else:
            raise ValueError(op)
    return ((("then " if cond else "") + line + "\n").encode(), [op + 128 * cond, numbers, words])


def frame(steps):
    data = binary([3, 4, sha256(SPEC).digest(), steps])
    return pack("<I", len(data)) + data


def prepare(steps):
    commands = []
    raw = []
    prior = []
    for step in steps:
        if step[2] == 67 and len(step) == 5 and type(step[4]) == int and step[4] >= len(prior):
            with TemporaryDirectory() as directory:
                status, out = wtn(Path(directory), "batch", b"".join(commands))
                assert not status and len(out.splitlines()) == len(commands)
                prior = list(map(json.loads, out.splitlines()))
        cmd, item = decode(step, prior)
        commands.append(cmd)
        raw.append(item)
    return commands, raw


def invoke(root, wire):
    return subprocess.run(
        [BIN, "3"], input=wire, cwd=root, env=environment(root), capture_output=True, timeout=30
    )


def validate_quote(obj, key):
    assert obj["need"] == key
    orders = [row.split(" ") for row in obj["offers"] if row.startswith("offer ")]
    assert orders and all(fields[2] == obj["payer"] for fields in orders)
    cost = sum(int(row[3]) for row in orders)
    stake = sum(int(row[3]) for row in orders if not row[-1].startswith(("sha256-", "check-")))
    assert [cost, stake] == [obj["cost"], obj["stake"]]
    assert obj["shortfall"] == max(0, cost + stake - obj["balance"])
    if obj["spend"] is None:
        assert cost > obj["balance"]
    else:
        assert obj["spend"]["earned"] + obj["spend"]["free"] == cost <= obj["balance"]
    if obj["refused"] is not None:
        assert obj["quote_id"] is None and obj["buy"] is None
    else:
        assert obj["shortfall"] == 0
        prefix = b"wtn quote v2\n" + str(obj["spend"]["free"]).encode() + b"\n"
        expected = digest(prefix + "\n".join(obj["offers"]).encode())
        assert obj["quote_id"] == expected and obj["buy"] == f"buy {key} if={expected}"


def history(steps, cmds, reply):
    records = reply.splitlines()
    assert len(records) == len(steps) and reply.endswith(b"\n")
    logs = [bytearray(), bytearray()]
    counts = [0, 0, 0]
    previous = False
    for i, (step, line, cmd) in enumerate(zip(steps, records, cmds)):
        cond, expect, op, *args = step
        result = json.loads(line)
        err = result.get("error") if type(result) == dict else None
        status = 2 if err == "previous_call_failed" else 0 if err else 1
        assert status == expect and (status == 2) == bool(cond and not previous), (i, step, line[:180])
        counts[status] += 1
        previous = status == 1
        if not previous:
            continue
        if op < 19:
            assert result["added"] == 1
            logs[1].extend(reference([[op, *args]]))
        elif op in (64, 65, 68):
            assert result["added"] == 1
            logs[0].extend(cmd.removeprefix(b"then ").removeprefix(b"add "))
        elif op == 66:
            validate_quote(result, args[0])
        elif op == 67:
            assert type(result) == list and len(result)
            for item in result:
                if item.startswith("offered "):
                    item = "offer " + item[8:].split(" #", 1)[0]
                else:
                    assert item.startswith("# add ")
                logs[1].extend((item + "\n").encode())
    return list(map(bytes, logs)), counts


def check_files(directory, logs):
    for name, expected in zip(META["ledger"], logs):
        assert (directory / name).read_bytes() == expected, (name, len(expected))


def replay(ident, steps, prefixes):
    cmds, raw = prepare(steps)
    trace = sha256()
    for end in range(1 if prefixes else len(steps), len(steps) + 1):
        text = b"".join(cmds[:end])
        packet = frame(raw[:end])
        with TemporaryDirectory() as tmp:
            w = Path(tmp).resolve() / "w"
            z = w.parent / "z"
            w.mkdir()
            z.mkdir()
            rc, reply = wtn(w, "batch", text)
            assert rc == 0
            logs, counts = history(steps[:end], cmds[:end], reply)
            check_files(w, logs)
            result = invoke(z, packet)
            assert not result.returncode and not result.stderr, (ident, end, result.stderr[:150])
            if result.stdout != reply:
                for i, (a, b) in enumerate(zip(reply.splitlines(), result.stdout.splitlines())):
                    assert a == b, (ident, end, i, a[:160], b[:160])
                raise AssertionError((ident, end, len(reply), len(result.stdout)))
            check_files(z, logs)
            questions = b"audit\nphase_totals\noffers\n"
            status, snapshot = wtn(w, "snapshot", questions)
            assert not status and wtn(z, "snapshot", questions) == (status, snapshot)
            audit = json.loads(snapshot.splitlines()[0])
            assert audit["adds_up"] and audit["issued"] == sum(audit["places"].values())
            lookup = b"gaps\nfind x\n"
            status, items = wtn(w, "batch", lookup)
            assert not status and wtn(z, "batch", lookup) == (status, items)
            for directory in [w, z]:
                check_files(directory, logs)
            trace.update(
                packed([end, counts, *map(digest, logs), digest(reply), digest(snapshot), digest(items)])
            )
    return [
        ident,
        len(steps),
        counts[1],
        counts[0],
        counts[2],
        *[v.count(b"\n") for v in logs],
        *map(digest, logs),
        digest(reply),
        trace.hexdigest(),
    ], (text, packet, reply, *logs)


def work(n):
    jobs = [
        [0, 1, 1, "p", 10000000],
        [1, 1, 1, "m", 10000000],
        [1, 1, 1, "k", 10000000],
        [1, 1, 64, "middle", "m", 7, ["a"], ["b"]],
        [1, 1, 64, "final", "k", 16, ["b"], ["x"]],
    ]
    slots = []
    for i in range(n):
        name = f"n{i}"
        jobs.append([1, 1, 65, name, "p", ["a"], ["x"], 23])
        slots.append(len(jobs))
        jobs.append([1, 1, 66, name])
    for i, slot in enumerate(slots):
        name = f"n{i}"
        jobs.extend(
            [
                [1, 1, 67, name, slot],
                [1, 1, 6, name + ".middle", "m"],
                [1, 1, 14, name + ".middle", "p"],
                [1, 1, 6, name + ".final", "k"],
                [1, 1, 14, name + ".final", "p"],
                [1, 1, 34, name + ".final"],
            ]
        )
    jobs.extend([[1, 1, 33, "p"], [1, 1, 32]])
    return jobs


def malformed():
    start = [[0, 1, 1, "p", 50], [1, 1, 65, "n", "p", [], ["x"]], [1, 1, 66, "n"]]
    _, raw = prepare(start)
    good = frame(raw)
    bad = [good[:i] for i in range(len(good))]
    bad.extend([good + b"0", good + good, frame([]), pack("<I", len(good) - 3) + good[4:] + b"0"])
    for i in [0, 4, 5, 6, 10, 41]:
        bad.append(good[:i] + bytes([good[i] ^ 1]) + good[i + 1 :])
    for step in [
        [99, [], []],
        [66, [], [b""]],
        [66, [], [b"x\nadd grant p 7"]],
        [66, [1], [b"n"]],
        [67, [1, 0], [b"n"]],
        [67, [1, 3], [b"n"]],
        [67, [1, 2], [b"wrong"]],
        [67, [0], [b"n", bytes(31)]],
        [67, [1, 2], [b"n", bytes(32)]],
        [64, [1, 1], [b"x", b"m", b"t"]],
        [65, [0, MAX, MAX, MAX], [b"n", b"q", b"\xff"]],
        [68, [], [b"n", b"m" * 101]],
        [1, [0, 9], [b"a b"]],
        [1, [0], [b"m"]],
        [1, [0, 5], [b"m", b"n"]],
        [7, [0], [b"\x00asm"]],
        [34, [], [b"m" * 501]],
        [68, [], [b"x", b"m", b"ignored"]],
        [69, [], []],
        [70, [], [b"extra"]],
    ]:
        bad.append(frame([*raw, step]))
    errors = []
    with TemporaryDirectory() as tmp:
        root = Path(tmp).resolve()
        for i, wire in enumerate(bad):
            p = invoke(root, wire)
            assert p.returncode == 1 and not p.stdout and not list(root.iterdir()), (
                i,
                p.returncode,
                p.stderr[:80],
            )
            row = json.loads(p.stderr)
            assert row[0] == -1 and row[1] > 0
            errors.append(row)
        sentinel = root / "market.needs"
        sentinel.write_bytes(b"need n by p wants t\n")
        p = invoke(root, good)
        assert p.returncode == 1 and not p.stdout and list(root.iterdir()) == [sentinel]
        assert sentinel.read_bytes() == b"need n by p wants t\n" and json.loads(p.stderr) == [-1, 18, 0]
        errors.append(json.loads(p.stderr))
    return [len(errors), digest(packed(errors))]


def versions():
    result = pins()
    expected = next(v for name, _, v in json.loads(Path("ci/peers.json").read_bytes()) if name == "needs")
    head = (
        subprocess.check_output(["git", "--no-optional-locks", "-C", "../needs", "rev-parse", "HEAD"])
        .decode()
        .strip()
    )
    assert head == expected
    return {**result, "needs": head}


def evidence():
    import proof

    peers = versions()
    with Channel(os.environ["ZYME"]) as channel:
        verified = proof.verify(channel, META)
    cases = []
    receipts = []
    for ident, steps in json.loads((HERE / "cases.json").read_bytes()):
        row, data = replay(ident, steps, True)
        cases.append(row)
        for i, line in enumerate(data[2].splitlines()):
            receipts.append([ident, i, steps[i][2], json.loads(line)])
    workloads = [replay(n, work(n), False) for n in META["work"]]
    results = {
        "spec": digest(SPEC),
        "peers": peers,
        "proof": verified,
        "malformed": malformed(),
        "cases": cases,
        "prefixes": len(receipts),
        "receipts": digest(packed(receipts)),
        "work": [r for r, _ in workloads],
    }
    return results, receipts, [data for _, data in workloads]


def measure(n, data):
    text, wire, reply, *logs = data
    clock = META["clock"]
    result = {"n": n, "bytes": [len(v) for v in data], "requests": score(*clock["requests"], 100)}
    exe = Path(os.environ["WTN"]).resolve()
    for name, reps, peak in [("ns", "rounds", False), ("rss", "rss_rounds", True)]:
        samples = [[], []]
        for trial in range(clock[reps]):
            for side in (trial % 2, 1 - trial % 2):
                with TemporaryDirectory() as tmp:
                    root = Path(tmp).resolve()
                    cmd, source = [([exe, root, "batch", "-"], text), ([BIN, "3"], wire)][side]
                    samples[side].append(sample(root, cmd, source, environment(root), reply, peak))
                    check_files(root, logs)
        result[name] = score(*map(median, samples), 1000)
        result[name + "_samples"] = samples
    return result


def check_archive(records):
    with TemporaryDirectory() as tmp:
        root = Path(tmp).resolve()
        with subprocess.Popen(
            [BIN, "52"], cwd=root, env=environment(root), stdin=subprocess.PIPE, stdout=subprocess.PIPE
        ) as proc:

            def page(q):
                proc.stdin.write(packed([52, q]) + b"\n")
                proc.stdin.flush()
                op, out = json.loads(proc.stdout.readline())
                assert op == 52
                return out

            total = 0
            try:
                for rid, expected in enumerate(records, 1):
                    header = page({"remaining": 8192, "reserve": 600, "tokens": 256, "take": 0, "get": rid})
                    assert header["n"] == len(expected) and header["ref"] == rid and "data" not in header
                    query = {"get": rid, "from": 0}
                    rows = []
                    while query is not None:
                        answer = page({**query, "remaining": 8192, "tokens": 2048, "take": 5})
                        charge = len(packed(packed({**answer, "left": 8192}).decode())) + 5
                        assert answer["left"] == 8192 - charge and charge <= 2048
                        assert answer["ref"] == rid and len(answer["data"]) <= 5
                        rows += answer["data"]
                        query = answer.get("next")
                        if query is not None:
                            assert query == {"get": rid, "from": len(rows)} and answer["data"]
                        total += 1
                    assert rows == expected
                assert page({"remaining": 8192, "get": 9})["fault"] == 36
                assert page({"get": 0})["fault"] == 36
                assert page({"take": 65})["fault"] == 27
                assert page({"get": 1, "from": 4096})["fault"] == 25
                assert page({"call": 3})["fault"] == 27
                assert page({"remaining": 680, "reserve": 600})["need"] == 112
                assert page({"remaining": 600}) is None
                assert (
                    page({"get": 3, "take": 1, "remaining": 4096, "reserve": 0})["data"] == records[2][:1]
                )
            finally:
                proc.stdin.close()
                assert proc.wait(timeout=15) == 0
        assert not list(root.iterdir())
    return total


def verify():
    results, receipts, samples = evidence()
    assert results == json.loads((HERE / "expected.json").read_bytes())
    metrics = [measure(n, data) for n, data in zip(META["work"], samples)]
    summary = {
        "cases": len(results["cases"]),
        "prefixes": results["prefixes"],
        "totals": [sum(r[i] for r in results["cases"]) for i in range(2, 7)],
        "packed": results["proof"][1],
        "malformed": results["malformed"][0],
        "sha256": digest(packed(results)),
    }
    records = [
        [summary],
        results["cases"],
        receipts,
        metrics,
        [results["peers"], *results["proof"][0], *results["work"]],
        [results["malformed"]],
    ]
    data = packed(records) + b"\n"
    assert len(data) <= 262144
    target = BASE / "target/order-evidence.json"
    with TemporaryDirectory(dir=target.parent) as tmp:
        ready = Path(tmp) / "rows"
        ready.write_bytes(data)
        ready.replace(target)
    pages = check_archive(records)
    return {
        **summary,
        "pages": pages,
        "refs": list(map(len, records)),
        "metrics": [[e["n"], e["ns"], e["rss"], e["requests"]] for e in metrics],
    }


if __name__ == "__main__":
    print(packed(verify()).decode())
