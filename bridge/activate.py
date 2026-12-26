import json
import subprocess
import sys
from contextlib import contextmanager
from copy import deepcopy
from hashlib import sha256
from pathlib import Path
from tempfile import TemporaryDirectory

from common import ALL, BRIDGE, EMPTY, ZYME, encode, ledger
from check import snapshot, wtn

sys.path.insert(0, "proof")
from extension import call, reference


@contextmanager
def process(*args):
    with subprocess.Popen(args, stdin=subprocess.PIPE, stdout=subprocess.PIPE) as p:
        try:
            yield lambda *frame: call(p, *frame)
        finally:
            p.stdin.close()
            assert p.wait(timeout=20) == 0


def digest(frame):
    return sha256(encode(frame).rstrip()).hexdigest()


def generate(inputs):
    with process(ZYME, "14") as ask:
        learned = ask(48, reference, [[0, 3], [4, 0]], [], [32, 37], 4096)
        assert learned[:2] == [48, 1] and learned[2][0][1] is not None
        first = learned[3]
        twice = [1, 0, [first[2]], [[10, 0], [10, 1], [12, 0, 0, 1], [32, 2, 2], [48, 3]]]
        proposal = [1, [1, 1], 1, 0, [first[2]], [[12, 0, 1, 0], [1, 2], [34, 2, 3]], [[[1, 4], [], 8]]]
        second = ask(47, twice, proposal)
        assert second[:2] == [47, 1]
        spec = json.loads(Path("streams/2.json").read_bytes())
        spec[4] = 0
        spec[5][2] = [second[2]]
        spec[5][3][9] = [12, 0, 1, 8]
        result = ask(39, spec)
        assert result[0] == 39, result
        key, package = result[1:3]
        frame = [49, key, package, [[reference, first], [twice, second]]]
        request = [40, key, package, 6, inputs]
        assert ask(49, key, package, [])[:2] == [-1, 28]
        expected = ask(*request)
        assert expected[0] == 41
    with process(ZYME, "14") as ask:
        assert ask(*request)[:2] == [-1, 28]
        assert ask(49, key, package, [])[:2] == [-1, 28]
        altered = deepcopy(frame)
        altered[-1][1][1][3] = "0" * 64
        assert ask(*altered) == [-1, 31, 1]
        assert ask(25) == [25, 16] and ask(*request)[:2] == [-1, 28]
        assert ask(*frame) == [49, key, digest(frame)]
        assert ask(25) == [25, 18] and ask(*request) == expected
    return frame, expected


def run(directory):
    inputs = [[i % 16, 1 + i % 19] for i in range(1024)]
    frame, expected = generate(inputs)
    pin, key = digest(frame), frame[1]
    target, ref = directory / "target", directory / "ref"
    target.mkdir()
    ref.mkdir()
    balances, last, events = [0] * 16, 0, []
    for i, (who, base) in enumerate(inputs):
        n = 2 * max(base, last % 17)
        balances[who] += n
        last = balances[who]
        events.append(f"deposit a{who} {n}")
        assert expected[5][i] == [i, [2, who, 0, n], [1, 0, last] + [0] * 8]
    assert json.loads(wtn(ref, "add", events)) == {"added": len(events)}
    with process(BRIDGE, "10", target, pin, *map(str, ALL)) as ask:
        assert ask(0)[1] == EMPTY
        assert ask(40, 3, EMPTY, key, inputs) == [-1, 18, 0]
        assert ask(49, key, frame[2], []) == [-1, 31, 0]
        assert ask(*frame) == [49, key, pin]
        assert ask(3, EMPTY, [[2, 0, 0, 1]]) == [-1, 18, 0]
        assert ask(41, 3, EMPTY, [], inputs) == [-1, 18, 0]
        assert ask(40, 3, EMPTY, "0" * 64, inputs) == [-1, 18, 0]
        assert ask(40, 3, EMPTY, key, [[1, 5], [2, 2**63]])[:2] == [-1, 7]
        preview = ask(40, 1, EMPTY, key, inputs)
        assert preview[0] == 41 and preview[1][1] == EMPTY and not ledger(target).read_bytes()
        result = ask(40, 3, EMPTY, key, inputs)
        assert result[0] == 41 and result[2:] == preview[2:] == expected[1:5]
        assert result[1][4:] == preview[1][4:] == [sum(balances), len(events), [r[2] for r in expected[5]]]
        assert ask(40, 3, EMPTY, key, inputs) == [-1, 19, 0]
        assert ledger(target).read_bytes() == ledger(ref).read_bytes()
        audit, = snapshot(target, ["audit"])
        assert audit["adds_up"] and audit["issued"] == sum(balances)
        return [pin, frame, result[1][1], len(events), sum(balances), audit]


with TemporaryDirectory() as d:
    print(json.dumps(run(Path(d)), separators=(",", ":")))
