import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "bindings"))
from zyme import Channel, Fault


def require(cond, code=27):
    if not cond:
        raise Fault(code, 0)


def solve(query):
    p = subprocess.run(["z3", "-T:15", "-in"], input=query.encode(), capture_output=True, timeout=20)
    require(p.returncode == 0, 34)
    return p.stdout


def witness(c, left, right):
    _, n, query = c(27, left, right)
    digest = hashlib.sha256(query.encode()).hexdigest()
    answer = solve(query)
    if answer == b"unsat\n":
        return digest, None
    require(answer == b"sat\n", 34)
    names = " ".join(f"p{i}" for i in range(n))
    data = solve(query + f"(get-value ({names}))\n")
    values = re.findall(rb"\(p([0-9]+)\s+#x([0-9a-fA-F]{16})\)", data)
    require(data.startswith(b"sat\n") and [int(i) for i, _ in values] == list(range(n)), 34)
    args = [int(word, 16) for _, word in values]
    a, b = (c(34, src, args, [])[3] for src in (left, right))
    require(a != b and (a[0] == 1 or b[0] == 1), 34)
    return digest, [args, a, b]


def refine(c, src, seed, constants, ops, limit):
    require(type(seed) is list and 2 <= len(seed) <= 16)
    require(type(limit) is int and 1 <= limit <= 100000)
    _, (version, reads, code, roots, pool, dag) = c(12, src)
    require(not reads and not pool and dag[1] == 0 and len(roots) == 1, 26)
    n = max((a for op, a, _ in code if op == 10), default=-1) + 1
    require(1 <= n <= 8 and len(code) <= 512, 4)
    samples = []
    for row in seed:
        status, out = c(34, src, row, [])[3]
        require(status == 1, 7)
        samples.append([row, out[0][1]])
    history = []
    remaining = limit
    while remaining and len(samples) <= 16:
        _, counts, candidate = c(33, samples, constants, ops, remaining)
        if candidate[0] == -1:
            history.append([counts, None, None, None])
            return [37, 0, history, candidate]
        _, tried, definition, key = candidate
        remaining -= tried
        require(c(16, definition) == [16, key], 31)
        cells = [[10, i] for i in range(n)] + [[12, 0, *range(n)], [48 if roots[0][0] == 0 else 54, n]]
        bundle = c(20, [1, 0, [key], cells])
        query, counter = witness(c, src, bundle[2][3])
        history.append([counts, key, query, counter])
        if counter is None:
            return [37, 1, history, bundle]
        row, target, _ = counter
        if target[0] != 1:
            return [37, 0, history, target]
        samples.append([row, target[1][0][1]])
    return [37, 0, history, [-1, 32, limit - remaining]]


if __name__ == "__main__":
    try:
        raw = sys.stdin.buffer.read(1048577)
        require(len(raw) <= 1048576, 4)
        args = json.loads(raw)
        require(type(args) is list and len(args) == 5)
        z = os.environ.get("ZYME", "target/release/wtn-zyme")
        with Channel(z) as agent:
            result = refine(agent, *args)
        if result[1]:
            wasm = subprocess.check_output([z, "12"], input=bytes(result[3][2][3]), timeout=20)
            result.append(hashlib.sha256(wasm).hexdigest())
        print(json.dumps(result, separators=(",", ":")))
    except Fault as exc:
        print(json.dumps([-1, *exc.args]))
        sys.exit(1)
    except (OSError, subprocess.SubprocessError):
        print("[-1,34,0]")
        sys.exit(1)
    except (ValueError, TypeError, RecursionError):
        print("[-1,27,0]")
        sys.exit(1)
