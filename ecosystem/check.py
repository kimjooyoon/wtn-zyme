import itertools
import json
import os
from pathlib import Path
import sqlite3
import struct
import subprocess
import sys
import time

from run import Channel, Engine, Fault, JOBS, MODULES, PROTOCOL, ZYME, load, offers

CASES = load("cases.json")
TMP = Path(sys.argv[1])
ORACLE = TMP / "target/debug/oracle"


def encode(v):
    return json.dumps(v, separators=(",", ":"), allow_nan=False).encode()


def wire(rows):
    return b"".join(encode(r) + b"\n" for r in rows)


def run(*cmd, data=b""):
    return subprocess.run(cmd, input=data, check=True, stdout=subprocess.PIPE).stdout


def lines(*cmd, data):
    return [json.loads(line) for line in run(*cmd, data=data).splitlines()]


def expect(index, got, wanted):
    assert len(got) == len(wanted), (index, len(got), len(wanted))
    for i, (x, y) in enumerate(zip(got, wanted)):
        assert x == y, (index, i, x, y)
    return len(got)


class Checked(Engine):
    def __init__(self, channel):
        super().__init__(channel)
        self.trace = [[] for _ in JOBS]
        self.quotes_checked = []

    def batch(self, index, rows):
        result = super().batch(index, rows)
        assert len(rows) == len(result)
        self.trace[index].extend(zip(rows, result))
        return result

    def compare(self, op, index, rows, wanted):
        tag, number, result = self.request([op, index, rows])
        assert [tag, number] == [op, index]
        return expect(index, result, wanted)


def libraries(z):
    cap = PROTOCOL["domains"]["0"]["free+earned.max"]
    purses = [[x, y] for x, y in itertools.product(CASES["purse"], repeat=2) if x + y <= cap]
    cfg = CASES["needs"]
    plans = [
        [*prices, m, held, budget, x, y]
        for prices, m, (held, budget), x, y in itertools.product(
            cfg["prices"], cfg["minimum"], cfg["budgets"], range(2), range(2)
        )
    ]
    cfg = CASES["names"]
    words = [chr(i) for i in [*range(128), *cfg["points"]]]
    for length in cfg["lengths"]:
        words.extend(["a" * length, "b" * length + "가", "c" * length + "_"])
    names = [[s, n] for s in words for n in cfg["limits"]]
    counts = []
    for index, rows in enumerate([purses, plans, names]):
        actual = lines(ORACLE, data=wire([index, row] for row in rows))
        counts.append(z.compare(int(index == 2), index, rows, actual))
    return counts


def text_rows(rows):
    return "".join(x + "\n" for x in rows).encode()


def ledger(z, name):
    cfg = CASES["market"]
    d = TMP / ("ledger-" + name)
    d.mkdir()
    deals = list(cfg["deals"])
    needs = [p.format(**cfg) for p in cfg["products"]]
    keys = []
    for payer, purse in cfg["purses"].items():
        for kind, n in zip(["grant", "deposit"], purse):
            if n:
                deals.append(f"{kind} {payer} {n}")
        for i, item in enumerate(cfg["wants"]):
            keys.append(payer + str(i))
            needs.append(f"need {keys[-1]} by {payer} wants {item.format(**cfg)}")
    for ext, entries in [("deals", deals), ("needs", needs)]:
        (d / ("market." + ext)).write_bytes(text_rows(entries))
    peer = TMP / name
    quotes = lines(peer, d, "quote", "-", data=text_rows(keys))
    assert [q["need"] for q in quotes] == keys
    queries = text_rows("balance " + p for p in cfg["purses"])
    balances = lines(peer, d, "snapshot", "-", data=queries)
    assert [b["who"] for b in balances] == list(cfg["purses"])
    by_name = {b["who"]: b for b in balances}
    rows, wanted = [], []
    for q in quotes:
        rows.append([{"payer": q["payer"], "offers": q["offers"]}, by_name[q["payer"]]])
        spend = q["spend"]
        wanted.append(
            [
                q["cost"],
                q["stake"],
                q["balance"],
                q["shortfall"],
                int(spend is not None),
                *([spend["free"], spend["earned"]] if spend else [0, 0]),
            ]
        )
    z.compare(1, 4, rows, wanted)
    for (q, b), result in zip(rows, wanted):
        assert q["payer"] == b["who"]
        earned = b["can_withdraw"]
        snapshot = [b["has"] if earned is None else earned, b["has"]]
        z.trace[4].append((result[:2] + snapshot, result[2:]))
        z.quotes_checked.append((offers(q), snapshot, result))
    assert any(q["stake"] == 0 for q in quotes)
    assert any(q["shortfall"] and q["spend"] for q in quotes)
    assert any(q["spend"] is None for q in quotes)
    assert any(q["spend"] and q["spend"]["free"] and q["spend"]["earned"] for q in quotes)
    assert any(0 < q["stake"] < q["cost"] for q in quotes)
    q = quotes[0]
    args = [q["cost"], q["stake"], by_name["p"]["can_withdraw"]]
    _, src, reads, effects, _ = z.channel(23, JOBS[4], args)
    assert reads == ["balance p"] and effects == 1
    path = d / "0"
    path.write_bytes(bytes(src))
    query = run(ZYME, "8", data=bytes(src))
    assert query == text_rows(reads)
    answer = run(peer, d, "snapshot", "-", data=query)
    values = json.loads(run(ZYME, "9", path, data=answer))
    assert [int(x) for _, x in values] == wanted[0][2:]
    for ext, entries in [("deals", deals), ("needs", needs)]:
        assert (d / ("market." + ext)).read_bytes() == text_rows(entries)
    return quotes, wanted


def fleet(z):
    root = TMP / "fleet"
    root.mkdir(mode=0o700)
    cfg = CASES["fleet"]
    now = int(time.time())
    sample = []
    for phase, ttl, current, (queued, pending), report in itertools.product(
        cfg["phases"], [0, 86400], [0, 86400], cfg["jobs"], cfg["reports"]
    ):
        sample.append(
            dict(
                phase=phase,
                revision=1,
                expires=now + ttl,
                posture_until=now + current,
                queued=queued,
                pending=pending,
                last_report=None if report is None else now + report,
            )
        )
    pins = [f"{i:064x}" for i in range(len(sample))]
    assert 1 <= len(pins) <= 256
    seed = list(os.urandom(32))

    def query(pins):
        request = dict(
            domain="wtn-mdm/v1",
            agent="z",
            organization="o",
            department="d",
            nonce=os.urandom(16).hex(),
            op="fleet",
            until=int(time.time()) + 55,
            pins=pins,
        )
        payload = encode(request).decode()
        key, signature = json.loads(run(ORACLE, data=encode([5, [seed, payload]])))
        access = dict(
            organization="o",
            department="d",
            agents=dict(z=dict(public_key=key, expires=now + 3600, operations=["fleet"], commands=[])),
        )
        (root / "access.json").write_bytes(encode(access))
        return json.loads(
            run(TMP / "wtn-mdm", root, data=encode(dict(payload=payload, signature=signature)))
        )

    assert query(pins[:1])["errors"] == 1
    db = sqlite3.connect(root / "mdm.db")
    with db:
        for pin, snap in zip(pins, sample):
            device = {k: snap[k] for k in ["phase", "revision", "expires", "posture_until"]}
            queue = [
                dict(uuid=str(i), request="DeviceInformation", key="", body="", attempts=0, sent=False)
                for i in range(snap["queued"])
            ]
            if snap["pending"]:
                queue[-1]["request"] = "SecurityInfo"
            last = snap["last_report"]
            results = [] if last is None else [dict(request="SecurityInfo", at=last)]
            device.update(
                udid=pin,
                topic="com.apple.mgmt.test",
                origin="https://mdm.invalid",
                token="",
                magic="",
                queue=queue,
                results=results,
                last_push=0,
            )
            db.execute("INSERT INTO devices VALUES(?,1,?)", (pin, encode(device)))
    db.close()
    actual = query(pins)
    assert actual["errors"] == actual["changed"] == 0
    statuses = PROTOCOL["domains"]["5"]["status"]
    observed = [[statuses.index(row[0])] for row in actual["rows"]]
    assert set(map(tuple, observed)) == {(i,) for i in range(len(statuses))}
    return z.compare(1, 5, [[now, s] for s in sample], observed)


def market(field, **data):
    query = "{quote{gross providerNet fee accessSeconds}}" if field == "quote" else "{" + field + "}"
    result = subprocess.run(
        [TMP / "wtn-vpn", "query"], input=encode(dict(query=query, **data)), stdout=subprocess.PIPE
    )
    reply = json.loads(result.stdout)
    if result.returncode == 2:
        assert reply["errors"][0]["path"] == [field]
        code = reply["errors"][0]["message"].rsplit(": ", 1)[-1]
        assert (
            code
            in {
                "opportunities": {
                    "invalid_capacity",
                    "invalid_group_cost",
                    "option_exceeds_point_budget",
                    "expected_1_to_256_options",
                },
                "quote": {"invalid periods", "invalid terms"},
            }[field]
        ), code
        return None
    result.check_returncode()
    return reply["data"][field]


def opportunities(z):
    sellers = [
        dict(agent="s", budget=b, options=[dict(cost=c, capacity=k) for c, k in options])
        for b, options in CASES["seller"]
    ]
    sellers.extend(dict(agent="s", budget=20, options=[dict(cost=3, capacity=9)] * n) for n in [256, 257])
    expected = []
    for seller in sellers:
        value = market("opportunities", seller=seller)
        if value is None:
            expected.append([])
        else:
            assert not value["access_granted"] and not value["settled"]
            expected.append(value["_links"]["next"]["params"]["arguments"]["limit"])
    return z.compare(1, 6, sellers, expected)


def routes(z, quotes):
    sellers = CASES["market"]["sellers"]
    p = [q for q in quotes if q["payer"] == "p"]
    policy = dict(
        agent="p", budget=14, reserve=0, max_stake=7, sellers=sellers, values={q["need"]: 30 for q in p}
    )
    rows = [
        [dict(policy, budget=b, reserve=r, max_stake=s, values={"p0": v}), [p[0]]]
        for b, r, s, v in CASES["route"]
    ]
    tied = dict(policy, values={q["need"]: q["cost"] + 5 for q in p})
    rows.extend(
        [
            [policy, p],
            [policy, []],
            [policy, list(reversed(quotes))],
            [tied, p],
            [tied, p[::-1]],
            [dict(policy, max_stake=0), p],
            [dict(policy, sellers=["s"]), p],
            [dict(policy, sellers=["none"]), p],
            [dict(policy, values={"p4": 99}), p],
            [dict(policy, values={"p3": 15}), p],
        ]
    )
    for change in [
        dict(warnings=["x"]),
        dict(quote_id="0" * 64),
        dict(shortfall=1),
        dict(refused="x"),
        dict(payer="q"),
        dict(stake=0),
        dict(offer_source="p"),
        dict(spend=dict(free=2, earned=0)),
        dict(error=0),
    ]:
        rows.append([policy, [dict(p[1], **change), p[0]]])
    expected = []
    for guard, options in rows:
        actual = market("route", policy=guard, quotes=options)
        if actual["decision"] == "hold":
            expected.append([0, 0])
        else:
            assert actual["decision"] == "buy"
            index = next(i for i, q in enumerate(options, 1) if q["need"] == actual["need"])
            expected.append([index, actual["estimated_surplus"]])
    assert expected[0][0] and [0, 0] in expected
    return z.compare(1, 7, rows, expected)


def terms(z):
    rows, expected = [], []
    for price, bps, seconds, periods in CASES["plan"]:
        plan = dict(
            price=dict(denom="utest", amount=str(price)),
            fee_bps=bps,
            access_seconds=seconds,
            hold_seconds=60,
            provider="s",
            treasury="t",
        )
        order = dict(plan=plan, periods=periods)
        if periods == 1:
            del order["periods"]
        rows.append(order)
        quote = market("quote", **order)
        fields = ["gross", "providerNet", "fee", "accessSeconds"]
        expected.append([1, *(int(quote[k]) for k in fields)] if quote else [0] * 5)
    return z.compare(1, 8, rows, expected)


def pack(row):
    return struct.pack(f"<{len(row)}Q", *row)


def attest(z):
    _, digest, bundle = z.request([20, 1, 1])
    with Channel(ZYME) as receiver:
        _, src, lock = receiver(21, digest, bundle)
        assert receiver(19, bundle[1]) == [19, src, 8, [], 0, lock]
        _, wasm, _, _, outputs = receiver(26, src)
    assert len(wasm) <= 4096 and outputs == [4]
    trials = z.trace[1]
    data = [list(pack(row)) for row, _ in trials]
    wanted = [value[1] for _, value in trials]
    assert set(wanted) == {0, 1}
    data.extend([[], data[0][:-1], data[0] + [0]])
    result = json.loads(run(ORACLE, data=encode([26, [wasm, data]])))
    return expect(26, result, wanted + [0, 0, 0])


def transport(z):
    a = z.channel
    used = set()
    programs = []
    try:
        catalog = a(28)
    except Fault as fault:
        if fault.args != (12, 0):
            raise
        catalog = None
    if catalog:
        assert len(catalog[1]) == len(JOBS) and catalog[2] == PROTOCOL["domains"]
    for key, definition in zip(z.keys, MODULES):
        _, types, out, effects, _, _, tests = definition
        hits = a(17, types, out, effects, tests[:8])[1]
        assert [m[1] for m in hits] == [key]
        assert a(18, key)[2][5:] == definition[5:]
    for i, job in enumerate(JOBS):
        assert a(11, job)[6]
        _, src, arity, reads, effects, lock = a(19, job)
        assert effects == int(i == 4) and reads == (["balance p"] if effects else [])
        used.update(lock)
        tag, digest, bundle = z.request([20, i])
        assert tag == 20 and bundle[3] == src
        if catalog:
            assert catalog[1][i] == [i, digest, arity, reads, effects, PROTOCOL["numeric"][i]]
            assert a(29, i) == [20, digest, bundle]
        with Channel(ZYME) as receiver:
            assert receiver(21, digest, bundle) == [21, src, lock]
            assert receiver(20, job) == [20, digest, bundle]
            _, epoch, queries, ar = receiver(22, job)
            assert ar == arity and queries == reads
            dag = receiver(7, epoch)[2]
            assert dag == a(4, src)[1] == a(12, src)[1][-1]
            assert dag[:2] == [1, effects]
            for position, node in enumerate(dag[2]):
                assert node[2] and all(edge < position for edge in node[-1])
            assert [n for n, node in enumerate(dag[2]) if node[0] == 3] == dag[3]
            assert len(dag[3]) == len(PROTOCOL["numeric"][i][3])
            assert arity == len(PROTOCOL["numeric"][i][2])
            cases = z.trace[i]
            assert cases
            row, output = cases[-1]
            b = [{"who": "p", "has": row[-1]}] if effects else []
            evaluated = receiver(1, epoch, b, row[:arity])[2]
            assert [int(value) for _, value in evaluated] == output
        if effects == 0:
            file = TMP / f"{i}.z"
            file.write_bytes(bytes(src))
            raw = run(ZYME, "2", file, data=b"".join(pack(row) for row, _ in cases))
            assert raw == b"".join(pack(out) for _, out in cases)
        _, wasm, ar, queries, types = a(26, src)
        assert (ar, queries, types) == (arity, reads, [dag[2][idx][2] for idx in dag[3]])
        programs.append(
            [bytes(wasm).hex(), [[list(map(str, row)), ["0", *map(str, out)]] for row, out in cases]]
        )
    assert set(z.keys) <= used
    trials = [len(t) for t in z.trace]
    assert json.loads(run("node", "verification/engine.mjs", data=encode(programs))) == [
        len(JOBS),
        sum(trials),
    ]
    return dict(rows=trials, catalog=bool(catalog))


def negative(z):
    overflow = PROTOCOL["domains"]["0"]["free+earned.max"] + 1
    frames = [
        [],
        [0, 0, [[overflow, 0]]],
        [0, 0, [[0]]],
        [0, 3, [[0, 0, 2, 2]]],
        [1, 4, [[dict(payer="x", offers=["offer q.a x 1 s"]), dict(who="y", has=1, can_withdraw=None)]]],
        [0, 4, []],
        [20, -1],
        [0, 0, [[0, 1]]],
        [1, 2, [["가", 2]]],
        [20, 1],
        [20, 1, 1],
    ]
    actual = lines(*PROTOCOL["verification"]["argv"], data=wire(frames))
    assert actual[0] == [255, PROTOCOL["v"], PROTOCOL]
    assert [x[:2] for x in actual[1:7]] == [[-1, i] for i in [7, 25, 27, 10, 27, 27]]
    assert actual[7:] == [z.request(x) for x in frames[7:]]
    return len(frames)


def packed_exchange(p, data):
    p.stdin.write(struct.pack("<I", len(data)) + data)
    p.stdin.flush()
    n, = struct.unpack("<I", p.stdout.read(4))
    assert n < 1 << 24
    out = p.stdout.read(n)
    assert len(out) == n
    return out


def packed_call(p, op, data):
    frame = bytes([147, 51, op, 198]) + struct.pack(">I", len(data)) + data
    out = packed_exchange(p, frame)
    assert out[:4] == frame[:4] and out[4:8] == struct.pack(">I", len(out) - 8)
    return out[8:]


def groups(rows, balances=None):
    buf = bytearray()
    for i, group in enumerate(rows):
        buf.extend(struct.pack("<I", len(group)))
        if balances is not None:
            buf.extend(pack(balances[i]))
        for amount, bit in group:
            buf.extend(struct.pack("<QB", amount, bit))
    return buf


def measure_prices(p, old, width, depth):
    data = [[[(i * 7 + j * 13) % 1031 + 1, (i + j) % 2] for j in range(depth)] for i in range(width)]
    encoded = groups(data)
    expected = old.prices(data)

    def resident():
        result = []
        for row in data:
            cost = stake = 0
            for amount, proof in row:
                cost += amount
                if not proof:
                    stake += amount
                assert cost < 1 << 64
            result.append([cost, stake])
        return result

    def run(buf):
        return [list(row) for row in struct.iter_unpack("<QQ", packed_call(p, 67, buf))]

    routes = [lambda: old.prices(data), lambda: run(groups(data)), lambda: run(encoded), resident]
    samples = [[] for _ in routes]
    for j in range(-1, 7):
        for k in range(len(routes)):
            i = (k + j) % len(routes)
            start = time.perf_counter_ns()
            result = routes[i]()
            took = time.perf_counter_ns() - start
            assert result == expected
            if j >= 0:
                samples[i].append(took)
    return [width, depth, [depth, 1, 1, 0], [sorted(xs)[3] for xs in samples], samples]


def check_packed(z):
    with subprocess.Popen([ZYME], stdin=subprocess.PIPE, stdout=subprocess.PIPE) as p:
        before = packed_exchange(p, bytes([144]))
        descriptor = packed_exchange(p, bytes([145, 51]))
        assert descriptor[:3] == bytes([149, 51, 1])
        for i, cases in enumerate(z.trace):
            raw = packed_call(p, i, b"".join(pack(args) for args, _ in cases))
            assert raw == b"".join(pack(out) for _, out in cases)
        offers_by_row, balances, wanted = zip(*z.quotes_checked)
        payload = groups(offers_by_row, balances)
        assert packed_call(p, 68, payload) == b"".join(pack(out) for out in wanted)
        with Channel(ZYME) as channel:
            old = Engine(channel)
            trials = [measure_prices(p, old, *shape) for shape in [(1, 256), (64, 256)]]
        p.stdin.close()
        assert p.wait() == 0
    return [[len(before), len(descriptor)], sum(map(len, z.trace)), len(wanted), trials]


def quote_scope(z):
    root = TMP / "quote-scope"
    root.mkdir()
    h = CASES["market"]["proof"]
    (root / "market.deals").write_bytes(text_rows(["deposit s 100", "deposit t 100", f"deposit {h} 100", "grant p 28", "deposit p 22"]))
    (root / "market.needs").write_bytes(text_rows([
        "product a by s gives x cost=17",
        f"product b by t gives {h} cost=19",
        f"product c by {h} gives y cost=19",
        f"need mix by p wants {h} x",
        f"need proof by p wants {h}",
        "need maker by p wants y",
    ]))
    quotes = lines(TMP / "wtn", root, "quote", "-", data=text_rows(["mix", "proof", "maker"]))
    assert [bool(q["buy"]) for q in quotes] == [False, True, False]
    assert [q["shortfall"] for q in quotes] == [3, 0, 0]
    outputs = []
    for q in quotes:
        spend = q["spend"]
        expected = [q["cost"], q["stake"], q["balance"], q["shortfall"], 1, spend["free"], spend["earned"]]
        actual = z.channel(52, {"call": "quote", "args": [22, 50, offers(q)]})[1]["data"][0]
        assert actual == expected
        outputs.append(actual)
    assert outputs[1] == outputs[2] == [19, 0, 50, 0, 1, 19, 0]


def verify():
    with Channel(ZYME) as channel:
        z = Checked(channel)
        results = libraries(z)
        quote_scope(z)
        current, first = ledger(z, "wtn")
        older, second = ledger(z, "wtn-scale")
        assert first == second
        results.extend(
            [
                len(current),
                len(older),
                fleet(z),
                opportunities(z),
                routes(z, current),
                routes(z, older),
                terms(z),
            ]
        )
        assert len(PROTOCOL["verification"]["native"]) == len(results)
        evidence = dict(
            v=4,
            modules=len(MODULES),
            jobs=len(JOBS),
            native=results,
            check=attest(z),
            replay=transport(z),
            packed=check_packed(z),
            frames=negative(z),
        )
        print(encode(evidence).decode())


if __name__ == "__main__":
    verify()
