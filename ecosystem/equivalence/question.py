from hashlib import sha256
import json
import os
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory

import delivery
from check import Channel, wtn
from model import BASE, digest, packed
from settlement import pinned

sys.path.insert(0, str(BASE / "order"))
import review

SPEC = json.loads((BASE / "question.json").read_bytes())
PEOPLE = SPEC["actors"]
SPONSOR, BUDGET = SPEC["deposit"]
GROSS, PRIMARY, TWIN = SPEC["review"]
ORDER, BUYER, SELLER, PRICE, RULES, BAD, GOOD = SPEC["order"]
QUESTIONS = SPEC["questions"]
EXPECTED = SPEC["expected"]
LINKS = "io.github.kimjooyoon/links"
NAMES = "io.github.kimjooyoon/toolNames"
META = {LINKS: True}
PUBLIC = []
AUTHOR = ["--as", PEOPLE[BUYER]]
POOL = ["--sponsor", PEOPLE[SPONSOR]]
ZYME = Path(os.environ["ZYME"]).resolve(strict=True)


def tool(name, **args):
    return ("tools/call", {"name": name, "arguments": args, "_meta": META})


def rpc(root, role, calls, zyme=False):
    info = {
        "protocolVersion": "2025-06-18",
        "capabilities": {},
        "clientInfo": {"name": "p", "version": "1"},
    }
    seq = [("initialize", dict(info, _meta=META)), ("notifications/initialized", {}), *calls]
    ids = [i for i in range(len(seq)) if i != 1]
    rows = []
    for i, (name, fields) in enumerate(seq):
        row = {"jsonrpc": "2.0", "method": name, "params": fields}
        if i != 1:
            row["id"] = i
        rows.append(packed(row) + b"\n")
    cmd = [ZYME, "17"] if zyme else [os.environ["WTN"], root, "mcp", *role]
    env = {
        "PATH": os.environ["PATH"],
        "HOME": str(root),
        "TMPDIR": str(root),
        "LINES_CACHE": str(root / "cache"),
        "LINES_KEYS": str(root / "keys"),
    }
    p = subprocess.run(cmd, cwd=root, env=env, input=b"".join(rows), capture_output=True, timeout=20)
    assert p.returncode == 0 and not p.stderr and p.stdout.endswith(b"\n")
    result = list(map(json.loads, p.stdout.splitlines()))
    assert [r["id"] for r in result] == ids and all(r["jsonrpc"] == "2.0" for r in result)
    return result


def invoke(root, role, call, effect=None):
    before = review.read(root)
    result = rpc(root, role, [call])[1]
    after = review.read(root)
    if effect is None:
        assert after == before
    else:
        assert after[1 - effect] == before[1 - effect]
        assert after[effect] != before[effect] and after[effect].startswith(before[effect])
    return result


def ok(response):
    result = response["result"]
    assert not result.get("isError")
    return result["structuredContent"]


def refused(response):
    result = response["result"]
    assert result["isError"] is True
    (text,) = result["content"]
    assert text["type"] == "text" and text["text"]
    return text["text"]


def absent(response):
    assert "result" not in response and response["error"]["code"] == -32602


def links(response):
    return response["result"]["_meta"][LINKS]["_links"]


def discovery(root):
    before = review.read(root)
    verbs = SPEC["verbs"]
    for role, expected in zip((PUBLIC, AUTHOR, POOL), SPEC["catalog"]):
        init, listing = rpc(root, role, [("tools/list", {"_meta": META})])
        rel = init["result"]["capabilities"]["experimental"][LINKS]["_links"]
        start = rel["start"]["params"]["_meta"][NAMES]
        assert not set(start).intersection(verbs) and not {"ask", "queue"}.intersection(rel)
        tools = {v["name"]: v["inputSchema"] for v in listing["result"]["tools"]}
        assert [i for i, key in enumerate(verbs) if key in tools] == expected
        if role == AUTHOR:
            assert "public" not in tools["complain"]["properties"]
    searches = [tool("zyme", q=key) for key in [*verbs, "pay"]]
    _, listing, *rows = rpc(root, PUBLIC, [("tools/list", {}), *searches], zyme=True)
    assert [r["name"] for r in listing["result"]["tools"]] == ["zyme"]
    for i, row in enumerate(rows):
        reply = row["result"]
        assert reply["isError"] is False
        page = json.loads(reply["content"][0]["text"])
        assert page["n"] == len(page["data"]) == int(i == len(verbs))
    assert page["data"][0] == {"event": "pay", "q": "ledger"}
    key, _, text, _ = QUESTIONS[PRIMARY]
    for public in [False, True]:
        absent(invoke(root, AUTHOR, tool("complain", id=key, text=text, public=public)))
    absent(invoke(root, AUTHOR, tool("reward_status", id=key)))
    absent(invoke(root, POOL, tool("reward_queue")))
    assert before == review.read(root)
    return {"start": [], "catalog": SPEC["catalog"], "zyme_hits": [0] * len(verbs)}


def gate(channel):
    _, program, arity, reads, effects, _ = channel(19, SPEC["gate"]["dag"])
    assert (arity, reads, effects) == (3, [], 0)

    def eligible(consent, author, sponsor):
        output = channel(34, program, [consent, author, sponsor], [])[3]
        assert output == [1, [[5, consent == 1 and author != sponsor]]]
        return output[1][0][1]

    for author in range(1, len(PEOPLE)):
        for sponsor in range(1, len(PEOPLE)):
            for consent in [0, 1, 2]:
                eligible(consent, author, sponsor)
    return eligible


def receipt(text):
    return "demand-" + digest(" ".join(text.split()).lower().encode())


def publish(root, eligible):
    notes = b""
    for key, author, text, consent in QUESTIONS:
        who = PEOPLE[author]
        assert eligible(consent, author, SPONSOR) is True
        seed = review.read(root)
        bare = [74, [], [x.encode() for x in [key, who, text]]]
        with review.temporary(seed) as candidate:
            p = review.invoke(candidate, review.frame(seed, [bare]))
            assert p.returncode == 1 and not p.stdout and p.stderr == b"[-1,26,0]\n"
            assert review.read(candidate) == seed
        query = tool("complain", id=key, text=text)
        rec = invoke(root, ["--as", who], query, 0)
        assert ok(rec) == {"author": who, "id": key, "status": "published"}
        assert "status" not in links(rec)
        notes += b"complaint " + key.encode() + b" by " + who.encode() + b" " + packed(text) + b"\n"
        assert review.read(root) == [notes, seed[1]]
    return notes


def authorize(root, selected):
    choices = []
    for key, author, text, _ in QUESTIONS:
        proposal = tool("review_reward", id=key, reward=GROSS)
        absent(invoke(root, ["--as", PEOPLE[author]], proposal))
        assert refused(invoke(root, ["--sponsor", PEOPLE[author]], proposal)) == "self reward refused"
        result = invoke(root, POOL, proposal)
        detail = ok(result)
        assert detail["text"] == text and detail["author"] == PEOPLE[author]
        link = links(result)["review"]
        assert link["method"] == "tools/call" and link["requires_review"] is True
        assert (
            link["params"]
            == tool("reward_demand", id=key, reward=GROSS, review_id=detail["review_id"])[1]
        )
        choices.append((detail, (link["method"], link["params"])))
    assert len({x["review_id"] for x, _ in choices}) == len(QUESTIONS)
    assert (
        {x["receipt"] for x, _ in choices}
        == {receipt(q[2]) for q in QUESTIONS}
        == {receipt(QUESTIONS[0][2])}
    )
    detail, pay = choices[selected]
    assert detail["author"] == PEOPLE[BUYER] and detail["sponsor"] == PEOPLE[SPONSOR]
    assert detail["gross"] == GROSS and detail["net"] + detail["fee"] == GROSS
    assert detail["spend"] == {"free": 0, "earned": GROSS}
    absent(invoke(root, AUTHOR, pay))
    for mutate in [
        {"reward": GROSS + 1},
        {"id": QUESTIONS[TWIN if selected == PRIMARY else PRIMARY][0]},
        {"review_id": "0" * 64},
    ]:
        stale = tool("reward_demand", **{**pay[1]["arguments"], **mutate})
        assert refused(invoke(root, POOL, stale)) == "reward changed, review again"
    paid = invoke(root, POOL, pay, 1)
    assert ok(paid) == {
        **{k: v for k, v in detail.items() if k not in ("text", "review_id")},
        "status": "paid",
    }
    assert "status" not in links(paid)
    errors = []
    for row, payment in choices:
        earlier = refused(invoke(root, POOL, payment))
        after = refused(invoke(root, POOL, tool("review_reward", id=row["id"], reward=GROSS)))
        assert earlier == after
        errors.append(earlier)
    assert errors[PRIMARY] == errors[TWIN] != errors[2]
    return detail, errors, pay


def balances(root, stage, fees):
    names = PEOPLE[1:]
    actual = ok(invoke(root, PUBLIC, tool("balances", people=names)))
    assert actual == {
        "day": 0,
        "accounts": {k: {"free": 0, "earned": n} for k, n in zip(names, EXPECTED[stage])},
    }
    audit = ok(invoke(root, PUBLIC, tool("audit")))
    assert audit == {
        "adds_up": True,
        "issued": BUDGET,
        "places": {"expired": 0, "fees": fees, "held": 0, "people": sum(EXPECTED[stage]), "withdrawn": 0},
    }
    assert sum(EXPECTED[stage]) + fees == BUDGET
    return audit


def book(channel, detail):
    events = [[2, SPONSOR, 0, BUDGET], [7, SPONSOR, BUYER, GROSS], [5, BUYER, 1, PRICE]]
    op, rows = channel(38, events)
    assert op == 38 and rows == [
        [1, 0, BUDGET, 0, 0, 0, 0, 0, 0, 0, 0],
        [1, 0, EXPECTED["paid"][SPONSOR - 1], 0, 0, 0, 0, detail["net"], 0, detail["fee"], 0],
        [1, 0, EXPECTED["done"][BUYER - 1], 1, 0, PRICE, 0, 0, 0, detail["fee"], 0],
    ]
    assert detail["net"] == EXPECTED["paid"][BUYER - 1] and detail["fee"] == EXPECTED["fees"][0]


def replay(steps, expected, trace):
    with TemporaryDirectory() as a, TemporaryDirectory() as b:
        left, right = Path(a), Path(b)
        rc, data = wtn(left, "batch", b"".join(map(delivery.command, steps)))
        result = delivery.native(right, delivery.packet(steps))
        assert rc == result.returncode == 0 and result.stdout == data and not result.stderr
        log, counts = delivery.assertions(steps, data)
        assert review.read(left) == review.read(right) == [b"", log] and log == expected
        trace.update(packed([len(steps), counts, digest(log), digest(data)]))
        return list(map(json.loads, data.splitlines()))


def readback(root, observed, expected, trace):
    checks = [[0, 1, 72, key] for key, *_ in QUESTIONS]
    commands, wire = zip(*(review.render(step) for step in checks + observed))
    seed = review.read(root)
    rc, data = wtn(root, "batch", b"".join(commands))
    assert review.read(root) == seed
    with review.temporary(seed) as candidate:
        p = review.invoke(candidate, review.frame(seed, wire))
        assert rc == p.returncode == 0 and data == p.stdout and not p.stderr
        assert review.read(candidate) == seed
    notes = [
        {
            "statement": {
                "by": PEOPLE[author],
                "kind": "complaint",
                "level": "claimed",
                "name": key,
                "text": text,
            }
        }
        for key, author, text, _ in QUESTIONS
    ]
    assert list(map(json.loads, data.splitlines())) == notes + expected
    trace.update(packed([len(wire), digest(data)]))
    return len(wire)


def exercise(root, channel, eligible, selected):
    trace = sha256()
    steps = [[0, 1, 1, PEOPLE[SPONSOR], BUDGET]]
    assert wtn(root, "batch", delivery.command(steps[0])) == (0, b'{"added":1}\n')
    notes = publish(root, eligible)
    assert replay(steps, review.read(root)[1], trace) == [{"added": 1}]
    seen = readback(root, [], [], trace)
    detail, errors, payment = authorize(root, selected)
    book(channel, detail)
    fees, total = EXPECTED["fees"]
    audit = balances(root, "paid", fees)
    ref = detail["receipt"]
    payment_row = [0, 1, 2, PEOPLE[SPONSOR], PEOPLE[BUYER], GROSS, ref]
    steps.append(payment_row)
    for _, author, _, _ in QUESTIONS:
        steps.append([0, 0, 2, PEOPLE[SPONSOR], PEOPLE[author], GROSS, ref])
    paid_reads = [[0, 1, 34, ref], [0, 1, 32]]
    steps.extend(paid_reads)
    paid = review.read(root)[1]
    rows = replay(steps, paid, trace)
    assert [r["because"] for r in rows[2:-2]] == errors
    assert rows[-2:] == [
        {
            "amount": GROSS,
            "by": PEOPLE[BUYER],
            "claim": ref,
            "payer": PEOPLE[SPONSOR],
            "phase": "given",
            "today": 0,
        },
        audit,
    ]
    claim = ok(invoke(root, PUBLIC, tool("claim", id=ref)))
    assert {k: claim[k] for k in rows[-2]} == rows[-2]
    seen += readback(root, paid_reads, rows[-2:], trace)
    offer = tool("want", id=ORDER, reward=PRICE, rules=RULES)
    bad, good = [tool("give", id=ORDER, text=text) for text in (BAD, GOOD)]
    read = tool("read", id=ORDER)
    seller = ["--as", PEOPLE[SELLER]]
    assert ok(invoke(root, AUTHOR, offer, 1)) == {"receipt": f"offered {ORDER}: {RULES}"}
    steps.append([0, 1, 48, ORDER, PEOPLE[BUYER], PRICE, RULES])
    offered = review.read(root)[1]
    assert replay(steps, offered, trace)[-1] == {"offered": ORDER, "rules": RULES}
    reason = refused(invoke(root, seller, bad))
    steps.append([0, 0, 49, ORDER, PEOPLE[SELLER], BAD])
    assert replay(steps, offered, trace)[-1] == {"error": "refused", "because": reason}
    given = ok(invoke(root, seller, good, 1))
    assert given == {"receipt": f"{ORDER} is paid to {PEOPLE[SELLER]}"}
    body = ok(invoke(root, AUTHOR, read))["value"]
    assert body == GOOD and RULES == "starts " + body.split()[0]
    claim = ok(invoke(root, PUBLIC, tool("claim", id=ORDER)))
    net = EXPECTED["done"][SELLER - 1]
    assert claim["paid"] == {
        "day": 0,
        "earned": net,
        "fee": total - fees,
        "free": 0,
        "gross": PRICE,
        "net": net,
    }
    assert EXPECTED["paid"][BUYER - 1] - EXPECTED["done"][BUYER - 1] == PRICE == EXPECTED["reward_reuse"]
    audit = balances(root, "done", total)
    steps.append([0, 1, 49, ORDER, PEOPLE[SELLER], GOOD])
    reads = [[0, 1, 34, ref], [0, 1, 34, ORDER], [0, 1, 38, ORDER]]
    reads.extend([0, 1, 33, who] for who in PEOPLE[1:])
    reads.append([0, 1, 32])
    steps.extend(reads)
    current, done = review.read(root)
    assert current == notes and done.count(b"\npay ") == 1
    answer = replay(steps, done, trace)
    assert answer[-1 - len(reads)] == {"given": ORDER, "paid_to": PEOPLE[SELLER]}
    expected = [
        rows[-2],
        {key: claim[key] for key in ("by", "claim", "payer", "phase", "today")},
        body,
        *[{"has": n, "today": 0, "who": who} for who, n in zip(PEOPLE[1:], EXPECTED["done"])],
        audit,
    ]
    assert answer[-len(reads) :] == expected
    seen += readback(root, reads, expected, trace)
    key, _, text, _ = QUESTIONS[selected]
    same_calls = [
        tool("complain", id=key, text=text),
        tool("review_reward", id=key, reward=GROSS),
        payment,
        offer,
        bad,
        good,
        read,
    ]
    for row in rpc(root, PUBLIC, same_calls, zyme=True)[1:]:
        absent(row)
    assert review.read(root) == [notes, done]
    return detail["review_id"], (notes, paid, done, trace.hexdigest(), len(answer), seen)


def start(root, role, name):
    (hello,) = rpc(root, role, [])
    return hello["result"]["capabilities"]["experimental"][LINKS]["_links"][name]


def follow(link):
    assert link["method"] in ("tools/list", "tools/call") and link["params"]["_meta"][LINKS] is True
    return link["method"], link["params"]


def linked(root, selected, late, seed, eligible):
    step = [0, 1, 1, PEOPLE[SPONSOR], BUDGET]
    assert wtn(root, "batch", delivery.command(step)) == (0, b'{"added":1}\n')
    status = []

    def ask(record, expected):
        key, author, text, consent = record
        actor = ["--as", PEOPLE[author]]
        request = follow(start(root, actor, "ask"))
        (method,) = invoke(root, actor, request)["result"]["tools"]
        assert method["name"] == "complain" and "public" in method["inputSchema"]["properties"]
        form = method["_meta"][LINKS]["_links"]["form"]
        assert form["requires_consent"] is True and form["params"]["arguments"] == {}
        assert eligible(consent, author, SPONSOR) is True
        form["params"]["arguments"].update(id=key, text=text, public=True)
        result = invoke(root, actor, follow(form), 0)
        assert ok(result) == {"author": PEOPLE[author], "id": key, "status": "published"}
        check = follow(links(result)["status"])
        reply = invoke(root, actor, check)
        row = ok(reply)
        assert row["status"] == expected and row["scope"] == "text"
        assert row["receipt"] == receipt(text)
        status.append((actor, check))

    initial = QUESTIONS[:-1] if late else QUESTIONS
    for record in initial:
        ask(record, "pending")
    queue = follow(start(root, POOL, "queue"))
    active = invoke(root, POOL, queue)
    assert [item["id"] for item in ok(active)["items"]] == [r[0] for r in initial]
    reviews = links(active)["review"]
    assert len(reviews) == len(initial)
    authorizations = []
    for proposal, (key, author, text, _) in zip(reviews, initial):
        assert proposal["fields"][0]["path"] == "/params/arguments/reward"
        proposal["params"]["arguments"]["reward"] = GROSS
        result = invoke(root, POOL, follow(proposal))
        info = ok(result)
        assert (info["id"], info["author"], info["text"]) == (key, PEOPLE[author], text)
        assert info["receipt"] == receipt(text)
        pay = links(result)["review"]
        assert pay["requires_review"] is True
        assert pay["params"]["arguments"] == {"id": key, "review_id": info["review_id"], "reward": GROSS}
        authorizations.append(follow(pay))
    assert len({args["arguments"]["review_id"] for _, args in authorizations}) == len(initial)
    swap = TWIN if selected == PRIMARY else PRIMARY
    name, params = authorizations[selected]
    changed = {**params, "arguments": {**params["arguments"], "id": QUESTIONS[swap][0]}}
    assert refused(invoke(root, POOL, (name, changed))) == "reward changed, review again"
    paid = ok(invoke(root, POOL, authorizations[selected], 1))
    assert paid["status"] == "paid" and paid["id"] == QUESTIONS[selected][0]
    assert paid["receipt"] == receipt(QUESTIONS[selected][2])
    assert refused(invoke(root, POOL, authorizations[swap])).startswith(paid["receipt"])
    if late:
        ask(QUESTIONS[-1], "duplicate")
    (a, read), (b, other), (c, third) = status
    assert a == b == AUTHOR and c != a
    before = review.read(root)
    same = rpc(root, a, [read, other])[1:]
    duplicate = invoke(root, c, third)
    assert not set(links(duplicate)).intersection(
        {"review", "order", "balance", "quote", "reward_demand"}
    )
    rows = list(map(ok, [*same, duplicate]))
    assert rows == [ok(invoke(root, actor, query)) for actor, query in status]
    assert [row["status"] for row in rows] == ["received", "received", "duplicate"]
    assert all(row["scope"] == "text" and row["receipt"] == paid["receipt"] for row in rows)
    assert [row["id"] for row in rows] == [record[0] for record in QUESTIONS]
    assert [row["author"] for row in rows] == [PEOPLE[record[1]] for record in QUESTIONS]
    for field, value in [
        ("sponsor", PEOPLE[SPONSOR]),
        ("gross", GROSS),
        ("fee", EXPECTED["fees"][0]),
        ("net", EXPECTED["paid"][BUYER - 1]),
    ]:
        assert rows[0][field] == rows[1][field] == paid[field] == value and field not in rows[2]
    receipts = {
        (row["sponsor"], row["receipt"]): row["net"] for row in rows if row["status"] == "received"
    }
    assert receipts == {(paid["sponsor"], paid["receipt"]): EXPECTED["paid"][BUYER - 1]}
    empty = invoke(root, POOL, queue)
    assert ok(empty)["items"] == [] and links(empty)["review"] == []
    balances(root, "paid", EXPECTED["fees"][0])
    assert review.read(root) == before == seed
    return params["arguments"]["review_id"], digest(packed(rows))


def candidate(seed):
    setting = SPEC["linked"]
    path, check = (os.environ.get(setting[key]) for key in ("exe", "sha256"))
    if path is None and check is None:
        return None
    assert check and path and Path(path).is_absolute()
    binary = Path(path).resolve(strict=True)
    assert binary.is_file() and digest(binary.read_bytes()) == check
    original = os.environ["WTN"]
    try:
        os.environ["WTN"] = str(binary)
        results = []
        with Channel(ZYME) as channel:
            eligible = gate(channel)
            for late in [False, True]:
                for chosen in [PRIMARY, TWIN]:
                    with TemporaryDirectory() as temp:
                        results.append(linked(Path(temp), chosen, late, seed, eligible))
        assert results[0][0] != results[1][0] and results[2][0] != results[3][0]
        assert len({trace for _, trace in results}) == 1
        assert digest(binary.read_bytes()) == check
        return {
            "sha256": check,
            "runs": len(results),
            "status_sha256": results[0][1],
            "received": 2,
            "duplicate": 1,
            "receipts": 1,
            "net": EXPECTED["paid"][BUYER - 1],
            "queue": 0,
            "unchanged_on_swap": True,
        }
    finally:
        os.environ["WTN"] = original


def main():
    pins = pinned.pins()
    origin = pinned.build()
    supplied = Path(os.environ.get("WTN", origin)).resolve(strict=True)
    assert supplied.samefile(origin) or supplied.read_bytes() == origin.read_bytes()
    os.environ["WTN"] = str(supplied)
    artifacts = [supplied, ZYME, delivery.BINARY, review.BIN]
    before = [digest(p.read_bytes()) for p in artifacts]
    with TemporaryDirectory() as temp:
        root = Path(temp)
        for path in review.META["ledger"]:
            (root / path).touch(mode=0o600)
        available = discovery(root)
    with Channel(ZYME) as channel:
        eligible = gate(channel)
        results = []
        for selected in (PRIMARY, TWIN):
            with TemporaryDirectory() as temp:
                results.append(exercise(Path(temp), channel, eligible, selected))
    (first, original), (second, twin) = results
    assert first != second and original == twin
    notes, paid, done, trace, commands, reads = original
    assert trace == SPEC["trace"]
    linked_result = candidate([notes, paid])
    assert before == [digest(p.read_bytes()) for p in artifacts]
    assert pinned.pins() == pins
    report = {
        "v": SPEC["v"],
        "wtn": pins["wtn"],
        "case": digest(packed(SPEC)),
        "sha256": trace,
        "discovery": available,
        "linked": linked_result,
        "scope": SPEC["scope"],
        "consent": "fixture",
        "authorization": "wtn",
        "review_id_swap": "refused",
        "question_attribution": None,
        "amounts": EXPECTED,
        "unsupported": {
            "wtn": ["complain.public", "reward_status", "reward_queue"],
            "zyme_named_mcp": SPEC["verbs"],
            "zyme_delivery": [
                "complain",
                "review_reward",
                "reward_demand",
                "reward_queue",
                "reward_status",
            ],
        },
        "pair": {
            "mcp_to_delivery": ["market.deals"],
            "seeded_read": review.META["ledger"],
            "different_review_same_files": True,
            "rows": commands,
            "reads": reads,
            "questions": len(QUESTIONS),
            "payments": 1,
            "orders": 1,
        },
        "bytes": [len(notes), len(paid), len(done)],
        "external_income": None,
        "net_income": None,
    }
    output = packed(report)
    assert len(output) < 2048
    print(output.decode())


if __name__ == "__main__":
    main()
