from collections import Counter
import json
import os
from pathlib import Path
from tempfile import TemporaryDirectory

from check import Channel, encode_queries, fingerprint, native, pins, wtn
from model import BASE, digest, lower, packed, queries, reference, schema

CONFIG = json.loads((BASE / "boundaries.json").read_bytes())


def states(rows, day, ids):
    current = [CONFIG["states"][i] for i in ids]
    expected = current + [None] + current[::-1]
    totals, counts, phases = rows[2:5]
    assert totals == {"day": day, "counts": dict(Counter(current))}
    assert counts == {"day": day, "counts": dict(Counter(s or "missing" for s in expected))}
    assert phases["day"] == day and [phases["legend"][k] for k in phases["codes"]] == expected
    claims = [row for row in rows if isinstance(row, dict) and "claim" in row]
    assert [c["claim"] for c in claims] == CONFIG["ids"]
    assert [c["phase"] for c in claims] == current
    assert all(c["today"] == day for c in claims)


def execute(channel, table, steps):
    wire, text = encode_queries(queries(CONFIG["actors"], CONFIG["ids"], CONFIG["queries"]))
    before = None
    ledger = b""
    appended = refused = 0
    with TemporaryDirectory() as d:
        w, z = Path(d) / "w", Path(d) / "z"
        w.mkdir()
        z.mkdir()
        with native(z) as send:
            for day, error, phases, *events in steps:
                src, emitted = lower(channel, table, events)
                data = reference(events)
                status, receipt = wtn(w, "add", data)
                ok, answers = wtn(w, "snapshot", text)
                actual, result, rev, rows, lowering = send([*src, wire])
                assert ok == 0 and status == actual == int(error != 0)
                assert emitted == lowering and result == json.loads(receipt)
                assert fingerprint(rows) == fingerprint([json.loads(line) for line in answers.splitlines()])
                assert (
                    len(rows) == len(wire)
                    and rows[0]["adds_up"]
                    and sum(rows[0]["places"].values()) == rows[0]["issued"]
                )
                if error:
                    assert result["statement"] == error and before == rows
                    refused += 1
                else:
                    assert result["added"] == len(events)
                    appended += len(events)
                    ledger += data
                assert (w / "market.deals").read_bytes() == (z / "market.deals").read_bytes() == ledger
                assert rev == digest(ledger)
                if phases:
                    states(rows, day, phases)
                before = rows
    return [
        len(steps),
        len(wire) * len(steps),
        appended,
        refused,
        digest(ledger),
        digest(fingerprint(before)),
    ]


def verify():
    pins()
    steps = CONFIG["history"]
    events = [e for _, rejected, _, *group in steps if not rejected for e in group]
    singles = [[0, 0, [], e] for e in events]
    end = steps[-1][:3]
    singles[-1][:3] = end
    coverage = set(i for _, _, phases, *_ in steps for i in phases)
    assert coverage == set(range(len(CONFIG["states"])))
    with Channel(os.environ["ZYME"]) as channel:
        _, table = channel(44)
        assert table == schema()
        runs = [execute(channel, table, stream) for stream in [steps, singles, [[*end, *events]]]]
    assert runs[0][-2:] == CONFIG["expected"] and runs[0][3] == 4
    assert all(r[2] == len(events) and r[-2:] == runs[0][-2:] for r in runs)
    return {"phases": len(coverage), "runs": runs}


if __name__ == "__main__":
    os.environ.setdefault(
        "WTN",
        (
            "../wtn/target/release/wtn"
            if Path("../wtn/target/release/wtn").exists()
            else str(BASE / "target/reference/release/wtn")
        ),
    )
    os.environ.setdefault("ZYME", "target/release/wtn-zyme")
    print(packed(verify()).decode())
