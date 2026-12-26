import json
import sys
from pathlib import Path
from tempfile import TemporaryDirectory

sys.path.insert(0, "bridge")
from common import ALL, encode, ledger
from check import host, snapshot, wtn

if not __debug__:
    raise SystemExit(2)

spec = json.loads(Path("streams/2.json").read_bytes())
spec[4] = 0
inputs = [[i % 4, 1 + i * 11 % 37] for i in range(256)]


def run(root):
    ref, target = root / "ref", root / "target"
    ref.mkdir()
    target.mkdir()
    setup = ["deposit a0 41", "deposit a3 20"]
    for d in [ref, target]:
        assert json.loads(wtn(d, "add", setup)) == {"added": 2}
    calls, earned, receipts, total = 0, 0, [], 0
    for who, amount in inputs:
        n = amount + earned % 17
        total += n
        assert json.loads(wtn(ref, "add", [f"deposit a{who} {n}"])) == {"added": 1}
        calls += 1
        current, = snapshot(ref, [f"balance a{who}"])
        calls += 1
        earned = current["has"]
        receipts.append([1, 0, earned, 0, 0, 0, 0, 0, 0, 0, 0])
    original = ledger(target).read_bytes()
    with host(target) as send:
        revision = send([0])[1]
        frame = [41, 3, revision, spec, inputs]
        response = send(frame)
        assert response[0] == 41, response[:2]
        assert response[1][0] == 3 and response[1][4:] == [total, len(inputs), receipts]
        assert response[2:] == [[len(inputs)], receipts[-1], len(inputs), len(inputs)]
        assert send(frame) == [-1, 19, 0]
        assert ledger(ref).read_bytes() == ledger(target).read_bytes()
    for scope in [(*ALL[:-1], 1), (*ALL[:-3], 4, 500, 500), (4, 0, 0, *ALL[3:])]:
        ledger(target).write_bytes(original)
        with host(target, scope) as send:
            assert send(frame)[:2] == [-1, 18]
            assert ledger(target).read_bytes() == original
    with host(target) as send:
        preview = send([41, 1, revision, spec, inputs])
        assert preview[1][-1] == receipts and ledger(target).read_bytes() == original
        assert send([41, 3, revision, spec, [[1, 3], [1, 2**64 - 1]]])[:2] == [-1, 7]
        assert ledger(target).read_bytes() == original
    return [len(inputs), calls, 2, calls / 2, calls >= 200, len(encode(frame)), len(encode(response)), total]


with TemporaryDirectory() as d:
    print(json.dumps(run(Path(d)), separators=(",", ":")))
