from concurrent.futures import ThreadPoolExecutor
from hashlib import sha256
import json
import subprocess
from common import ALL, BRIDGE, EMPTY, WTN, commands, environment, ledger


def add(mode, root, rev=bytes(EMPTY), scope=ALL):
    return [BRIDGE, str(mode), root, rev.hex(), *map(str, scope)]


def read(mode, root):
    return [BRIDGE, str(mode), root]


def digest(*packets):
    return [[len(packet), sha256(packet).hexdigest()] for packet in packets]


def verify(root):
    ref, a, b = (root / s for s in ("wtn", "70", "72"))
    for folder in (ref, a, b):
        folder.mkdir()
        ledger(folder).touch()
    env = environment(root)
    lanes = [(70, a), (72, b)]
    tested = [0, 0, 0, 0, 0]
    history = b""
    lookups = commands(f"balance a{i}" for i in [65535, 0, 64, 0, 65535, 63, 65535, 1, 17, 64, 0, 0])

    def run(args, data):
        return subprocess.run(args, input=data, capture_output=True, env=env, timeout=20)

    def reject(args, data, code):
        p = run(args, data)
        assert p.returncode == 1 and not p.stdout and json.loads(p.stderr)[:2] == [-1, code], p
        assert ledger(args[2]).read_bytes() == history
        tested[3] += 1

    def snapshot():
        expected = subprocess.check_output([WTN, ref, "snapshot", "-"], input=lookups, env=env)
        assert len(expected.splitlines()) == len(lookups.splitlines())
        for mode, directory in lanes:
            assert subprocess.check_output(read(mode + 1, directory), input=lookups, env=env) == expected
            assert ledger(directory).read_bytes() == history
        tested[2] += len(lookups.splitlines())

    def submit(items, ok):
        nonlocal history
        request = commands(items)
        response = run([WTN, ref, "add", "-"], request)
        prev = sha256(history).digest()
        if ok:
            assert response.returncode == 0 and json.loads(response.stdout) == {"added": len(items)}, response
            history += request
        else:
            assert response.returncode != 0 and b"refused" in response.stdout + response.stderr, response
        assert ledger(ref).read_bytes() == history
        for mode, directory in lanes:
            args = add(mode, directory, prev)
            if ok:
                assert subprocess.check_output(args, input=request, env=env) == response.stdout
                assert ledger(directory).read_bytes() == history
                reject(args, request, 19)
            else:
                reject(args, request, 7)
        tested[int(not ok)] += 1
        snapshot()

    snapshot()
    submit(["grant a64 18", "deposit a0 100", "deposit a65535 1000000000",
            "grant a65535 1000000000", "pay a0 a64 3"], True)
    submit(["deposit a0 1", "withdraw a0 99999", "grant a0 3"], False)
    submit(["offer c0 a64 17", "offer c65535 a0 2"], True)
    submit(["cancel c0 a0"], False)
    submit(["cancel c0 a64", "offer c0 a0 2"], False)
    submit(["withdraw a0 2", "cancel c65535 a0", "cancel c0 a64"], True)
    submit(["deposit a0 1000000000"] * 6, True)
    submit([f"offer c{i} a0 2" for i in range(1, 60)], True)
    submit([f"cancel c{i} a0" for i in range(1, 60)], True)
    rev = sha256(history).digest()
    for mode, directory in lanes:
        for data, code in [(b"", 4), (b"deposit a0 1", 13), (b"deposit a01 4\n", 27),
                           (b"grant a0 1\n\n", 27), (b"pay a0 a1 3 # new\n", 27),
                           (b"grant a65536 5\n", 27), (b"deposit  a0 5\n", 27),
                           (b"deposit a0 1\r\n", 27), (b"grant a0 1\n" * 65537, 4),
                           (b"grant a0 1\n" * (65536 * 5), 4), (b"grant a0 2\n\xff\n", 13)]:
            reject(add(mode, directory, rev), data, code)
        for data, code in [(b"", 4), (b"balance a0", 27), (b"balance a00\n", 27),
                           (lookups + b"#\n", 27), (b"balance a65536\n", 27),
                           (b"balance a0\n" * 65537, 4), (b"balance a65535\njunk", 27)]:
            reject(read(mode + 1, directory), data, code)
        reject(add(mode, directory, rev, ()), b"deposit a0 4\n", 27)
        reject(add(mode, directory, rev[:-1]), b"deposit a0 4\n", 27)
        for index, bound in [(0, 3), (2, 0), (6, 0), (7, 6), (8, 3), (9, 1)]:
            scope = list(ALL)
            scope[index] = bound
            reject(add(mode, directory, rev, scope), b"deposit a1 4\npay a1 a2 3\n", 18)
        reject(add(mode, directory, rev, (*ALL[:4], 1, *ALL[5:])), b"offer c61 a0 2\n", 18)
    for cmd in [b"season\n", b"deposit alias 12\n"]:
        response = subprocess.check_output([WTN, ref, "add", "-"], input=cmd, env=env)
        assert json.loads(response) == {"added": 1}
        history += cmd
        for mode, directory in lanes:
            ledger(directory).write_bytes(history)
            reject(add(mode, directory, sha256(history).digest()), b"deposit a0 1\n", 26)
        snapshot()
    history = b"key x\n"
    for mode, directory in lanes:
        ledger(directory).write_bytes(history)
        reject(add(mode, directory, sha256(history).digest()), b"deposit a0 1\n", 18)
    history = b""
    ledger(a).write_bytes(history)
    batch = b"deposit a0 1\ngrant a1 2\n"
    with ThreadPoolExecutor(max_workers=2) as pool:
        results = list(pool.map(lambda m: run(add(m, a), batch), [70, 72]))
    assert sorted(p.returncode for p in results) == [0, 1]
    assert json.loads(next(p.stderr for p in results if p.returncode)) == [-1, 19, 0]
    assert next(p.stdout for p in results if not p.returncode) == b'{"added":2}\n'
    assert ledger(a).read_bytes() == batch
    tested[4] += 1
    return tested
