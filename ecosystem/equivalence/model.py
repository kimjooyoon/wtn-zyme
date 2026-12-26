from hashlib import sha256
import json
from pathlib import Path

BASE = Path(__file__).resolve().parent
SPEC = json.loads((BASE / "protocol.json").read_bytes())
CASES = json.loads((BASE / "cases.json").read_bytes())
OPS = SPEC["ops"]
ASK = SPEC["queries"]


def packed(body):
    return json.dumps(body, allow_nan=False, separators=(",", ":"), ensure_ascii=False).encode()


def digest(data):
    return sha256(data).hexdigest()


def schema():
    return [
        [i, list(name.encode()), signer, [list(map(int, s)) for s in forms]]
        for i, (name, signer, forms) in enumerate(OPS)
    ]


def queries(actors, claims, other):
    ordered = [*claims, "missing", *claims[::-1]]
    return [
        [0],
        [3],
        [9],
        [10, *ordered],
        [11, *ordered],
        *([1, who] for who in actors),
        *([4, who] for who in actors),
        *([2, name] for name in [*claims, "missing"]),
        *other,
    ]


def reference(events):
    def field(v):
        if type(v) in (str, int):
            return str(v)
        if v[0] == 0:
            return str(v[1] + v[2])
        data = bytes.fromhex(v[1])
        if v[0] == 3:
            return data.hex()
        return {4: "sha256-", 5: "check-"}[v[0]] + digest(data)

    return b"".join((" ".join([OPS[op][0], *map(field, fields)]) + "\n").encode() for op, *fields in events)


def types(op, args):
    def fits(v, ty):
        if type(v) is int:
            return ty == 0
        if type(v) is str:
            return ty in (1, 2)
        return v[0] == ty

    choices = [list(map(int, s)) for s in OPS[op][2] if len(s) == len(args)]
    result = [sig for sig in choices if all(fits(v, ty) for v, ty in zip(args, sig))]
    assert len(result) == 1, (op, args)
    return result[0]


def assemble(events):
    nodes, params = [], []

    def param(ty, value):
        idx = len(nodes)
        nodes.append([1, ty])
        params.append(value)
        return idx

    def arg(ty, v):
        if ty == 0:
            if type(v) is int:
                return param(0, v)
            inputs = [param(0, n) for n in v[1:]]
            nodes.append([4, SPEC["kernel"], inputs])
        elif ty < 3:
            return param(ty, list(v.encode()))
        else:
            src = param(3, list(bytes.fromhex(v[1])))
            if ty == 3:
                return src
            nodes.append([ty - 2, src])
        return len(nodes) - 1

    for op, *args in events:
        refs = [arg(ty, value) for ty, value in zip(types(op, args), args)]
        nodes.append([5, op, refs])
    return [1, nodes], params


def lower(channel, table, events):
    program, params = assemble(events)
    nodes = program[1]
    _, key, (inputs, graph, roots) = channel(45, program)
    assert key == digest(packed([1, table, program]))
    assert inputs == [n[1] for n in nodes if n[0] == 1]
    assert len(graph) == len(nodes)
    assert roots == [i for i, n in enumerate(nodes) if n[0] == 5]
    result = channel(46, key, program, params)
    _, data, offsets = result
    assert bytes(data) == reference(events) and len(offsets) == len(roots) == len(events)
    previous = None
    cursor = 0
    for i, (n, edge) in enumerate(zip(nodes, graph)):
        op = n[0]
        if op == 1:
            assert edge == [n[1], [], None]
        elif op in (2, 3):
            assert edge == [op + 2, [n[1]], None]
        elif op == 4:
            assert edge[:2] == [0, n[2]] and edge[2][:2] == [1, 0]
        else:
            assert edge == [6, n[2], [n[1], OPS[n[1]][1], previous]]
            previous = i
    for (index, start, size), event, root in zip(offsets, events, roots):
        assert index == root and start == cursor
        assert bytes(data[start : start + size]) == reference([event])
        cursor += size
    assert cursor == len(data)
    return (key, program, params), result
