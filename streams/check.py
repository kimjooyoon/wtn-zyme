import json
import os
from pathlib import Path
import sys
from tempfile import TemporaryDirectory

sys.path.insert(0, "bindings")
sys.path.insert(0, "bridge")
from zyme import Channel, Fault
from check import snapshot, wtn
from common import ledger

if not __debug__:
    raise SystemExit(2)


def reject(c, tag, *args):
    try:
        c(*args)
    except Fault as e:
        assert e.args[0] == tag, e.args
    else:
        raise AssertionError(args[0])


def verify(c):
    program = json.loads(Path("streams/4.json").read_bytes())
    _, schema = c(44)
    _, key, (types, graph, roots) = c(45, program)
    assert types == [1, 1, 0] and len(graph) == len(program[1])
    assert {graph[i][2][0] for i in roots} == set(range(19))
    params = [[97], [98], 10]
    _, data, offsets = c(46, key, program, params)
    lines = bytes(data).decode().splitlines()
    assert len(lines) == len(roots) == len(offsets)
    prior = None
    for (i, start, n), root, line in zip(offsets, roots, lines):
        event, signer, previous = graph[i][2]
        assert previous == prior and root == i
        assert bytes(data[start:start + n]) == (line + "\n").encode()
        assert bytes(schema[event][1]).decode() == line.split()[0] and signer == schema[event][2]
        prior = root
    reject(c, 31, 46, "0", program, params)
    reject(c, 27, 46, key, program, [[10], [98], 10])
    reject(c, 7, 46, key, program, [[97], [98], 2**63])
    reject(c, 26, 45, [1, [[0, 0, 7], [5, 12, [0]]]])
    reject(c, 23, 45, [1, [[0, 0, 7], [5, 17, []]]])
    reject(c, 27, 45, [1, [[0, 1, [35]], [5, 12, [0]]]])
    with TemporaryDirectory() as d:
        path = Path(d)
        assert json.loads(wtn(path, "add", lines)) == {"added": len(lines)}
        assert ledger(path).read_bytes() == bytes(data)
        audit, a, b = snapshot(path, ["audit", "balance a", "balance b"])
        assert audit["adds_up"] and audit["issued"] == 20020
        return [key, len(schema), len(lines), len(data), audit, [a["has"], b["has"]]]


with Channel(os.environ["ZYME"]) as channel:
    print(json.dumps(verify(channel), separators=(",", ":")))
