import json
import subprocess
from common import ROOT, WTN, ZYME, commands, encode, environment, ledger, split, statements, zyme
from matched import digest, read


def history(actors, counts, seed):
    events = []
    free = {}
    earned = {}
    claims = {}
    for i, actor in enumerate(actors):
        n = [0, 3, 800000, 159, 200][i % 5]
        if n:
            events.append([3, actor, 0, n])
        events.append([2, actor, 0, 1000000])
        free[actor], earned[actor], claims[actor] = n, 1000000, {}
    pos = 0
    for t in range(max(counts)):
        for actor, count in zip(actors, counts):
            if t >= count:
                continue
            cid = (pos * 40503 + seed) % 65536
            amount = 2 + (pos * 31 + t) % 47
            events.append([5, actor, cid, amount])
            part = min(free[actor], amount)
            claims[actor][cid] = (part, amount - part)
            free[actor] -= part
            earned[actor] -= amount - part
            pos += 1
    for actor, count in zip(actors, counts):
        if count < 128:
            continue
        for cid in list(claims[actor])[::5]:
            part, rest = claims[actor].pop(cid)
            free[actor] += part
            earned[actor] += rest
            events.append([6, actor, cid, 0])
    ordered = {a: sorted(v, key=str) for a, v in claims.items()}

    def query(actor, cursor=None):
        start = str(0 if cursor is None else cursor)
        ids = [c for c in ordered.get(actor, ()) if str(c) >= start]
        items = [[c, *claims[actor][c]] for c in ids[:50]]
        return [free.get(actor, 0), earned.get(actor, 0), ids[50] if len(ids) > 50 else None, items]

    return events, query, ordered


def wire(queries):
    return commands(f"balance a{q[0]}" + (f" c{q[1]}" if len(q) == 2 else "") for q in queries)


def rendered(who, result):
    free, earned, more, items = result
    held = []
    for cid, f, e in items:
        reward = dict(earned=e or None, free=f) if f else e
        held.append(dict(amount=None, bond=None, by="", claim=f"c{cid}", due_on_day=None,
                         payer=f"a{who}", phase="offered", reward=reward, stake=None))
    if more is not None:
        held.append(dict(more=f"balance a{who} c{more}"))
    return encode(dict(can_withdraw=earned if free else None, has=free + earned, held=held,
                       today=0, who=f"a{who}"))


def setup(root, events):
    body = commands(statements(events))
    response = subprocess.check_output([WTN, root, "add", "-"], input=body, env=environment(root))
    assert json.loads(response) == {"added": len(events)}
    assert ledger(root).read_bytes() == body
    return body


def expected(events, model, queries):
    rows = [model(*q) for q in queries]
    assert zyme([57, events, queries]) == rows
    job = json.loads((ROOT / "program.json").read_bytes())
    assert zyme([57, job, split(events), queries]) == rows
    return b"".join(rendered(q[0], row) for q, row in zip(queries, rows))


def walk(index):
    return [[actor] if not start else [actor, ids[start]]
            for actor, ids in index.items() for start in range(0, max(1, len(ids)), 50)]


def verify(root):
    actors = [0, 64, 128, 129, 1, 63, 65535, 2, 7, 10]
    counts = [0, 1, 49, 50, 51, 100, 101, 127, 257, 208]
    events, model, index = history(actors, counts, 65535)
    first = setup(root, events)
    queries = walk(index)
    for actor in actors:
        queries.extend([[actor], [actor, 0], [actor, 65535], [actor, 10], [actor, 1], [actor]])
        ids = index[actor]
        for i in [0, 1, 48, 49, 50, 51, 99, 100, len(ids) - 1]:
            if 0 <= i < len(ids):
                queries.append([actor, ids[i]])
    queries.extend([[31], [65535], [63], [65535], [2, 2], [2, 10], [2, 2]])
    body, answer = wire(queries), expected(events, model, queries)
    env = environment(root)

    def compare(request):
        ref = subprocess.check_output([WTN, root, "snapshot", "-"], input=request, env=env)
        for mode in (71, 73):
            assert subprocess.check_output(read(mode, root), input=request, env=env) == ref
        return ref

    assert compare(body) == answer
    visited = []
    for a in actors:
        q = [a]
        ids = []
        while True:
            row = model(*q)
            ids.extend(item[0] for item in row[3])
            visited.append(q)
            if row[2] is None:
                break
            q = [a, row[2]]
        assert ids == index[a]
    assert visited == walk(index)
    for mode in (71, 73):
        for suffix in [b" c00", b" c65536", b" c", b" a1", b" c1 ", b" c1 c2", b" #", b" -1"]:
            p = subprocess.run(read(mode, root), input=body + b"balance a1" + suffix + b"\n",
                               env=env, capture_output=True)
            assert p.returncode == 1 and not p.stdout and json.loads(p.stderr) == [-1, 27, len(queries)]
    assert ledger(root).read_bytes() == first
    assert json.loads(subprocess.check_output([WTN, root, "add", "-"], input=b"season\n", env=env)) == {"added": 1}
    after = compare(body)
    assert after != answer and ledger(root).read_bytes() == first + b"season\n"
    for packet, code in [([57, [[0, 0, 0, 0]], [[0]]], 27), ([57, [[4, 0, 0, 1]], [[0]]], 7),
                         ([57, [], []], 4), ([57, [], [[1, 65536]]], 27), ([57, [], [[0, 0, 0]]], 27),
                         ([57, events, [[2]] * 1311], 4)]:
        assert json.loads(subprocess.check_output([ZYME, "0"], input=encode(packet)))[:2] == [-1, code]
    return [len(events), len(queries), len(visited), sum(map(len, index.values())), 22, digest(body, answer, after)]
