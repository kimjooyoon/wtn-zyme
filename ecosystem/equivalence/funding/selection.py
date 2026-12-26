import json
from select import select
from statistics import median
import subprocess
from tempfile import TemporaryDirectory

import verify_funding as base
from verify_funding import BIN, HERE, digest, environment, packed, ref, sample, score, temporary, untouched


META = json.loads((HERE / "selection.json").read_bytes())


def select_page(row, pair, streams, window):
    source, packet, answer = streams
    commands = source.splitlines()
    lines = answer.splitlines(keepends=True)
    assert len(commands) == len(lines) == row[2]
    assert row[6:] == [digest(b) for b in (source, answer, pair[1])]
    limit, remaining, reserve = window
    block = 1024
    requests, replies = [], []
    with temporary(pair) as root, TemporaryDirectory(prefix="zyme-source-") as cache, subprocess.Popen(
        [BIN, "3", "52"],
        cwd=root,
        env=environment(root, cache),
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
    ) as process:

        def read(rid, offset, count, expected):
            nonlocal remaining
            query = {"get": rid, "from": offset, "take": 64 if rid == 3 else 1, "tokens": limit}
            if not requests:
                query.update(remaining=remaining, reserve=reserve)
            wire = packed([52, query]) + b"\n"
            requests.append(wire)
            process.stdin.write(wire)
            process.stdin.flush()
            assert select([process.stdout], [], [], 30)[0]
            line = process.stdout.readline(limit + 1)
            out = {"data": [expected], "left": remaining, "n": count}
            if offset + 1 < count:
                out["next"] = {"from": offset + 1, "get": rid}
            out["ref"] = rid
            charge = len(packed(packed(out).decode())) + 5
            assert charge <= min(limit, remaining - reserve, 4096)
            remaining -= charge
            out["left"] = remaining
            assert line == packed([52, out]) + b"\n"
            replies.append(line)
            return json.loads(line)[1]["data"][0]

        try:
            process.stdin.write(packet)
            count, size, _ = read(1, 0, 1, [len(lines), len(answer), digest(answer)])
            index = count // 2
            page = lines[index]
            assert commands[index].startswith(b"fund ") and len(json.loads(page)["offers"]) == 50
            expected = [index, 1, sum(map(len, lines[:index])), len(page), digest(page)]
            _, _, start, length, stamp = read(2, index, count, expected)
            chunks = (size + block - 1) // block
            received = bytearray()
            for at in range(start // block, (start + length - 1) // block + 1):
                pos = at * block
                data = answer[pos : pos + block]
                assert len(data) == block and pos + 2 * block < size
                _, raw = read(3, at, chunks, [pos, data.hex()])
                received.extend(bytes.fromhex(raw))
            selected = received[start % block : start % block + length]
            assert selected == page and digest(selected) == stamp
        finally:
            process.stdin.close()
            assert process.wait(timeout=30) == 0 and not process.stdout.read() and not process.stderr.read()
        untouched(root, pair)
    wire, output = b"".join(requests), b"".join(replies)
    assert len(output) < size and len(output) <= window[1] - remaining
    receipt = [
        row,
        expected,
        len(requests) + 1,
        remaining,
        list(map(len, [source, packet, answer, pair[1], wire, output])),
        digest(packet + wire),
        digest(output),
    ]
    return receipt, wire, output


def measure(workload, frame, case, expected):
    assert case[:2] == [1, 1]
    row, pair, streams = workload(*case)
    source, packet, answer = streams
    receipt, queries, output = select_page(row, pair, streams, META["window"])
    assert digest(packed(receipt)) == expected
    replay = frame(pair, base.CASES[5], 2)
    assert packet[44] == 0 and packet[:44] + b"\x02" + packet[45:] == replay
    with temporary(pair) as root:
        strict = frame(pair, base.CASES[5], 1)
        run = ref.run(root, [BIN, "3", "52"], strict + queries)
        assert (run.returncode, run.stdout, run.stderr) == (0, output, b"")
        untouched(root, pair)
    inputs = [source, packet, replay + queries, packet + queries]
    outputs = [answer, answer, output, output]
    ns, rss, calls = base.META["targets"]
    report = {
        "adaptive": score(row[2], receipt[2], calls),
        "static": score(1, 1, calls),
    }
    assert META["pairs"] == [["whole", 0, 1], ["live", 2, 3]]
    for (args, mode), wire in zip(META["runs"], inputs):
        if mode is None:
            assert args == ["snapshot", "-"] and wire == source
        else:
            assert args == ([3, 52] if len(wire) > len(packet) else [3]) and mode == wire[44]
    for name, a, b in META["pairs"]:
        assert outputs[a] == outputs[b]
        for key, count, peak, target in [("ns", "rounds", False, ns), ("rss", "rss", True, rss)]:
            samples = [[], []]
            for i in range(base.META["clock"][count]):
                for side in (i % 2, 1 - i % 2):
                    j = (a, b)[side]
                    args, mode = META["runs"][j]
                    with temporary(pair) as root, TemporaryDirectory(prefix="zyme-source-") as cache:
                        cmd = [ref.ORIGIN, root, *args] if mode is None else [BIN, *map(str, args)]
                        elapsed = sample(root, cmd, inputs[j], environment(root, cache), outputs[j], peak)
                        samples[side].append(elapsed)
                        untouched(root, pair)
            label = name + "_" + key
            report[label] = score(*map(median, samples), target)
            report[label + "_samples"] = samples
    return receipt, report


def verify(workload, frame):
    if not __debug__:
        raise SystemExit(2)
    spec = (HERE / "maturity.json").read_bytes()
    assert META["base"] == ["maturity.json", digest(spec)]
    assert json.loads(spec)["base"] == ["protocol.json", digest(base.SPEC)]
    assert META["clock"] == ["protocol.json", "clock"] and META["targets"] == ["protocol.json", "targets"]
    ref.pinned.pins()
    settings = ref.pinned.conditions(ref.ORIGIN, BIN, ref.WTN)
    assert len(META["runs"]) == 4 and [c[-1] for c, _ in META["work"]] == [10001, 35001]
    rows = [measure(workload, frame, *work) for work in META["work"]]
    assert settings == ref.pinned.conditions(ref.ORIGIN, BIN, ref.WTN)
    return rows


def summary(rows):
    key, *metrics = META["summary"]
    assert key == "orders"
    return [[receipt[0][4], *(report[k] for k in metrics)] for receipt, report in rows]


def attach(records, workload, frame):
    rows = verify(workload, frame)
    rid, tag, *_ = META["evidence"]
    assert base.META["evidence"]["refs"][rid - 1] == "live"
    store = records[rid - 1]
    start = len(store)
    for receipt, report in rows:
        entry = [tag, receipt, report]
        assert len(packed(packed(entry).decode())) < 1850
        store.append(entry)
    records[0][0]["selection"] = [rid, start, len(rows), digest(packed([r for r, _ in rows]))]
    return summary(rows)


if __name__ == "__main__":
    from maturity import workload, frame

    print(packed(summary(verify(workload, frame))).decode())
