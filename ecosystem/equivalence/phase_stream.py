from collections import Counter
import json
import os
from pathlib import Path
from random import Random
from select import select
from statistics import median
from struct import pack
import subprocess
from tempfile import TemporaryDirectory
from time import perf_counter_ns
from phase_codec import encode_frame, frame, header, text, weighted

from boundaries import CONFIG
from check import Channel, environment, wtn
from settlement.pinned import release_pins as pins
from phase_stream_proof import prove
from model import BASE, digest, lower, packed, reference, schema
from offers import sample, score

SPEC = json.loads((BASE / "phase_stream.json").read_bytes())
BINARY = BASE / "target/release/phase_stream"
VERB = {int(i): name.encode() for i, name in SPEC["op"].items()}
N = SPEC["limits"]["positions"]
SIZE = SPEC["limits"]["expanded_utf8"]


def fixture(channel, root):
    events = [e for _, error, _, *batch in CONFIG["history"] if not error for e in batch] + SPEC["fixture"]
    _, (_, wire, _) = lower(channel, schema(), events)
    data = reference(events)
    assert data == bytes(wire)
    status, reply = wtn(root, "add", data)
    assert status == 0 and json.loads(reply) == {"added": len(events)}
    phase = {key: CONFIG["states"][state] for key, state in zip(CONFIG["ids"], CONFIG["history"][-1][2])}
    phase.update(
        {
            "가": "offered",
            "ix": "offered",
            "iy": "offered",
            "o": "open",
            "q": "disputed",
            "t": "doubted",
            "u": "funding",
        }
    )
    status, answer = wtn(root, "snapshot", b"phase_totals\n")
    assert not status and json.loads(answer) == {"day": 21, "counts": dict(Counter(phase.values()))}
    assert set(phase.values()) == set(CONFIG["states"])
    return data, {k.encode(): v for k, v in phase.items()}


def encode(op, groups, space=b" "):
    words = space.join(space.join([name] * weight) for name, weight in groups)
    literal = frame(op, 0, words)
    other = frame(op, 1, weighted(groups))
    choice = encode_frame(op, groups, space)
    assert choice == (other if len(other) < len(literal) else literal)
    return VERB[op] + b" " + words + b"\n", literal, other, choice


def verify_shape(answer, op, segments, phase):
    assert answer["day"] == 21
    if op == 10:
        counts = Counter()
        for name, weight in segments:
            counts[phase.get(name, "missing")] += weight
        assert answer["counts"] == dict(counts)
        return
    symbols = {}
    runs = []
    n = 0
    for name, weight in segments:
        state = phase.get(name)
        code = symbols.setdefault(state, chr(65 + len(symbols)))
        n += weight
        if runs and runs[-1][0] == code:
            runs[-1] = (code, n)
        else:
            runs.append((code, n))
    assert answer["legend"] == {code: state for state, code in symbols.items()}
    compact = op == 13 and n > 10 + 7 * len(runs)
    assert ("ends" in answer) == compact
    if compact:
        assert answer["ends"] == [end for _, end in runs]
        assert answer["codes"] == "".join(code for code, _ in runs)
    else:
        assert answer["codes"] == "".join(symbols[phase.get(name)] * weight for name, weight in segments)


def compare(root, env, code, cases, phase):
    columns = [bytearray(), *(bytearray(header(code)) for _ in range(3))]
    for op, groups, _, sep in cases:
        for column, chunk in zip(columns, encode(op, groups, sep)):
            column.extend(chunk)
    source = [Path(os.environ["WTN"]).resolve(), root, "snapshot", "-"]
    target = [BINARY, "0"]
    commands = list(zip([source, target, target, target], map(bytes, columns)))
    answers = []
    for args, data in commands:
        answers.append(subprocess.check_output(args, input=data, env=env, cwd=root, timeout=30))
    assert len(answers[0].splitlines()) == len(cases)
    for i, (raw, literal, packed_row, selected) in enumerate(zip(*(a.splitlines() for a in answers))):
        assert raw == literal == packed_row == selected, (i, raw[:120], literal[:120], packed_row[:120])
        op, groups, accepted, _ = cases[i]
        if accepted:
            verify_shape(json.loads(raw), op, groups, phase)
        else:
            assert raw == bytes(SPEC["fault"]), (i, raw[:100])
    assert answers[0] == answers[1] == answers[2] == answers[3]
    return commands, answers[0]


def edge_cases(phase):
    valid = []
    for op in VERB:
        valid.extend(
            (op, [(n, 1) for n in [*phase, b"missing", b"o", b"ix"]], True, sep)
            for sep in (b" ", b"\r", b"\t", b"\v", b"\f", "\u3000".encode(), "\u00a0".encode())
        )
        for groups in [
            [(b"o", N)],
            [(b"x" * SIZE, 1)],
            [(b"plain_99?", 3)],
            [(b"ix", 9), (b"iy", 9)],
            [(b"no", 15), (b"id", 100), (b"t", N - 115)],
        ]:
            valid.append((op, groups, True, b" "))
        for groups in [
            [],
            [(b"#", 1)],
            [(b'"', 1)],
            [(b"\x01", 1)],
            [(b"a", N + 1)],
            [(b"b" * (SIZE + 1), 1)],
        ]:
            valid.append((op, groups, False, b" "))
            valid.append((op, [(b"q", 1), (b"e", 1)], True, b" "))
    for k in (1, 2, 3, 7, 416, 4679):
        for n in (10 + 7 * k, 11 + 7 * k):
            if n <= N:
                data = [(b"c" if i % 2 else b"d", 1 if i else n - k + 1) for i in range(k)]
                valid.append((13, data, True, b" "))
    valid.append((13, [(f"absent{i}".encode(), 1) for i in range(N)], True, b" "))
    return valid


def bad_frames(root, env, code):
    run = lambda p: subprocess.run(
        [BINARY, "0"], input=p, env=env, cwd=root, capture_output=True, timeout=15
    )
    start = header(code)
    for payload, error in [
        (b"", 27),
        (start, 27),
        (header(code + [0]), 31),
        (start + frame(9, 0, b"a"), 27),
        (start + frame(10, 3, b""), 27),
        (start + frame(13, 0, b"ab")[:-1], 27),
        (start + pack("<BBI", 10, 0, SPEC["limits"]["frame"] + 1), 4),
    ]:
        r = run(payload)
        assert r.returncode and not r.stdout and json.loads(r.stderr)[:2] == [-1, error]
    _, expected = wtn(root, "snapshot", b"phase_counts a b\n")
    for data in [
        pack("<II", 0, 1) + b"a",
        pack("<II", 2**32 - 1, 1) + b"b",
        b"\0",
        pack("<II", 2, 7) + b"abc",
        pack("<II", 1, 3) + b"a b",
    ]:
        r = run(start + frame(10, 1, data) + frame(10, 0, b"a b"))
        assert r.returncode == 0 and r.stdout == bytes(SPEC["fault"]) + b"\n" + expected
    status, expected = wtn(root, "snapshot", b"phase_runs \xff\nphase_counts a b\n")
    r = run(start + frame(13, 0, b"\xff") + frame(10, 0, b"a b"))
    assert status == r.returncode == 0 and r.stdout == expected
    return 13


def generate(seed, positions, bands, frames, phase):
    rng = Random(seed)
    names = [*phase, b"missing", b"other"]
    for i in range(frames):
        if not bands:
            count = SPEC["mixed"][i % len(SPEC["mixed"])]
        else:
            count = bands
        cuts = (
            [0, *sorted(rng.sample(range(1, positions), count - 1)), positions]
            if count < positions
            else range(positions + 1)
        )
        groups = []
        last = None
        for start, end in zip(cuts, cuts[1:]):
            name = rng.choice(names)
            while name == last:
                name = rng.choice(names)
            groups.append((name, end - start))
            last = name
        yield (11 if i % 7 == 0 else 13 if i % 2 else 10), groups, True, b" "


def measure(root, env, commands, expected):
    result = {"bytes": [len(body) for _, body in commands], "output": [len(expected), digest(expected)]}
    for metric, field, peak in [("ns", "runs", False), ("rss", "rss_runs", True)]:
        samples = [[] for _ in commands]
        for trial in range(SPEC["clock"][field]):
            for offset in range(len(commands)):
                key = (trial + offset) % len(commands)
                command, data = commands[key]
                samples[key].append(sample(root, command, data, env, expected, peak))
        values = list(map(median, samples))
        result[metric] = [score(values[0], v, 1000) for v in values[1:]]
        result[metric + "_samples"] = samples
    return result


def end_to_end(root, env, commands, expected, cases, code):
    samples = [[], []]
    sources = [commands[0], commands[-1]]
    for i in range(SPEC["clock"]["runs"]):
        for side in [i % 2, 1 - i % 2]:
            args, wire = sources[side]
            start = perf_counter_ns()
            if side == 0:
                data = b"".join(VERB[op] + b" " + text(segments) + b"\n" for op, segments, _, _ in cases)
            else:
                data = header(code) + b"".join(encode_frame(op, segments) for op, segments, _, _ in cases)
            result = subprocess.run(
                args, env=env, cwd=root, input=data, capture_output=True, check=True, timeout=30
            )
            samples[side].append(perf_counter_ns() - start)
            assert data == wire and result.stdout == expected and not result.stderr
    return [score(*map(median, samples), 1000), samples]


def snapshot(root, env, code, ledger):
    def ask(p, data):
        p.stdin.write(data)
        p.stdin.flush()
        assert select([p.stdout], [], [], 10)[0]
        answer = p.stdout.readline()
        assert answer
        return answer

    source = [Path(os.environ["WTN"]).resolve(), root, "snapshot", "-"]
    target = [BINARY, "0"]
    raw, dense, compressed, _ = encode(13, [(b"ix", 70), (b"iy", 30)])
    config = dict(cwd=root, env=env, stdin=subprocess.PIPE, stdout=subprocess.PIPE)
    with subprocess.Popen(source, **config) as w, subprocess.Popen(target, **config) as z:
        try:
            before = ask(w, raw)
            assert ask(z, header(code) + compressed) == before
            assert json.loads(before) == {
                "codes": "A",
                "ends": [100],
                "day": 21,
                "legend": {"A": "offered"},
            }
            delta = b"cancel ix p\n"
            assert wtn(root, "add", delta)[0] == 0
            assert ask(z, dense) == ask(w, raw) == before
        finally:
            for proc in [w, z]:
                proc.stdin.close()
                assert proc.wait(timeout=15) == 0
    after = subprocess.check_output(source, input=raw, env=env, cwd=root)
    assert subprocess.check_output(target, input=header(code) + compressed, env=env, cwd=root) == after
    assert json.loads(after) == {
        "codes": "AB",
        "ends": [70, 100],
        "day": 21,
        "legend": {"A": "cancelled", "B": "offered"},
    }
    assert (root / "market.deals").read_bytes() == ledger + delta
    return [digest(before), digest(after), digest(ledger + delta)]


def run(channel):
    _, code, arity, reads, effects, _ = channel(19, SPEC["job"])
    assert arity == 6 and not reads and not effects and code == SPEC["code"]
    checks = prove(channel, code, SPEC["job"])
    with TemporaryDirectory() as d:
        root = Path(d).resolve()
        env = environment(root)
        log, phase = fixture(channel, root)
        cases = edge_cases(phase)
        _, rows = compare(root, env, code, cases, phase)
        faults = bad_frames(root, env, code)
        reports = []
        for trial in SPEC["work"]:
            generated = list(generate(*trial, phase))
            cmds, expected = compare(root, env, code, generated, phase)
            report = measure(root, env, cmds, expected)
            report["encode_run_ns"] = end_to_end(root, env, cmds, expected, generated, code)
            report["requests"] = score(1, 1, 100)
            report["trial"] = trial
            reports.append(report)
        assert (root / "market.deals").read_bytes() == log
        versions = snapshot(root, env, code, log)
    report = {
        "snapshot": versions,
        "cases": [len(cases), sum(not c[2] for c in cases), faults, digest(rows)],
        "ledger": digest(log),
        "work": reports,
        "proof": checks,
    }
    expected = json.loads((BASE / "phase_stream.expected.json").read_bytes())
    for key in ["cases", "ledger", "snapshot"]:
        assert report[key] == expected[key]
    assert [[r["trial"], r["bytes"], r["output"]] for r in reports] == expected["work"]
    for row in reports:
        _, dense, spans, selected = row["bytes"]
        assert selected <= min(dense, spans)
        if row["trial"][2] == 0:
            assert selected < min(dense, spans)
    return report


if __name__ == "__main__":
    pins()
    with Channel(os.environ["ZYME"]) as channel:
        print(packed(run(channel)).decode())
