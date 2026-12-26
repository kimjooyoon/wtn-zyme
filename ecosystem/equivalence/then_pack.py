from copy import deepcopy
from hashlib import sha256
import json
import os
from pathlib import Path
from statistics import median
from struct import pack
import subprocess
from tempfile import TemporaryDirectory

import then
from check import Channel, environment, wtn
from settlement.pinned import release_pins as pins
from model import BASE, CASES, digest, packed, schema, types
from offers import sample, score

SPEC = json.loads((BASE / "then_pack.json").read_bytes())
FROZEN = json.loads((BASE / "then.expected.json").read_bytes())
BIN = BASE / "target/release/then_pack"


def wrapper(body):
    return pack("<I", len(body) + 8) + bytes(SPEC["head"]) + pack(">I", len(body)) + body


def invoke(root, mode, data):
    return subprocess.run(
        [BIN, *mode], input=data, cwd=root, env=environment(root), capture_output=True, timeout=30
    )


def encoded(root, raw):
    proc = invoke(root, ["0"], raw)
    assert proc.returncode == 0 and not proc.stderr and not list(root.iterdir()), (
        proc.returncode,
        proc.stderr[:140],
    )
    assert proc.stdout == wrapper(proc.stdout[12:])
    return proc.stdout


def equivalent(ident, steps, cmds, frame, prefixes=False, compat=False):
    trace = sha256()
    for end in range(1 if prefixes else len(steps), len(steps) + 1):
        with TemporaryDirectory() as tmp:
            root = Path(tmp).resolve()
            subset = [*frame[:4], frame[4][:end]]
            raw = packed(subset)
            binary = encoded(root, raw)
            source = root / "w"
            source.mkdir()
            original = b"".join(cmds[:end])
            status, reply = wtn(source, "batch", original)
            assert status == 0
            ledger, counts = then.expected(steps[:end], reply)
            then.files(source, ledger)
            query = b"audit\nphase_totals\noffers\nfunds\n"
            state, view = wtn(source, "snapshot", query)
            assert state == 0
            audit = json.loads(view.splitlines()[0])
            assert audit["adds_up"] is True and audit["issued"] == sum(audit["places"].values())
            then.files(source, ledger)
            variants = [(["3"], binary)]
            if compat and end == len(steps):
                variants.append((["3", "1"], raw))
            for i, (mode, input_bytes) in enumerate(variants):
                target = root / f"z{i}"
                target.mkdir()
                result = invoke(target, mode, input_bytes)
                assert result.returncode == 0 and not result.stderr and result.stdout == reply, (
                    ident,
                    end,
                    i,
                    result.stderr[:100],
                )
                then.files(target, ledger)
                assert wtn(target, "snapshot", query) == (state, view)
                then.files(target, ledger)
            trace.update(packed([end, counts, digest(ledger), digest(reply), digest(view)]))
    sizes = list(map(len, (original, raw, binary, reply, ledger)))
    row = [
        ident,
        len(steps),
        *counts,
        sizes,
        digest(binary),
        digest(reply),
        digest(ledger),
        trace.hexdigest(),
    ]
    return row, (original, raw, binary, reply, ledger)


def checked(row, base):
    assert row[:6] == base[:6] and row[6][4] == base[6] and [row[9], row[8], row[10]] == base[7:]


def forms(channel):
    receipts = json.loads((BASE / "receipts.json").read_bytes())
    observed = set()
    rows = []
    for ident, actors, _, _, batches in CASES:
        events = [event for ok, *batch in batches if ok for event in batch]
        steps = [[int(i > 0), 1, *event] for i, event in enumerate(events)]
        steps.extend([[3, 1, 0], *[[3, 1, 1, who] for who in actors]])
        for op, *args in events:
            observed.add((op, tuple(types(op, args))))
        row, _ = equivalent(ident, steps, *then.packets(channel, steps), compat=True)
        base = next(r for r in receipts if r[0] == ident)
        assert [row[5], row[6][4], row[9]] == [base[3], base[5], base[6]]
        rows.append(row)
    assert observed == {(op, tuple(signature)) for op, _, _, forms in schema() for signature in forms}
    return len(observed), rows


def custom(channel):
    steps = SPEC["steps"]
    cmds, frame = then.packets(channel, steps)
    src = SPEC["custom"]
    _, pin, (_, graph, roots) = channel(45, src)
    assert pin == digest(packed([1, schema(), src])) and len(roots) == 5
    assert graph[5][:2] == [0, [1, 3]]
    frame[2] = [[list(bytes.fromhex(pin)), src, SPEC["params"]]]
    shared, _ = equivalent(0, steps, cmds, frame, compat=True)
    reads = [[3, 2, 0], [2, 0, 2, "x"], [3, 2, 1, "p"], [2, 1, 0]]
    empty, _ = equivalent(1, reads, *then.packets(channel, reads), compat=True)
    return [shared, empty]


def invalid(channel):
    steps = [[0, 1, 1, "p", 9], [3, 1, 1, "p"]]
    _, frame = then.packets(channel, steps)
    raw = packed(frame)
    with TemporaryDirectory() as tmp:
        root = Path(tmp).resolve()
        binary = encoded(root, raw)
        body = binary[12:]
        start = 1 + len(frame[1])
        assert body[start] == 1 and body[-3:] == bytes([2, 0, 3])
        assert body[start + 1 : start + 33] == bytes(frame[2][0][0])
        assert body.count(b"p") >= 2
        truncated = [binary[:i] for i in range(len(binary))]
        truncated += [wrapper(body[:i]) for i in range(1, len(body))]
        variants = [binary + b"\x00", wrapper(body + b"\x00"), binary + binary]
        variants += [binary[:i] + bytes([binary[i] ^ 1]) + binary[i + 1 :] for i in range(12)]
        for i in [1, start + 1, start + 32, body.rindex(b"p"), body.index(b"p", start + 33)]:
            variants.append(wrapper(body[:i] + bytes([body[i] ^ 128]) + body[i + 1 :]))
        variants += [
            wrapper(body[:-1] + t) for t in (b"\x07", b"\x04", b"\x83\x00", b"\xff" * 10, b"\x80\x80\x10")
        ]
        variants += [wrapper(body[:-3] + bytes([0])), wrapper(body[:-3] + bytes([129, 128, 4]))]
        variants += [wrapper(body[: start + 33] + bytes([129, 32]) + body[start + 34 :])]
        variants += [wrapper(body[: start + 34] + bytes([164]) + body[start + 35 :])]
        variants += [wrapper(body[:start] + bytes([129, 128, 4]) + body[start + 1 :])]
        assert body[start + 34] == 5
        encoder_bad = [b"", raw + b"0", raw[:-1]]
        for path, value in [
            ([0], 0),
            ([1, 8], 41),
            ([2, 0, 0], [0] * 32),
            ([2, 0, 1, 1, 2, 2], [0, 0]),
            ([2, 0, 1, 1, 2, 2], [0, 2**64 - 1]),
            ([2, 0, 2, 0], list(b"p\nadd grant p 7")),
            ([2, 0, 2, 1], -1),
            ([2, 0, 2], [[112], 9, 8]),
            ([3, 0, 0], 10),
            ([3, 0, 1, 0], list(b"p # new")),
            ([3, 0, 1, 0], [255]),
            ([4], []),
            ([4, 1], [2, 0, 0]),
            ([4, 1], [1, 2, 0]),
            ([4, 1], [1, 1, 1]),
        ]:
            changed = deepcopy(frame)
            dest = changed
            for key in path[:-1]:
                dest = dest[key]
            dest[path[-1]] = value
            encoder_bad.append(packed(changed))
        faults = []
        for mode, bad in [(["3"], truncated), (["3"], variants), (["0"], encoder_bad)]:
            for i, data in enumerate(bad):
                proc = invoke(root, mode, data)
                assert proc.returncode == 1 and not proc.stdout and not list(root.iterdir()), (
                    mode,
                    i,
                    data[:20],
                    proc.stderr[:120],
                )
                code, fault, at = json.loads(proc.stderr)
                assert code == -1 and fault > 0 and at >= 0
                faults.append([fault, at])
        sentinel = root / "market.deals"
        sentinel.write_bytes(b"deposit p 8\n")
        proc = invoke(root, ["3"], binary)
        assert proc.returncode == 1 and not proc.stdout and json.loads(proc.stderr) == [-1, 18, 0]
        assert list(root.iterdir()) == [sentinel] and sentinel.read_bytes() == b"deposit p 8\n"
    return [len(truncated), len(variants), len(encoder_bad), 1, digest(packed(faults))]


def evidence(channel):
    assert channel(44)[1] == schema()
    assert then.policy(channel) == FROZEN["proof"]
    shapes, original = forms(channel)
    cases = []
    for ident, steps in then.CASES:
        row, _ = equivalent(ident, steps, *then.packets(channel, steps), prefixes=True, compat=True)
        checked(row, next(r for r in FROZEN["cases"] if r[0] == ident))
        cases.append(row)
    work = []
    inputs = []
    for n in SPEC["work"]:
        steps = then.history(n)
        row, data = equivalent(n, steps, *then.packets(channel, steps))
        if n in then.SPEC["work"]:
            checked(row, next(r for r in FROZEN["work"] if r[0] == n))
        x, y, z = row[6][:3]
        assert z * 100 <= x * SPEC["regression"]["wt100"] and z * 100 <= y * SPEC["regression"]["v1100"]
        work.append(row)
        inputs.append(data)
    return {
        "cases": cases,
        "prefixes": sum(r[1] for r in cases),
        "forms": shapes,
        "committed": original,
        "custom": custom(channel),
        "invalid": invalid(channel),
        "work": work,
    }, inputs


def measure(n, inputs):
    original, raw, binary, reply, ledger = inputs
    wtn_bin = Path(os.environ["WTN"]).resolve()
    clock = SPEC["clock"]
    paths = [original, raw, binary]
    report = {"n": n, "requests": score(clock["requests"][0], clock["requests"][2], 100)}
    for name, peak in [("ns", False), ("rss", True)]:
        samples = [[], [], []]
        compiled = []
        for order in clock["order"][: clock[name]]:
            assert sorted(order) == [0, 1, 2]
            for side in order:
                with TemporaryDirectory() as path:
                    root = Path(path).resolve()
                    command = [[wtn_bin, root, "batch", "-"], [then.BINARY, "3"], [BIN, "3"]][side]
                    samples[side].append(sample(root, command, paths[side], environment(root), reply, peak))
                    then.files(root, ledger)
            with TemporaryDirectory() as path:
                root = Path(path).resolve()
                compiled.append(sample(root, [BIN, "0"], raw, environment(root), binary, peak))
                assert not list(root.iterdir())
        medians = list(map(median, samples))
        report[name] = {
            "samples": samples,
            "median": medians,
            "target": score(medians[0], medians[2], 1000),
            "v1_to_v2": [medians[1], medians[2]],
            "encode_v1": compiled,
        }
    return report


def verify():
    versions = pins()
    with Channel(os.environ["ZYME"]) as channel:
        results, inputs = evidence(channel)
    assert results == json.loads((BASE / "then_pack.expected.json").read_bytes())
    stats = [measure(n, entry) for n, entry in zip(SPEC["work"], inputs)]
    return {"peers": versions, **results, "metrics": stats}


if __name__ == "__main__":
    print(packed(verify()).decode())
