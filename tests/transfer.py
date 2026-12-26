import json
import subprocess
import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "bindings"))
from zyme import Channel, Fault


def call(*args, payload=b""):
    return subprocess.run(args, input=payload, check=True, stdout=subprocess.PIPE).stdout


def verify(z, w, root):
    with Channel(z) as a:
        assert a()[0:2] == [255, 4]
        cases = [[[1, 2], 4], [[3, 4], 10], [[5, 0], 10], [[0, 3], 3]]
        _, _, definition, key = a(24, cases, [], [32, 34], 4096)
        assert a(16, definition) == [16, key]
        _, matches = a(17, [1, 1], 1, 0, [[args, [], y] for args, y in cases])
        assert [m[1] for m in matches] == [key]
        plan = [1, 5, [key, 12], [
            [2, "ann"], [10, 0], [10, 1], [12, 0, 1, 2], [12, 1, 0, 3], [64, 0, 4]
        ]]
        assert a(11, plan)[6]
        _, digest, package = a(20, plan)
    with Channel(z, root / "b") as b:
        try:
            b(19, plan)
        except Fault as e:
            assert e.args == (28, 0)
        else:
            raise AssertionError
        _, src, lock = b(21, digest, package)
        assert src == package[3] and len(lock) == 4
    with Channel(z, root / "b") as b:
        assert b(20, plan) == [20, digest, package]
        _, epoch, queries, n = b(22, plan)
        assert (queries, n) == (["balance ann"], 2)
        d = root / "c"
        d.mkdir()
        call(w, d, "add", "deposit ann 7")
        observed = json.loads(call(w, d, "snapshot", "-", payload=b"balance ann\n"))
        assert b(1, epoch, [observed], [9, 6])[2] == [[3, 64, "ann", 17]]
        assert json.loads(call(w, d, "snapshot", "-", payload=b"balance ann\n"))["has"] == 7
        _, closed, _, effects, pinned = b(23, plan, [9, 6])
        assert effects == 5 and pinned == lock
        out = call(z, "3", w, d, "ann", "64", "17", "17", "1", "01", payload=bytes(closed))
        assert json.loads(out.splitlines()[-1]) == [5, 0, 24]
        assert json.loads(call(w, d, "snapshot", "-", payload=b"balance ann\n"))["has"] == 24


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as path:
        verify(sys.argv[1], sys.argv[2], Path(path))
