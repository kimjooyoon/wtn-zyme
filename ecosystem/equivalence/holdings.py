import json
import os
from pathlib import Path
from select import select
import subprocess
from tempfile import TemporaryDirectory

from check import Channel, environment, pins, wtn
from model import BASE, digest, packed
from offers import measure
from holdings_proof import verify

SPEC = json.loads((BASE / "holdings.json").read_bytes())
PROGRAM = BASE / "target/release/holdings"


def setup(root, n):
    lines = [
        "deposit p 7000000",
        "grant p 1503",
        "deposit m 9000000",
        "grant m 500",
        "deposit n 4000000",
        "grant n 800",
        "grant 가 500",
        "judge j",
        "judge k",
    ]
    active = {who: [] for who in SPEC["actors"]}
    for i in range(n):
        state = i % 8
        key = f"c{i:05d}"
        amount = 3 + (i * 103 + 41) % 89
        lines.append(f"offer {key} p {amount}" + (" m" if state else ""))
        if state >= 2:
            lines.append(f"claim {key} m")
        if state == 2:
            lines.append(f"accept {key} p")
            continue
        active["p"].append(key)
        if state:
            active["m"].append(key)
        if state >= 4:
            by = "p" if state % 2 == 0 else "n"
            lines.append(f"dispute {key} {by}")
            if by == "n":
                active["n"].append(key)
        if state == 7:
            lines.append(f"refute {key} j")
    lines.append("day")
    data = ("\n".join(lines) + "\n").encode()
    status, receipt = wtn(root, "add", data)
    assert status == 0 and json.loads(receipt) == {"added": len(lines)}, receipt[:220]
    assert (root / "market.deals").read_bytes() == data
    status, response = wtn(root, "snapshot", b"audit\n")
    audit = json.loads(response)
    assert status == 0 and audit["adds_up"] is True and sum(audit["places"].values()) == audit["issued"]
    return data, active, audit["places"]["held"]


def tokens(purse):
    if isinstance(purse, dict):
        return purse["free"] + (purse["earned"] or 0)
    return purse or 0


def observe(channel, code, env, command, policy, ids):
    who, cap, ceiling = policy
    requests, replies = [], []
    query = f"balance {who}"
    observed, gross = [], 0
    with subprocess.Popen(command, env=env, stdin=subprocess.PIPE, stdout=subprocess.PIPE) as child:
        try:
            for page in range(1, cap + 1):
                data = (query + "\n").encode()
                assert data not in requests
                requests.append(data)
                child.stdin.write(data)
                child.stdin.flush()
                assert select([child.stdout], [], [], 10)[0]
                answer = child.stdout.readline()
                replies.append(answer)
                response = json.loads(answer)
                assert response["today"] == 1 and response["who"] == who
                rows = response["held"]
                query = rows.pop()["more"] if rows and "more" in rows[-1] else None
                observed.extend(v["claim"] for v in rows)
                assert (query is not None) == (len(ids) > len(observed))
                values = [sum(tokens(v[key]) for v in rows) for key in ("reward", "bond", "stake")]
                args = [page + 1, cap, int(query is not None), ceiling, gross, *values]
                gross += sum(values)
                advance = page < cap and query is not None and gross <= ceiling
                assert channel(34, code, args, [])[3] == [1, [[0, gross], [5, advance]]]
                if not advance:
                    break
        finally:
            child.stdin.close()
            assert child.wait(timeout=10) == 0
    assert observed == ids[: len(observed)] and len(observed) == min(len(ids), len(replies) * 50)
    return b"".join(requests), b"".join(replies), len(replies), len(observed), gross


def check_inputs(root, env, code):
    valid = [1, code, [112], 1, 9]
    numeric = [10, 0] + [x for slot in range(1, 8) for x in [10, slot, 32]] + [48, 10, 0, 48]
    for request, error in [
        (packed([1, code, [112], 0, 9]), 4),
        (packed([1, code, [112], 2049, 9]), 4),
        (packed([1, code, [112], 1, -1]), 27),
        (packed([1, [18, 48], [112], 1, 1]), 26),
        (packed([1, [10, 0, 48], [112], 1, 1]), 26),
        (packed([1, [10, 0, 4, 48], [112], 1, 1]), 8),
        (packed([1, numeric, [112], 1, 1]), 26),
        (packed(valid) + b"{}", 27),
    ]:
        proc = subprocess.run([PROGRAM, "0"], input=request, env=env, cwd=root, capture_output=True)
        assert (
            proc.returncode and not proc.stdout and json.loads(proc.stderr)[:2] == [-1, error]
        ), proc.stderr
    for value in ([], [10], [35], [97, 32, 98], [255], [97] * 101):
        frame = [1, code, value, 1, 9]
        proc = subprocess.run([PROGRAM, "0"], input=packed(frame), env=env, cwd=root, capture_output=True)
        assert proc.returncode and not proc.stdout and json.loads(proc.stderr) == [-1, 27, 2], value


def run(channel):
    _, code, arity, reads, effects, _ = channel(19, SPEC["job"])
    assert (arity, reads, effects) == (8, [], 0)
    proofs = verify(channel, code, SPEC)
    report = []
    for count, policies in [(SPEC["sample_size"], SPEC["cases"]), (SPEC["work"][0], [SPEC["work"][1]])]:
        with TemporaryDirectory() as d:
            root = Path(d).resolve()
            ledger, actors, held = setup(root, count)
            env = environment(root)
            source = [Path(os.environ["WTN"]).resolve(), root, "snapshot", "-"]
            target = [PROGRAM, "0"]
            check_inputs(root, env, code)
            for policy in policies:
                actor, cap, limit = policy
                request, output, pages, seen, amount = observe(
                    channel, code, env, source, policy, actors[actor]
                )
                if actor == "p" and seen == len(actors[actor]):
                    assert amount == held
                packet = packed([1, code, list(actor.encode()), cap, limit]) + b"\n"
                actual = subprocess.check_output(target, env=env, cwd=root, input=packet, timeout=15)
                assert actual == output, (policy, actual[:200], output[:200])
                report.append([actor, pages, seen, amount, len(output), digest(output)])
                if count == SPEC["work"][0]:
                    stats = measure(root, [(source, request), (target, packet)], env, output, pages)
            assert (root / "market.deals").read_bytes() == ledger
    assert report == SPEC["expected"]
    return {"program": code, "samples": report, "metrics": stats, "proof": proofs}


if __name__ == "__main__":
    pins()
    with Channel(os.environ["ZYME"]) as channel:
        print(packed(run(channel)).decode())
