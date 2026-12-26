import json

from verify_funding import BIN, CASES, HERE, PROOF, digest, packed, ref, reference, snapshot, temporary, untouched


PLAN = json.loads((HERE / "indexed_limits.json").read_bytes())


def events(kind, n):
    actors = n if kind == "actors" else 1
    groups = n if kind == "funds" else 1
    amount = PLAN["offer"][0]
    for i in range(actors):
        yield [1, f"p{i}", PLAN["credit"]]
    for i in range(n):
        who = f"p{i % actors}"
        yield [4, str(i), who, amount, PROOF]
        yield [10, str(i), who, f"g{i % groups}", *PLAN["join"], amount]


def ledger(kind, size):
    from itertools import islice

    rows = events(kind, size)
    raw = bytearray()
    while chunk := reference(islice(rows, 2048)):
        raw.extend(chunk)
    return [b"", bytes(raw)]


def verify(frame, limits):
    settings = ref.pinned.conditions(ref.ORIGIN, BIN, ref.WTN)
    query = CASES[PLAN["query"]]
    assert query[:3] == [0, ["0"], 1]
    ids = ("actors", "funds", "orders")
    assert [row[:2] for row in PLAN["work"]] == [
        [name, limits[name] + delta] for name in ids for delta in (0, 1)
    ]
    receipts = []
    for name, n, length, stamp in PLAN["work"]:
        pair = ledger(name, n)
        assert len(pair[1]) == length <= limits["ledger"]
        with temporary(pair) as root:
            oracle = snapshot(root, b"funds 0\n", ref.ORIGIN)
            assert oracle.returncode == 0 and not oracle.stderr and digest(oracle.stdout) == stamp
            rows = json.loads(oracle.stdout)
            if name == "funds":
                assert len(rows) == limits["page"] + 1 and "more" in rows[-1]
                assert all(r["orders"] == 1 for r in rows[:-1])
            else:
                assert len(rows) == 1 and rows[0]["orders"] == n
                assert rows[0]["counted"] == n * PLAN["offer"][1]
            untouched(root, pair)
        for mode in (0, 1, 2):
            with temporary(pair) as root:
                packet = frame(pair, query, mode)
                p = ref.run(root, [BIN, "3"], packet)
                if mode == 1 and n > limits[name]:
                    assert (p.returncode, p.stdout, p.stderr) == (1, b"", b"[-1,26,0]\n")
                else:
                    assert (p.returncode, p.stdout, p.stderr) == (0, oracle.stdout, b"")
                untouched(root, pair)
                receipts.append([digest(packet), p.returncode, digest(p.stdout), digest(p.stderr)])
    assert settings == ref.pinned.conditions(ref.ORIGIN, BIN, ref.WTN)
    return [len(PLAN["work"]), len(receipts), digest(packed(receipts))]
