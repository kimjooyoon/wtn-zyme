import json
import os
from pathlib import Path
import shutil
import subprocess
from tempfile import TemporaryDirectory

if not __debug__:
    raise SystemExit(2)

z = str(Path(os.environ["ZYME"]).resolve())
reference = [1, 0, [], [[10, 0], [10, 1], [37, 0, 1], [48, 2]]]
proposal = [1, [1, 1], 1, 0, [], [[32, 0, 1]], [[[0, 1], [], 1]]]


def call(p, *frame):
    p.stdin.write(json.dumps(frame, separators=(",", ":")).encode() + b"\n")
    p.stdin.flush()
    return json.loads(p.stdout.readline())


def run(p):
    assert call(p, 25) == [25, 16]
    assert call(p, 16, proposal) == call(p, 21, "", []) == [-1, 26, 0]
    refusal = call(p, 47, reference, proposal)
    assert refusal[:2] == [47, 0] and refusal[2][3] != refusal[2][4]
    assert call(p, 25) == [25, 16] and call(p, 18, refusal[2][0])[0] == -1
    synth = call(p, 48, reference, [[0, 3], [4, 0]], [], [32, 37], 4096)
    assert synth[:2] == [48, 1] and len(synth[2]) == 2 and synth[2][0][1] is not None, synth
    key = synth[3][2]
    assert call(p, 18, key) == [18, key, synth[3][5]] and call(p, 25) == [25, 17]
    alt = [1, [1, 1], 1, 0, [key], [[12, 0, 1, 0], [1, 2], [34, 2, 3]], [[[1, 4], [], 8]]]
    job = [1, 0, [key], [[10, 0], [10, 1], [12, 0, 0, 1], [32, 2, 2], [48, 3]]]
    linked = call(p, 47, job, alt)
    assert linked[:2] == [47, 1], linked
    assert call(p, 25) == [25, 18]
    epoch = call(p, 22, linked[6])[1]
    assert call(p, 9, epoch, [[2, 4], [11, 3]])[2] == [[8], [22]]
    assert call(p, 9, epoch, [[2**63, 2]])[:2] == [-1, 7]
    return [refusal, synth, linked]


def main():
    with subprocess.Popen([z, "14"], stdin=subprocess.PIPE, stdout=subprocess.PIPE) as p:
        outcome = run(p)
        p.stdin.close()
        assert p.wait() == 0
    ok = outcome[1][3][5]
    with TemporaryDirectory() as d:
        for i in range(2):
            if i:
                Path(d, "z3").symlink_to(shutil.which("z3"))
            with subprocess.Popen([z, "14"], stdin=subprocess.PIPE, stdout=subprocess.PIPE, env=dict(os.environ, PATH=d)) as p:
                assert call(p, 47, reference, ok)[:2] == [-1, 34]
                assert call(p, 25) == [25, 16]
                p.stdin.close()
                assert p.wait() == 0
        with subprocess.Popen([z, "14"], stdin=subprocess.PIPE, stdout=subprocess.PIPE, env=dict(os.environ, PATH=d)) as p:
            assert call(p, 47, reference, ok)[:2] == [-1, 34]
            assert call(p, 25) == [25, 16]
            lean = Path(d, "lean")
            lean.symlink_to(shutil.which("lean"))
            accepted = call(p, 47, reference, ok)
            assert accepted == outcome[1][3]
            lean.unlink()
            Path(d, "z3").unlink()
            assert call(p, 47, reference, ok) == accepted
            changed = [1, 0, [], [[10, 0], [10, 1], [36, 0, 1], [48, 2]]]
            assert call(p, 47, changed, ok)[:2] == [-1, 34]
            assert call(p, 47, reference, proposal)[:2] == [-1, 34]
            assert call(p, 25) == [25, 17]
            p.stdin.close()
            assert p.wait() == 0
    print(json.dumps(outcome, separators=(",", ":")))


if __name__ == "__main__":
    main()
