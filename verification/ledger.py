import hashlib
import json
import os
from pathlib import Path
import struct
import subprocess
import sys
import tempfile

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "bindings"))
from zyme import Channel, Fault

z = os.environ.get("ZYME", "target/release/wtn-zyme")
wtn = os.environ.get("WTN", "../wtn/target/debug/wtn")


def build(src, mode="12"):
    return subprocess.check_output([z, mode], input=bytes(src))


with Channel(z) as c:
    _, entries, domains = c(28)
    assert len(entries) == 9 and set(domains).issubset(map(str, range(9)))
    for index, key, n, queries, mask, signature in entries:
        _, digest, bundle = c(29, index)
        assert digest == key and mask == int(index == 4)
        _, src, lock = c(21, digest, bundle)
        assert c(19, bundle[1]) == [19, src, n, queries, mask, lock]
        result = build(src)
        assert result == bytes(c(26, src)[1]) == build(src, "10")
        print(json.dumps([index, digest, len(result), hashlib.sha256(result).hexdigest()]))
    try:
        c(29, len(entries))
    except Fault as e:
        assert e.args == (28, len(entries))
    else:
        raise AssertionError

src = bytes([10, 0, 10, 1, 35, 54])
denied = subprocess.run([z, "12"], input=src, capture_output=True, env={"PATH": ""})
assert denied.returncode == 1 and not denied.stdout and json.loads(denied.stderr)[0] == 34
wasm = build(src)
assert len(wasm) <= 4096
with tempfile.TemporaryDirectory() as d:
    def add(line, ok=True):
        r = subprocess.run([wtn, d, "add", line], capture_output=True)
        assert r.returncode == (0 if ok else 1)
        v = json.loads(r.stdout)
        assert v == {"added": 1} if ok else v["error"] == "refused"

    def snapshot():
        rows = subprocess.check_output([wtn, d, "snapshot", "-"], input=b"balance b\nclaim x\n")
        return [json.loads(x) for x in rows.splitlines()]

    add("check " + wasm.hex())
    add("deposit a 100")
    add("offer x a 20 b check-" + hashlib.sha256(wasm).hexdigest())
    initial = snapshot()
    add("prove x b " + struct.pack("<QQ", 3, 4).hex(), False)
    assert snapshot() == initial
    add("prove x b " + struct.pack("<QQ", 5, 4).hex())
    balance, claim = snapshot()
    assert balance["has"] == 19 and claim["phase"] == "paid"
    print(json.dumps([len(wasm), balance["has"], claim["phase"]]))
