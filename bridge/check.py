from common import (
    ALL,
    EMPTY,
    BRIDGE,
    block,
    balances,
    compact,
    ROOT,
    WTN,
    argv,
    balance,
    commands,
    encode,
    environment,
    ledger,
    program,
    split,
    statements,
    zyme,
)
from concurrent.futures import ThreadPoolExecutor
from contextlib import contextmanager
from hashlib import sha256
import json
import os
from pathlib import Path
from random import Random
import subprocess
import tape
import matched
import held
from tempfile import TemporaryDirectory


def wtn(directory, action, lines):
    return subprocess.check_output([WTN, directory, action, "-"], input=commands(lines), env=environment(directory))


def snapshot(directory, lines):
    return [json.loads(r) for r in wtn(directory, "snapshot", lines).splitlines()]


@contextmanager
def host(directory, scope=ALL):
    with subprocess.Popen(argv(directory, scope), stdin=subprocess.PIPE, stdout=subprocess.PIPE) as p:
        def send(frame):
            p.stdin.write(frame if isinstance(frame, bytes) else encode(frame))
            p.stdin.flush()
            return json.loads(p.stdout.readline())

        try:
            yield send
        finally:
            p.stdin.close()
            assert p.wait(timeout=15) == 0


def mixed():
    random = Random(736571)
    events = json.loads((ROOT / "cases.json").read_bytes())
    accounts = [*range(32), 65535]
    claims = [*range(129), 65535]
    events.extend([2, who, 0, 400] for who in accounts)
    for i in range(4096):
        op = random.randrange(8)
        who = random.choice(accounts)
        arg = random.choice(claims) if op in (1, 5, 6) else random.choice(accounts) if op == 7 else 0
        n = random.randrange(106) if op in (2, 3, 4, 5, 7) else 0
        events.append([op, who, arg, n])
        if op == 5 and i % 4 == 0:
            events.append([6, who, arg, 0])
    queries = [[0, who, 0, 0] for who in accounts] + [[1, 0, c, 0] for c in claims]
    return events, queries


def validate(directory, queries, receipts, issued):
    query = [f"balance a{a}" if op == 0 else f"claim c{c}" for op, a, c, _ in queries]
    answers = snapshot(directory, [*query, "audit"])
    assert len(answers) == len(queries) + 1 == len(receipts) + 1
    people = held = 0
    for (op, who, arg, _), answer, row in zip(queries, answers, receipts):
        assert row[0] == 1
        if op == 0:
            assert answer["who"] == f"a{who}" and balance(answer) == row[1:3]
            people += answer["has"]
        elif "error" in answer:
            assert answer == {"error": "no_claim", "name": f"c{arg}"}
            assert row[3:6] == [0, 0, 0]
        else:
            assert answer["claim"] == f"c{arg}"
            reward = answer["reward"]
            if isinstance(reward, dict):
                purse = [reward["free"] or 0, reward["earned"] or 0]
            else:
                purse = [0, reward or 0]
            assert row[3:6] == [{"offered": 1, "cancelled": 2}[answer["phase"]], *purse]
            held += sum(purse)
    fees_free, fees_earned, withdrawn = receipts[-1][8:]
    assert answers[-1] == {
        "adds_up": True,
        "issued": issued,
        "places": {"expired": 0, "fees": fees_free + fees_earned, "held": held, "people": people, "withdrawn": withdrawn},
    }
    return answers


def compare(root, source):
    events, queries = mixed()
    model = zyme([38, events + queries])
    assert len(model) == len(events) + len(queries)
    rows, reads = model[:len(events)], model[len(events):]
    accepted = [e for e, row in zip(events, rows) if row[0] and e[0] > 1]
    debit = sum(e[3] for e in accepted)
    issued = sum(e[3] for e in accepted if e[0] in (2, 3))
    total, _, writes = ALL[-3:]
    block = list(statements(accepted))
    data = commands(block)
    rev = list(sha256(data).digest())
    reference = root / "ref"
    reference.mkdir()
    assert json.loads(wtn(reference, "add", block)) == {"added": len(block)}
    assert ledger(reference).read_bytes() == data
    expected = validate(reference, queries, reads, issued)
    for tag, payload in (("raw", [events]), ("compiled", [source, split(events)])):
        directory = root / tag
        directory.mkdir()
        with host(directory) as ask:
            assert ask([]) == [255, 5, json.loads((ROOT / "protocol.json").read_bytes())]
            assert ask([0]) == [0, EMPTY, total, writes, 0, 0, []]
            assert ask([1, EMPTY, *payload]) == [1, EMPTY, total, writes, debit, len(block), rows]
            assert ledger(directory).read_bytes() == b""
            assert ask([3, EMPTY, *payload]) == [3, rev, total - debit, writes - len(block), debit, len(block), rows]
            assert ask([3, EMPTY, *payload]) == [-1, 19, 0]
            assert ask([0, queries]) == [0, rev, total - debit, writes - len(block), 0, 0, reads]
            assert ledger(directory).read_bytes() == data
        with host(directory, None) as ask:
            assert ask([0, queries]) == [0, rev, 0, 0, 0, 0, reads]
            assert ask([3, rev, [[2, 0, 0, 1]]]) == [-1, 18, 0]
        assert validate(directory, queries, reads, issued) == expected
        assert ledger(directory).read_bytes() == data
    return {
        "events": len(events),
        "accepted": len(block),
        "rejected": sum(1 - row[0] for row in rows),
        "queries": len(queries),
        "bytes": len(data),
        "revision": rev,
    }


def authority(root, source):
    scope = [247, 2, 3, 8, 9, 4, 5, 30, 20, 3]
    valid = [2, 2, 0, 20]
    rejected = [
        [0, 4, 0, 0], [1, 2, 10, 0], [2, 4, 0, 1], [2, 2, 0, 21], [3, 2, 0, 1],
        [5, 2, 7, 2], [6, 2, 7, 0], [7, 2, 6, 2], [2, 2, 0, 11],
    ]
    with host(root, scope) as ask:
        status = ask([0])
        for event in rejected:
            assert ask([3, EMPTY, [valid, event]]) == [-1, 18, 1]
            assert ask([1, EMPTY, source, split([valid, event])]) == [-1, 18, 1]
            assert ask([0]) == status
        assert ask([3, EMPTY, 8, [[8, 3, 8, 8]]]) == [-1, 18, 0]
        assert ask([0, [valid]]) == [-1, 18, 0]
        assert ask([3, EMPTY, [[2, 2, 0, 1]] * 4]) == [-1, 18, 3]
        assert ledger(root).read_bytes() == b""
        events = [valid, [5, 2, 8, 6], [6, 3, 8, 0]]
        result = ask([3, EMPTY, events])
        assert result[2:] == [4, 1, 26, 2, zyme([38, events])]
        rev = result[1]
        assert ask([3, rev, [[7, 2, 4, 5]]]) == [-1, 18, 0]
        assert ask([3, rev, [[6, 2, 8, 0], [7, 2, 4, 2]]]) == [-1, 18, 1]
        assert ask([3, rev, [[4, 2, 0, 19]]]) == [3, rev, 4, 1, 0, 0, [[0] * 11]]
        receipt = ask([3, rev, [[6, 2, 8, 0]]])
        assert receipt[2:] == [4, 0, 0, 1, [[1, 0, 20, 2, 0, 0, 0, 0, 0, 0, 0]]]
        assert ask([3, receipt[1], [[2, 2, 0, 1]]]) == [-1, 18, 0]
        assert ledger(root).read_bytes() == commands(statements(events[:2] + [[6, 2, 8, 0]]))


def extension(root):
    events = [[2, 0, 0, 100], [2, 1, 0, 100], [5, 0, 4, 10]]
    claim = [8, 1, 4, 40]
    with host(root) as ask:
        first = ask([3, EMPTY, events + [claim]])
        assert first[-1] == zyme([38, events + [claim]])
        tail = [[8, 1, 4, 39], claim, claim, [6, 0, 4, 0]]
        opened = [1, 0, 60, 3, 0, 10, 0, 0, 0, 0, 0]
        second = ask([3, first[1], 8, tail])
        assert second[4:] == [40, 1, [[0] * 11, opened, [0] * 11, [0] * 11]]
        assert ask([0, 8, [[1, 1, 4, 0]]])[-1] == [opened]
        assert ask([0, [[1, 1, 4, 0]]])[-1] == [[0] * 11]
        assert ledger(root).read_bytes() == commands(statements(events + [claim]))
    result, audit = snapshot(root, ["claim c4", "audit"])
    assert [result["phase"], result["by"], result["bond"]] == ["open", "a1", 40]
    assert audit["adds_up"] and audit["places"]["held"] == 50


def streaming(root):
    events = [[2, 0, 0, 100], [2, 1, 0, 100], [5, 0, 4, 10]]
    queries = [[1, 1, 4, 0], [0, 0, 0, 0], [2, 0, 0, 0], [0, 65536, 0, 0]]
    with host(root) as write:
        assert write([0])[1] == EMPTY
        with host(root, None) as read:
            assert read([0]) == [0, EMPTY, 0, 0, 0, 0, []]
            for change in [events, [[8, 1, 4, 40]], [[3, 0, 0, 1]]]:
                rev = write([0])[1]
                committed = write([3, rev, 8, change])
                assert committed[0] == 3 and committed[5] == len(change)
                saved = ledger(root).read_bytes()
                assert list(sha256(saved).digest()) == committed[1]
                for body in [[queries], [8, queries], [queries]]:
                    frame = [0, *body]
                    expect = write(frame)
                    assert expect[:2] == [0, committed[1]]
                    expect[2:4] = [0, 0]
                    assert read(frame) == expect
                    assert read([0, [queries[0], events[0]]]) == [-1, 18, 1]
                assert ledger(root).read_bytes() == saved


def replay(root):
    base = root / "base"
    native = root / "native"
    base.mkdir()
    native.mkdir()
    rng = Random(37191)
    keys = [0, 1, 63, 64, 65, 127, 255, 256, 65535]
    total = 0
    with host(base) as run, host(native) as reference:
        rev = EMPTY
        for batch in range(32):
            events = []
            for j in range(12):
                a, b = rng.sample(keys, 2)
                c = batch * 12 + j
                events.extend([
                    [3, a, 0, 10**9], [2, a, 0, 10**9], [4, a, 0, 14],
                    [5, a, c, 120], [1, b, c, 0], [6, b, c, 0], [7, a, b, 121],
                    [6, a, c, 0], [6, a, c, 0], [5, b, c, 11], [0, b, 0, 0],
                    [1, a, c, 0], [2, 65536, 0, 1], [9, 0, 0, 0],
                ])
            for mode in (1, 3):
                answer = run([mode, rev, events])
                assert answer == reference([mode, rev, 8, events])
                assert answer[0] == mode and answer[5] == 72
                assert ledger(base).read_bytes() == ledger(native).read_bytes()
                if mode == 1:
                    assert answer[1] == rev
                else:
                    assert answer[1] != rev and run([mode, rev, events]) == [-1, 19, 0]
                    rev = answer[1]
            total += len(events)
        for directory in (base, native):
            assert json.loads(wtn(directory, "add", ["season", "deposit alias 11", "pay alias a0 9"])) == {"added": 3}
        rev = reference([0])[1]
        tail = [[3, 65535, 0, 1], [0, 0, 0, 0]]
        answer = run([3, rev, tail])
        assert answer[0] == 3 and answer == reference([3, rev, 8, tail])
        assert ledger(base).read_bytes() == ledger(native).read_bytes()
    return [32, total]


def race(root):
    event = [[2, 0, 0, 17]]
    with host(root) as a, host(root) as b:
        assert a([0]) == b([0])
        with ThreadPoolExecutor(max_workers=2) as pool:
            futures = [pool.submit(ask, [3, EMPTY, event]) for ask in (a, b)]
            loser, winner = sorted(f.result() for f in futures)
        assert loser == [-1, 19, 0] and winner[-1] == zyme([38, event])
        assert ledger(root).read_bytes() == b"deposit a0 17\n"
        assert json.loads(wtn(root, "add", ["deposit a0 3"])) == {"added": 1}
        assert a([3, winner[1], event]) == b([1, winner[1], event]) == [-1, 19, 0]
        rev = b([0])[1]
        assert rev == list(sha256(ledger(root).read_bytes()).digest())
        assert b([3, rev, event])[-1][0][2] == 37
        assert a([0, [[0, 0, 0, 0]]])[-1][0][2] == 37
        assert ledger(root).read_bytes() == b"deposit a0 17\ndeposit a0 3\ndeposit a0 17\n"


def decisions(root):
    candidates = json.loads((ROOT / "cases.json").read_bytes())
    events = [e for e in candidates if 2 <= e[0] <= 7 and e[1] <= 65535 and e[2] <= 65535
              and (e[0] >= 5 or e[2] == 0) and (e[0] != 6 or e[3] == 0)]
    rows = zyme([38, events])
    accepted = 0
    with host(root) as ask:
        for evt, row in zip(events, rows):
            before = ask([0])[1]
            assert ask([1, before, [evt]])[-1] == [row]
            proc = subprocess.run([WTN, root, "add", "-"], input=commands(statements([evt])),
                                  env=environment(root), capture_output=True)
            result = json.loads(proc.stdout)
            assert proc.returncode == 1 - row[0], (evt, result)
            if row[0]:
                assert result == {"added": 1}
                accepted += 1
            else:
                assert result["error"] == "refused"
            assert (ask([0])[1] != before) == bool(row[0])
    return [accepted, len(events) - accepted]


def malformed(root, source):
    event = [2, 0, 0, 1]
    row = split([event])[0]
    invalid = [
        b"x\n", {}, [38, [event]], [3, [0], [event]], [3, EMPTY + [0], [event]], [3, EMPTY, []],
        [3, EMPTY, [event, "grant a1 2\n"]], [3, EMPTY, [[2, 0, 0, True]]], [3, EMPTY, [[2, 1, 0, -1]]],
        [3, EMPTY, [[2, 0, 0, 1 << 64]]], [3, EMPTY, [event + [0]]], [3, EMPTY, [event] * 65537],
        [3, EMPTY, 7, [event]], [3, EMPTY, source, [row, row[:-1]]], [3, EMPTY, source, [row, [2, 0, 0, 1, "1"]]],
        [3, EMPTY, source, [row, [2, 0, 0, (1 << 64) - 1, 1]]], [3, EMPTY, [10, 0, 48], [[1]]],
        [3, EMPTY, [2, 2, 97, 48, 16, 48], [[]]], [3, EMPTY, [257], [[]]],
        [3, EMPTY, [0] * 65536, [[]]], [3, EMPTY, source + [255], [row]],
    ]
    with host(root) as ask:
        before = ask([0])
        for i, frame in enumerate(invalid):
            assert ask(frame)[0] == -1, i
        assert ask([0]) == before and not ledger(root).read_bytes()
        constant = zyme([19, [1, 0, [], [[1, 2], [1, 0], [1, 1], [48, 0], [48, 1], [48, 1], [48, 2]]]])
        assert ask([3, EMPTY, constant, [[], []]])[-1] == zyme([38, [event] * 2])
        reads = [[0, 0, 0, 0]] * 65536
        assert ask([0, reads])[-1] == [[1, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0]] * len(reads)
    return len(invalid)


def filesystem(root):
    original = root / "original"
    original.write_bytes(b"deposit a0 123\n")
    path = ledger(root)
    missing = subprocess.run(argv(root, None), input=encode([0]), capture_output=True)
    assert missing.returncode == 1 and not missing.stdout and json.loads(missing.stderr) == [-1, 11, 0]
    assert not path.exists()
    for link in (os.link, os.symlink):
        link(original, path)
        result = subprocess.run(argv(root), input=encode([0]), capture_output=True)
        assert result.returncode != 0 and json.loads(result.stderr) == [-1, 18, 0]
        path.unlink()
    with host(root) as ask:
        assert ask([0])[1] == EMPTY
        path.rename(root / "old")
        path.touch()
        assert ask([3, EMPTY, [[2, 0, 0, 1]]]) == [-1, 18, 0]
    for data, code in [(b"deposit a0 12", 10), (b"key invalid\n", 18), (b"unknown\n", 10)]:
        path.write_bytes(data)
        with host(root) as ask:
            assert ask([3, EMPTY, [[2, 0, 0, 1]]]) == [-1, code, 0]
        assert path.read_bytes() == data
    assert original.read_bytes() == b"deposit a0 123\n"


def binary(root, projected=False):
    source = program()
    events = [[2, 0, 0, 90], [3, 0, 0, 20], [5, 0, 8, 22], [6, 0, 8, 0], [7, 0, 1, 21], [4, 0, 0, 4]]
    data = block(events, source)
    b = compact(root, project=projected)
    cmd = [BRIDGE, "7" if projected else "5", root]

    def reject(args, packet, expected):
        before = ledger(root).read_bytes() if ledger(root).exists() else b""
        proc = subprocess.run(args, input=packet, capture_output=True)
        assert proc.returncode and not proc.stdout and json.loads(proc.stderr)[:2] == [-1, expected], proc
        assert ledger(root).read_bytes() == before

    reject(b, data[:-1], 9)
    reject(b, data + b"x", 13)
    reject(compact(root, (4, *ALL[1:]), projected), data, 18)
    reject(compact(root, (*ALL[:-3], 10, 1000, 1000), projected), data, 18)
    reject(b, block([[2, 0, 0, 7], [4, 0, 0, 8]], source), 7)
    reject(b, block([[5, 1, 2, 5], [6, 0, 2, 0]], source), 18)
    reject(b, block([[2, 0, 0, 0]], source), 27)
    reject(b, block([[6, 0, 2, 0]], source), 18)
    reject(b, block(events, [10,0,48]), 26)
    ok = subprocess.check_output(b, input=data)
    assert len(ok) == 64 and ledger(root).read_bytes() == commands(statements(events))
    reject(b, data, 19)
    reads = [[0, i, 0, 0] for i in [0, 1, 65535]]
    reject(cmd, balances(reads) + b"x", 13)
    reply = subprocess.check_output(cmd, input=balances(reads))
    from struct import pack
    assert reply == ok[:32] + b"".join(pack("<2Q", *r[1:3]) for r in zyme([38, events + reads])[-3:])
    tail = [[4, 0, 0, 7]]
    assert subprocess.check_output(b, input=block(tail, source, ok[:32]))[:32] == sha256(commands(statements(events + tail))).digest()
    return [11, len(events) + 1, len(reads)]


def projected(root):
    result = binary(root, True)
    assert json.loads(wtn(root, "add", ["season", "deposit alias 11", "pay alias a0 9"])) == {"added": 3}
    ids = balances([[0, i, 0, 0] for i in [0, 1, 7, 65535]])
    read = lambda mode: subprocess.check_output([BRIDGE, mode, root], input=ids)
    before = read("5")
    assert before == read("7")
    cmd = compact(root, project=True)
    batch = block([[2, 7, 0, 41]], program(), before[:32])
    rev = subprocess.check_output(cmd, input=batch)[:32]
    assert read("5") == read("7") and rev == sha256(ledger(root).read_bytes()).digest()
    assert snapshot(root, ["balance a7"])[0]["has"] == 41
    return result


def main():
    source = program()
    with TemporaryDirectory() as d:
        root = Path(d)
        report = compare(root, source)
        directory = root / "tape"
        directory.mkdir()
        report["tape"] = tape.verify(directory)
        directory = root / "matched"
        directory.mkdir()
        report["matched"] = matched.verify(directory)
        directory = root / "held"
        directory.mkdir()
        report["held"] = held.verify(directory)
        for test in (authority, extension, streaming, replay, race, decisions, malformed, filesystem, binary, projected):
            directory = root / test.__name__
            directory.mkdir()
            result = test(directory, source) if test in (authority, malformed) else test(directory)
            report[test.__name__] = 1 if result is None else result
        print(json.dumps(report, separators=(",", ":")))


if __name__ == "__main__":
    main()
