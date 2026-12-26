import json
import os
import subprocess
from hashlib import sha256
from pathlib import Path

if not __debug__:
    raise SystemExit(1)

ROOT = Path(__file__).resolve().parent
WTN = os.environ.get("WTN", "../wtn/target/debug/wtn")
ZYME = os.environ.get("ZYME", "target/release/wtn-zyme")
BRIDGE = ROOT / "target/release/wtn-zyme-bridge"
ALL = (511, 0, 65535, 0, 65535, 0, 65535, 1 << 56, 4000000000, 65536)
EMPTY = list(sha256(b"").digest())


def encode(packet):
    return (json.dumps(packet, separators=(",", ":")) + "\n").encode()


def commands(items):
    return ("\n".join(items) + "\n").encode()


def argv(directory, scope=ALL):
    if scope is None:
        return [BRIDGE, "0", directory]
    return [BRIDGE, "3", directory, *map(str, scope)]


def environment(directory):
    return dict(os.environ, LINES_KEYS=str(directory / "keys"), LINES_CACHE=str(directory / "cache"))


def ledger(directory):
    return directory / "market.deals"


def zyme(frame):
    packet = json.loads(subprocess.check_output([ZYME, "0"], input=encode(frame)))
    assert packet[0] == frame[0], packet[:1]
    return packet[1]


def program():
    return zyme([19, json.loads((ROOT / "program.json").read_bytes())])


def split(events):
    return [[op, who, arg, n // 2, n - n // 2] for op, who, arg, n in events]


def statements(events):
    for op, who, arg, n in events:
        if op == 2:
            yield f"deposit a{who} {n}"
        elif op == 3:
            yield f"grant a{who} {n}"
        elif op == 4:
            yield f"withdraw a{who} {n}"
        elif op == 5:
            yield f"offer c{arg} a{who} {n}"
        elif op == 6:
            yield f"cancel c{arg} a{who}"
        elif op == 7:
            yield f"pay a{who} a{arg} {n}"
        elif op == 8:
            yield f"claim c{arg} a{who}"
        else:
            raise ValueError(op)


def balance(answer):
    earned = answer["can_withdraw"]
    if earned is None:
        earned = answer["has"]
    return [answer["has"] - earned, earned]


def block(events, code, revision=EMPTY):
    from struct import pack
    header = bytes(revision) + pack("<IH", len(events), len(code)) + bytes(code)
    return header + b"".join(pack("<5Q", *r) for r in split(events))


def compact(directory, scope=ALL, project=False):
    return [BRIDGE, "6" if project else "4", directory, *map(str, scope)]


def balances(queries):
    from struct import pack
    return pack("<I", len(queries)) + b"".join(pack("<H", q[1]) for q in queries)
