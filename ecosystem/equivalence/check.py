from contextlib import contextmanager
from hashlib import sha256
import json
import os
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory

from offers import scan
from model import ASK, BASE, CASES, OPS, digest, lower, packed, queries, reference, schema, types

sys.path.insert(0, str(BASE.parents[1] / "bindings"))
from zyme import Channel

if not __debug__:
    raise SystemExit(2)

NATIVE = BASE / "target/release/zyme-replay"


def pins():
    heads = {}
    for directory, _, revision in json.loads(Path("ci/peers.json").read_bytes()):
        if directory in ("deals", "lines", "wtn"):
            head = (
                subprocess.check_output(
                    ["git", "--no-optional-locks", "-C", "../" + directory, "rev-parse", "HEAD"]
                )
                .decode()
                .strip()
            )
            assert head == revision, directory
            heads[directory] = head
    assert len(heads) == 3
    return heads


def environment(directory):
    return dict(
        os.environ,
        HOME=str(directory),
        LINES_KEYS=str(directory / "keys"),
        LINES_CACHE=str(directory / "cache"),
    )


def wtn(directory, mode, data):
    proc = subprocess.run(
        [os.environ["WTN"], directory, mode, "-"],
        input=data,
        capture_output=True,
        env=environment(directory),
        timeout=30,
    )
    assert proc.returncode in (0, 1) and not proc.stderr, (proc.returncode, proc.stderr[:160])
    return proc.returncode, proc.stdout


@contextmanager
def native(directory):
    with subprocess.Popen(
        [NATIVE, "3"],
        cwd=directory,
        env=environment(directory),
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
    ) as p:

        def step(payload):
            p.stdin.write(packed(payload) + b"\n")
            p.stdin.flush()
            return json.loads(p.stdout.readline())

        try:
            yield step
        finally:
            p.stdin.close()
            assert p.wait(timeout=10) == 0


def encode_queries(items):
    wire = [[op, [list(w.encode()) for w in words]] for op, *words in items]
    text = b"".join((" ".join([ASK[op], *words]) + "\n").encode() for op, *words in items)
    return wire, text


def fingerprint(value):
    return json.dumps(value, separators=(",", ":"), sort_keys=True, ensure_ascii=False).encode()


def replay(channel, table, history, coverage):
    name, actors, ids, extra, steps = history
    items = queries(actors, ids, extra)
    wire, text = encode_queries(items)
    transcript = sha256()
    log = b""
    accepted = rejected = appended = 0
    previous = None
    with TemporaryDirectory() as d:
        source, candidate = Path(d) / "w", Path(d) / "z"
        source.mkdir()
        candidate.mkdir()
        with native(candidate) as step:
            for i, (ok, *events) in enumerate(steps):
                req, emitted = lower(channel, table, events)
                original = reference(events)
                status, out = wtn(source, "add", original)
                answer = json.loads(out)
                assert status == 1 - ok, (name, i, answer)
                read_code, output = wtn(source, "snapshot", text)
                observations = [json.loads(line) for line in output.splitlines()]
                assert read_code == 0 and len(observations) == len(items)
                code, result, revision, rows, lowered = step([*req, wire])
                assert lowered == emitted, (name, i)
                assert (code, fingerprint(result)) == (status, fingerprint(answer)), (
                    name,
                    i,
                    answer,
                    result,
                )
                assert len(rows) == len(observations)
                for query, got, want in zip(items, rows, observations):
                    assert fingerprint(got) == fingerprint(want), (name, i, query, got, want)
                audit = rows[0]
                assert audit["adds_up"] is True and audit["issued"] == sum(audit["places"].values())
                if ok:
                    assert result["added"] == len(events)
                    log += original
                    accepted += 1
                    appended += len(events)
                else:
                    assert result["error"] and previous == rows
                    rejected += 1
                assert revision == digest(log)
                assert (source / "market.deals").read_bytes() == log
                assert (candidate / "market.deals").read_bytes() == log
                previous = rows
                transcript.update(fingerprint([status, result, revision, rows]) + b"\n")
                attempted = events
                if not ok and len(events) > 1:
                    failed = result["statement"] - 1
                    assert 0 <= failed < len(events)
                    attempted = [events[failed]]
                for op, *args in attempted:
                    coverage[ok].add((op, tuple(types(op, args))))
    return [
        name,
        accepted,
        rejected,
        appended,
        len(steps) * len(items),
        len(log),
        digest(log),
        transcript.hexdigest(),
    ]


def verify():
    versions = pins()
    coverage = [set(), set()]
    with Channel(os.environ["ZYME"]) as channel:
        _, table = channel(44)
        assert table == schema()
        results = [replay(channel, table, history, coverage) for history in CASES]
        offers = scan(channel, environment)
    expected = {(op, tuple(form)) for op, _, _, forms in table for form in forms}
    assert coverage[1] == expected, sorted(expected - coverage[1])
    assert len(set(row[0] for row in results)) == len(results)
    assert results == json.loads((BASE / "receipts.json").read_bytes())
    return {
        "peers": versions,
        "offers": offers,
        "schema": digest(packed(table)),
        "events": len(OPS),
        "forms": [len(s) for s in coverage],
        "cases": results,
        "totals": [sum(r[i] for r in results) for i in range(1, 6)],
    }


if __name__ == "__main__":
    print(packed(verify()).decode())
