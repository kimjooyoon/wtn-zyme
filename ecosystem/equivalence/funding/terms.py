import json

from verify_funding import (
    BIN,
    CASES,
    HERE,
    digest,
    groups,
    packed,
    ref,
    reference,
    snapshot,
    temporary,
    untouched,
)

META = json.loads((HERE / "terms.json").read_bytes())


def histories():
    source = reference(list(groups(META["groups"])))
    lines = source.splitlines()
    yield source

    def change(i, line):
        return b"\n".join([*lines[:i], line, *lines[i + 1 :]]) + b"\n"

    for i, start, stop, values in META["edit"]:
        fields = lines[i].split(b" ")
        assert 0 <= start < stop <= len(fields)
        for value in values:
            yield change(i, b" ".join([*fields[:start], value.encode(), *fields[stop:]]))
    for i in META["space"]:
        line = lines[i]
        yield change(i, line.replace(b" ", b"  ", 1))
        yield change(i, line + b" ")
        yield change(i, line + b"\t")
    for tail in META["post"]:
        yield source + reference(tail)


def check(frame, raw):
    pair = [b"", raw]
    query = CASES[META["query"]]
    assert query[:3] == [0, ["0"], 1]
    with temporary(pair) as root:
        want = None
        for exe in dict.fromkeys([ref.ORIGIN, ref.WTN]):
            p = snapshot(root, b"funds 0\n", exe)
            value = p.returncode, p.stdout, p.stderr
            assert p.returncode in (0, 1) and not p.stderr and (want is None or want == value)
            want = value
            untouched(root, pair)
        direct = 1
        for mode in (0, 1, 2):
            p = ref.run(root, [BIN, "3"], frame(pair, query, mode))
            got = p.returncode, p.stdout, p.stderr
            if mode == 1 and got == (1, b"", b"[-1,26,0]\n"):
                direct = 0
            else:
                assert got == want, (digest(raw), mode, got[1][:80], want[1][:80])
            untouched(root, pair)
    assert not want[0] or (not direct and json.loads(want[1])["error"] == "refused")
    reasons = json.loads(want[1])["because"].splitlines() if want[0] else []
    assert bool(reasons) == bool(want[0])
    return [digest(raw), want[0], digest(want[1]), direct], reasons


def evidence(frame):
    name, stamp = META["base"]
    assert digest((HERE / name).read_bytes()) == stamp
    rows = []
    for raw in histories():
        row, reasons = check(frame, raw)
        rows.append(row)
        if reasons:
            extended, all_reasons = check(frame, raw + reference(META["after"]))
            assert all_reasons[: len(reasons)] == reasons
            start = raw.count(b"\n") + 1
            tail = all_reasons[len(reasons) :]
            assert len(tail) == len(META["after"])
            assert all(reason.startswith(f"line {i}: ") for i, reason in enumerate(tail, start))
            rows.append(extended)
    assert len(rows) == len({row[0] for row in rows})
    return {
        "cases": len(rows),
        "refused": sum(row[1] for row in rows),
        "project": sum(row[3] for row in rows),
        "sha256": digest(packed(rows)),
    }


def verify(frame):
    result = evidence(frame)
    assert result == META["expected"], result
    return result
