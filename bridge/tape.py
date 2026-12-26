from struct import pack
from hashlib import sha256
from common import ALL, BRIDGE, EMPTY, ROOT, ZYME, commands, encode, environment, ledger, statements, zyme
import json
import subprocess


def command(root, scope=ALL):
    return [BRIDGE, "69", root, *map(str, scope)]


def body(events, mask=2047):
    return pack("<H", mask) + b"".join(pack("<BHHI", *row) for row in events)


def simulate(payload):
    frame = bytes([147, 51, 69, 198]) + pack(">I", len(payload)) + payload
    return pack("<I", len(frame)) + frame


def simulated(rows):
    return pack("<I", len(rows)+8) + bytes([147, 51, 69, 198]) + pack(">I", len(rows)) + rows


def output(rows, mask=2047):
    widths = (1, 6, 6, 1, 4, 4, 6, 6, 6, 6, 6)
    columns = [(i, w) for i, w in enumerate(widths) if mask & (1 << i)]
    return b"".join(row[i].to_bytes(w, "little") for row in rows for i, w in columns)


def verify(root):
    events = [[2, 65535, 0, 10**9]] * 6 + [
        [3, 0, 0, 39], [5, 0, 65535, 30], [1, 65535, 65535, 0], [6, 2, 65535, 0],
        [6, 0, 65535, 0], [7, 65535, 0, 18], [4, 65535, 0, 20], [0, 0, 0, 0],
        [8, 0, 65535, 9], [2, 0, 0, 2**32-1], [255, 65535, 65535, 0],
    ]
    asks = [[0, 65535, 0, 0], [1, 0, 65535, 0], [0, 0, 0, 0]]
    receipts = zyme([38, events+asks])
    accepted = [e for e, r in zip(events, receipts) if e[0] > 1 and r[0]]
    data = commands(statements(accepted))
    version = sha256(data).digest()
    debit = sum(e[3] for e in accepted)
    count = len(accepted)
    env = environment(root)
    view = command(root, ())
    append = command(root)
    expected = output(receipts[:len(events)])
    raw = body(events)
    assert subprocess.check_output([ZYME], input=simulate(raw)) == simulated(expected)
    descriptor = json.loads(subprocess.check_output([ZYME, "0"], input=encode([51,69])))
    assert descriptor[:4] == [51,69,1,[0,65536,2047]]
    schema = json.loads((ROOT.parent / "ecosystem/protocol.json").read_bytes())
    assert [[51,69],descriptor] in schema["exchange"]
    assert json.loads(subprocess.check_output([ZYME, "0"],input=encode([51])))[:3] == schema["rx"][:3]
    preview = bytes([1])+bytes(EMPTY)+raw
    write = bytes([3])+preview[1:]
    reply = subprocess.check_output(append, input=preview, env=env)
    assert reply == bytes(EMPTY)+pack("<4Q", ALL[7], ALL[9], debit, count)+expected
    assert ledger(root).read_bytes() == b""

    def reject(cmd, payload, code):
        before = ledger(root).read_bytes()
        p = subprocess.run(cmd, input=payload, capture_output=True, env=env)
        assert p.returncode and not p.stdout and json.loads(p.stderr)[:2] == [-1, code]
        assert ledger(root).read_bytes() == before

    reject(append, write[:-1], 25)
    reject(append, write+b"x", 25)
    reject(append, write[:33]+body(events, 0), 27)
    reject(append, write[:33]+body(events, 2049), 27)
    reject(append, write[:33]+body([[2,0,0,1]]*65537), 25)
    reject(view, write, 18)
    reject(view, bytes([0])+raw, 18)
    reject(command(root, (*ALL[:7],debit-1,*ALL[8:])),write,18)
    reject(command(root, (*ALL[:-1],count-1)),write,18)
    reply = subprocess.check_output(append, input=write, env=env)
    assert reply == version+pack("<4Q", ALL[7]-debit, ALL[9]-count, debit, count)+expected
    reject(append, write, 19)
    for mask in [1, 7, 57, 2047]:
        answer = subprocess.check_output(view, input=bytes([0])+body(asks,mask), env=env)
        assert answer == version+bytes(32)+output(receipts[-len(asks):],mask)
    assert ledger(root).read_bytes() == data
    return [len(events),count,len(asks),len(raw),len(expected),sha256(expected).hexdigest()]
