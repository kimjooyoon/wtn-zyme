import hashlib
import json
import os
from pathlib import Path
import re
import sys

ROOT = Path(__file__).resolve().parent
sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT.parent / "bindings"))
from zyme import Channel, Fault


def load(name):
    return json.loads((ROOT / name).read_bytes())


PROTOCOL = load("protocol.json")
MODULES = load("modules.json")
JOBS = load("jobs.json")
ZYME = os.environ.get("ZYME") or PROTOCOL["env"]["ZYME"]
U64 = (1 << 64) - 1


def require(ok):
    if not ok:
        raise ValueError


def uint(x):
    require(type(x) is int and 0 <= x <= U64)
    return x


def decimal(s):
    require(type(s) is str and s.isascii() and s.isdecimal())
    return uint(int(s))


def account(s):
    return type(s) is str and re.fullmatch("[a-zA-Z0-9-]{1,64}", s)


def identifier(s):
    return (
        type(s) is str
        and s
        and all(not (c in '#"' or c.isspace() or ord(c) < 32 or 127 <= ord(c) <= 159) for c in s)
    )


def offers(q, sellers=None):
    lines = q["offers"]
    if sellers is None and type(lines) is str:
        lines = lines.splitlines()
    require(type(lines) is list)
    items = []
    for line in lines:
        require(type(line) is str and "\n" not in line and "\r" not in line)
        if line.startswith("# "):
            continue
        words = line.split(" ")
        require(len(words) in (5, 6) and words[0] == "offer" and words[2] == q["payer"])
        amount = decimal(words[3])
        proof = words[-1].startswith(("sha256-", "check-"))
        if sellers is not None:
            prefix = q["need"] + "."
            require(words[1].startswith(prefix) and len(words[1]) > len(prefix))
            require(amount and words[4] != q["payer"] and words[4] in sellers)
            require(proof == (len(words) == 6))
        items.append([amount, int(proof)])
    return items


def snapshot(row):
    now, s = row
    last = s["last_report"]
    require(type(s["pending"]) is bool and type(s["phase"]) is str)
    return [
        int(s["phase"] == "active"),
        s["expires"],
        s["posture_until"],
        s["queued"],
        int(s["pending"]),
        int(last is not None),
        0 if last is None else last,
        now,
    ]


def terms(data):
    p = data["plan"]
    return [decimal(p["price"]["amount"]), p["fee_bps"], p["access_seconds"], data.get("periods", 1)]


class Engine:
    def __init__(self, channel):
        self.channel = channel
        self.current = None
        require(channel()[:2] == [255, PROTOCOL["v"]])
        self.keys = [channel(16, m)[1] for m in MODULES]

    def select(self, index, payer=None):
        if self.current == (index, payer):
            return
        require((index == 4 and type(payer) is str) or (index != 4 and payer is None))
        job = JOBS[index]
        if payer is not None:
            job = [*job[:3], [[2, payer], *job[3][1:]]]
        self.current = None
        _, self.epoch, reads, _ = self.channel(22, job)
        require(reads == ([] if payer is None else ["balance " + payer]))
        self.current = (index, payer)

    def batch(self, index, rows):
        require(index in PROTOCOL["pure"] and type(rows) is list)
        self.select(index)
        flags = PROTOCOL["numeric"][index][4]
        for row in rows:
            require(type(row) is list)
            if flags:
                require(all(row[i] in (0, 1) for i in flags))
        out = []
        for start in range(0, len(rows), 4096):
            out.extend(self.channel(9, self.epoch, rows[start : start + 4096])[2])
        return out

    def names(self, rows):
        points = []
        widths = []
        for s, limit in rows:
            size = len(s.encode())
            chars = dict.fromkeys(s or "-")
            widths.append(len(chars))
            points.extend([ord(c), size, limit] for c in chars)
        tests = iter(self.batch(2, points))
        return [[min(next(tests)[0] for _ in range(width))] for width in widths]

    def prices(self, groups):
        totals = [[0, 0] for _ in groups]
        for step in range(max(map(len, groups), default=0)):
            active = [i for i, lines in enumerate(groups) if step < len(lines)]
            rows = [totals[i] + groups[i][step] for i in active]
            for i, value in zip(active, self.batch(3, rows)):
                totals[i] = value
        return totals

    def quotes(self, rows):
        totals = self.prices([offers(q) for q, _ in rows])
        out = []
        for (q, balance), total in zip(rows, totals):
            self.select(4, q["payer"])
            earned = balance["can_withdraw"]
            args = total + [balance["has"] if earned is None else earned]
            _, self.epoch, values = self.channel(1, self.epoch, [balance], args)
            out.append(total + [int(x) for _, x in values])
        return out

    def limits(self, seller):
        options = seller["options"]
        if type(options) is not list or not account(seller["agent"]) or not 1 <= len(options) <= 256:
            return []
        rows = [[seller["budget"], x["cost"], x["capacity"]] for x in options]
        limits = [x for x, in self.batch(6, rows)]
        return limits if all(limits) else []

    def route(self, row):
        policy, quotes = row
        agent, sellers, values = (policy[k] for k in ("agent", "sellers", "values"))
        require(account(agent) and type(sellers) is list and 1 <= len(sellers) <= 256)
        require(all(map(identifier, sellers)) and type(values) is dict)
        require(type(quotes) is list and len(quotes) <= 256)
        bounds = [uint(policy[k]) for k in ("budget", "reserve", "max_stake")]
        candidates = []
        for i, q in enumerate(quotes, 1):
            try:
                require(identifier(q["need"]) and q["payer"] == agent)
                require("error" not in q and "offer_source" not in q)
                require(q["refused"] is None and q["warnings"] == [] and uint(q["shortfall"]) == 0)
                value = uint(values[q["need"]])
                fields = [uint(q[k]) for k in ("cost", "stake", "balance")]
            except (KeyError, ValueError, TypeError):
                continue
            candidates.append((i, fields + bounds + [value], q))
        scores = self.batch(7, [v for _, v, _ in candidates])
        for (score,), (i, fields, q) in sorted(
            zip(scores, candidates), key=lambda pair: pair[0], reverse=True
        ):
            if not score:
                break
            try:
                free = uint(q["spend"]["free"])
                require(free + uint(q["spend"]["earned"]) == fields[0])
                items = offers(q, sellers)
                raw = "\n".join(["wtn quote v2", str(free), *q["offers"]])
                require(hashlib.sha256(raw.encode()).hexdigest() == q["quote_id"])
                if self.prices([items])[0] == fields[:2]:
                    return [i, score]
            except (KeyError, ValueError, TypeError):
                continue
            except Fault as exc:
                if exc.args[0] != 7:
                    raise
        return [0, 0]

    def request(self, frame):
        require(type(frame) is list)
        if not frame:
            return [255, PROTOCOL["v"], PROTOCOL]
        op, i, *args = frame
        require(type(op) is int and uint(i) < len(JOBS))
        if op == 20:
            job = JOBS[i]
            if args:
                require(i == 1 and len(args) == 1 and uint(args[0]) == 1)
                job = [*job[:3], [node for node in job[3] if node[0] != 48]]
            return self.channel(20, job)
        (rows,) = args
        require(type(rows) is list)
        if op == 0:
            result = self.batch(i, rows)
        else:
            require(op == 1)
            if i == 2:
                result = self.names(rows)
            elif i == 4:
                result = self.quotes(rows)
            elif i == 5:
                result = self.batch(i, list(map(snapshot, rows)))
            elif i == 6:
                result = list(map(self.limits, rows))
            elif i == 7:
                result = list(map(self.route, rows))
            elif i == 8:
                result = self.batch(i, list(map(terms, rows)))
            else:
                raise ValueError
        return [op, i, result]


if __name__ == "__main__":
    with Channel(ZYME) as channel:
        engine = Engine(channel)
        for line in sys.stdin.buffer:
            try:
                reply = engine.request(json.loads(line))
            except Fault as exc:
                reply = [-1, *exc.args]
            except (ValueError, TypeError, KeyError, IndexError, AttributeError, RecursionError):
                reply = [-1, 27, 0]
            print(json.dumps(reply, separators=(",", ":")), flush=True)
