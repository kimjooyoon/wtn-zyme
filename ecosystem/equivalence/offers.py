import json
from pathlib import Path
from select import select
from statistics import median
import subprocess
import sys
from tempfile import TemporaryDirectory
from time import perf_counter_ns

from model import BASE, digest, packed

SPEC = json.loads((BASE / "offers.json").read_bytes())
PROGRAM = BASE / "target/release/zyme-offers"


def setup(root, count, env):
    amounts = {f"c{i}": 2 + ((i * 211 + 97) % 997) for i in range(count)}
    lines = ["deposit p 40000000", "grant p 4501", *(f"offer {name} p {n}" for name, n in amounts.items())]
    packet = ("\n".join(lines) + "\n").encode()
    reply = subprocess.check_output([env["WTN"], root, "add", "-"], env=env, input=packet)
    assert json.loads(reply) == {"added": len(lines)}
    assert (root / "market.deals").read_bytes() == packet
    return packet, sorted(amounts.items(), key=lambda item: (-item[1], item[0]))


def amount(row):
    reward = row["reward"]
    return reward if type(reward) is int else (reward["earned"] or 0) + reward["free"]


def trace(channel, code, command, env, limit, floor, expected):
    requests, replies = [], []
    cursor = "offers"
    seen = 0
    with subprocess.Popen(command, env=env, stdin=subprocess.PIPE, stdout=subprocess.PIPE) as proc:
        try:
            for i in range(1, limit + 1):
                query = (cursor + "\n").encode()
                assert query not in requests
                requests.append(query)
                proc.stdin.write(query)
                proc.stdin.flush()
                assert select([proc.stdout], [], [], 15)[0]
                response = proc.stdout.readline()
                replies.append(response)
                rows = json.loads(response)
                cursor = rows.pop()["more"] if rows and "more" in rows[-1] else None
                assert all(r["phase"] == "offered" for r in rows)
                entries = [(r["claim"], amount(r)) for r in rows]
                assert entries == expected[seen : seen + SPEC["page"]]
                seen += len(entries)
                assert (cursor is not None) == (seen < len(expected))
                last = entries[-1][1] if entries else 0
                args = [i + 1, limit, int(cursor is not None), last, floor]
                advance = cursor is not None and i < limit and last >= floor
                assert channel(34, code, args, [])[3] == [1, [[5, advance]]]
                if not advance:
                    break
        finally:
            proc.stdin.close()
            assert proc.wait(timeout=15) == 0
    return b"".join(requests), b"".join(replies), len(requests), seen


def sample(root, command, data, env, expected, peak):
    if peak:
        options = ["-l"] if sys.platform == "darwin" else ["-f", "%M"]
        command = ["/usr/bin/time", *options, *command]
    start = perf_counter_ns()
    proc = subprocess.run(
        command, cwd=root, env=env, input=data, capture_output=True, check=True, timeout=30
    )
    elapsed = perf_counter_ns() - start
    assert proc.stdout == expected
    if not peak:
        assert not proc.stderr
        return elapsed
    if sys.platform == "darwin":
        return int(
            next(s.split()[0] for s in proc.stderr.splitlines() if b"maximum resident set size" in s)
        )
    return int(proc.stderr.splitlines()[-1]) * 1024


def score(a, b, goal):
    assert a > 0 and b > 0
    return [a, b, goal, a >= goal * b]


def measure(root, commands, env, output, calls):
    report = {"adaptive": score(calls, 1, 100), "static": score(1, 1, 100)}
    for key, repetitions, peak in (("ns", "runs", False), ("rss", "rss_runs", True)):
        series = [[], []]
        for trial in range(SPEC["clock"][repetitions]):
            for side in (trial % 2, 1 - trial % 2):
                command, packet = commands[side]
                series[side].append(sample(root, command, packet, env, output, peak))
        report[key] = score(*map(median, series), 1000)
        report[key + "_samples"] = series
    report["bytes"] = [len(packet) for _, packet in commands] + [len(output)]
    assert report["adaptive"][3]
    return report


def scan(channel, environment):
    _, code, arity, reads, effects, _ = channel(19, SPEC["job"])
    assert (arity, reads, effects) == (5, [], 0)
    reports = []
    for count, cap, floor in [*SPEC["cases"], SPEC["work"]]:
        with TemporaryDirectory() as d:
            root = Path(d).resolve()
            env = environment(root)
            env["WTN"] = str(Path(env["WTN"]).resolve())
            source = [env["WTN"], root, "snapshot", "-"]
            target = [PROGRAM, "0"]
            original, entries = setup(root, count, env)
            queries, output, calls, seen = trace(channel, code, source, env, cap, floor, entries)
            packet = packed([1, code, cap, floor]) + b"\n"
            reply = subprocess.check_output(target, cwd=root, env=env, input=packet)
            assert reply == output and calls == len(reply.splitlines())
            if count == 0:
                bad = [
                    [1, code, 0, 0],
                    [1, code, 2049, 0],
                    [1, [10, 0, 48], 1, 0],
                    [1, [18, 48], 1, 0],
                    [1, code, 1, -1],
                ]
                for frame in bad:
                    p = subprocess.run(target, cwd=root, env=env, input=packed(frame), capture_output=True)
                    assert p.returncode and not p.stdout
            if [count, cap, floor] == SPEC["work"]:
                stats = measure(root, [(source, queries), (target, packet)], env, output, calls)
            assert (root / "market.deals").read_bytes() == original
            reports.append([count, calls, seen, digest(output)])
    assert reports == SPEC["expected"]
    return {"cases": reports, "metrics": stats, "program": code}
