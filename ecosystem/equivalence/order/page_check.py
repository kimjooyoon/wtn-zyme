import os
import sys
from pathlib import Path
from select import select
from statistics import median
import subprocess
from tempfile import TemporaryDirectory
from time import perf_counter_ns
import json

if __name__ == "__main__":
    sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
from model import digest, packed


class Link:
    def __init__(self, proc, rpc):
        self.proc = proc
        self.rpc = rpc
        if rpc:
            self.push(
                {
                    "jsonrpc": "2.0",
                    "method": "initialize",
                    "id": 0,
                    "params": {"protocolVersion": "2025-06-18"},
                }
            )
            assert json.loads(self.read())["result"]["serverInfo"]["name"] == "zyme"
            self.push({"jsonrpc": "2.0", "method": "notifications/initialized"})

    def push(self, data):
        self.proc.stdin.write(packed(data) + b"\n")
        self.proc.stdin.flush()

    def read(self):
        assert select([self.proc.stdout], [], [], 15)[0]
        raw = self.proc.stdout.readline(1 << 19)
        assert raw.endswith(b"\n")
        return raw

    def wire(self, q):
        if self.rpc:
            return {
                "jsonrpc": "2.0",
                "method": "tools/call",
                "id": 1,
                "params": {"name": "zyme", "arguments": q},
            }
        return [52, q]

    def call(self, q):
        self.push(self.wire(q))
        raw = self.read()
        response = json.loads(raw)
        if self.rpc:
            assert response["id"] == 1
            block = response["result"]["content"]
            return block[0]["text"].encode() if block else b"null"
        assert response[0] == 52 and raw.startswith(b"[52,")
        return raw[4:-2]

    def close(self):
        self.proc.stdin.close()
        assert (
            self.proc.wait(timeout=15) == 0 and not self.proc.stdout.read() and not self.proc.stderr.read()
        )


def query(rid, start, take, cap=4096):
    return {"get": rid, "from": start, "take": take, "tokens": cap, "remaining": 10000, "reserve": 500}


def collect(link):
    records = []
    for rid, (op, args) in enumerate(
        [
            ("find", ["list", "*"]),
            ("price_step", [[i, 0, 1, i % 2] for i in range(4096)]),
            ("ledger", [["deposit", 1, 0, 1]] * 1024),
        ],
        1,
    ):
        init = json.loads(link.call({"call": op, "args": args, "take": 0, "remaining": 65536}))
        assert init["ref"] == rid and "data" not in init and init["n"] > 64, init
        rows = []
        while len(rows) < init["n"]:
            answer = json.loads(link.call(query(rid, len(rows), 64)))
            assert answer["ref"] == rid and answer["data"] and answer["n"] == init["n"]
            rows.extend(answer["data"])
        assert len(rows) == init["n"]
        records.append(rows)
    return records


def choices(rid, rows, start, take):
    n = len(rows)
    candidates = []
    stop = min(n, start + take)
    for end in range(min(start + 1, stop), stop + 1):
        result = {}
        if take:
            result["data"] = rows[start:end]
        result["left"] = 10000
        result["n"] = n
        if take and end < n:
            result["next"] = {"from": end, "get": rid}
        result["ref"] = rid
        cost = len(packed(packed(result).decode())) + 5
        result["left"] -= cost
        candidates.append((cost, packed(result)))
    return candidates


def check(rpc, archive, records):
    evidence = []
    drops = 0
    for rid, rows in enumerate(records, 1):
        n = len(rows)
        for start, take in [
            (0, 0),
            (n, 0),
            (n, 64),
            (n - 1, 1),
            (n - 2, 2),
            (n - 9, 9),
            (n - 64, 64),
            (0, 64),
            (9, 8),
            (99, 8),
        ]:
            candidates = choices(rid, rows, start, take)
            costs = {112, 256, 384, 4096}
            for cost, _ in candidates:
                costs.update([cost - 1, cost, cost + 1])
            for cap in sorted(c for c in costs if 112 <= c <= 4096):
                q = query(rid, start, take, cap)
                wanted = next((raw for cost, raw in reversed(candidates) if cost <= cap), None)
                if wanted is None:
                    hint = {"left": 10000, "next": {"from": start, "get": rid, "tokens": candidates[0][0]}}
                    hint["left"] -= len(packed(packed(hint).decode())) + 5
                    wanted = packed(hint)
                if len(candidates) > 1 and candidates[-1][0] <= cap < candidates[-2][0]:
                    drops += 1
                assert rpc.call(q) == archive.call(q) == wanted, (rid, start, take, cap)
                evidence.append([rid, start, take, cap, digest(wanted)])
    assert drops > 0
    for rid, rows in enumerate(records, 1):
        q = query(rid, 0, 8, 317)
        q["remaining"] = 65536
        end = 0
        for _ in range(41):
            result = rpc.call(q)
            assert result == archive.call(q)
            value = json.loads(result)
            if "data" in value:
                assert rows[end : end + len(value["data"])] == value["data"]
                end += len(value["data"])
            if "next" not in value:
                assert end == len(rows)
                break
            q = {"take": 8, "tokens": 317, **value["next"]}
            assert q["from"] == end
        assert end > 0
    return [list(map(len, records)), len(evidence), drops, digest(packed(evidence))]


def latency(link, q):
    raw = packed(link.wire(q)) + b"\n"

    def trial():
        link.proc.stdin.write(raw)
        link.proc.stdin.flush()
        return link.read()

    expected = trial()
    samples = []
    for i in range(36):
        start = perf_counter_ns()
        for _ in range(12):
            assert trial() == expected
        elapsed = perf_counter_ns() - start
        if i >= 5:
            samples.append(elapsed // 12)
    return [q["get"], q["from"], q["take"], len(expected), median(samples), sorted(samples)[29]]


def verify(binary, environment):
    if not __debug__:
        raise SystemExit(2)
    with TemporaryDirectory(dir=binary.parents[1]) as td:
        root = Path(td).resolve()
        io = dict(
            cwd=root,
            env=environment(root),
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
        )
        with subprocess.Popen([Path(os.environ["ZYME"]).resolve(), "17"], **io) as server:
            rpc = Link(server, True)
            try:
                records = collect(rpc)
                data = packed(records) + b"\n"
                assert len(data) <= 1 << 18
                (root / "order-evidence.json").write_bytes(data)
                (root / "release").mkdir()
                exe = root / "release" / binary.name
                exe.write_bytes(binary.read_bytes())
                exe.chmod(0o700)
                with subprocess.Popen([exe, "52"], **io) as reader:
                    archive = Link(reader, False)
                    try:
                        matched = check(rpc, archive, records)
                    finally:
                        archive.close()
                n = len(records[2])
                measured = [
                    latency(rpc, query(*row)) for row in [(1, 0, 0), (3, n, 64), (3, n - 1, 1), (1, 0, 64)]
                ]
                return {"equal": matched, "ns": measured}
            finally:
                rpc.close()


if __name__ == "__main__":
    from verify import BIN, environment

    print(packed(verify(BIN, environment)).decode())
