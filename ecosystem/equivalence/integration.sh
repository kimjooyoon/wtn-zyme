set -eu
dir=ecosystem/equivalence
export PYTHONOPTIMIZE=0
if [ "${ZYME_PIN_SCOPE:-}" != 1 ] && { [ -e ../needs/.git ] || [ -e ../deals/.git ] || [ -e ../lines/.git ]; }; then
    PYTHONOPTIMIZE=0 exec python3 -B "$dir/settlement/source_scope.py" 0 "$@"
fi
python3 -B "$dir/settlement/source_test.py" >/dev/null
if [ -z "${WTN:-}" ]; then
    WTN=$(python3 -B "$dir/settlement/pinned.py")
fi
export WTN
exec python3 -B - "$dir" <<'PY'
import json
from pathlib import Path
import subprocess
import sys
from time import monotonic_ns

folder = Path(sys.argv[1])
readers = ("order", "review", "settle", "chain", "projection", "funding")
result = {}
for unit in ("phase_stream", "then", "then_pack", "delivery", *readers):
    before = monotonic_ns()
    raw = subprocess.check_output(["sh", folder / (unit + ".sh")])
    assert len(raw.splitlines()) == 1
    report = json.loads(raw)
    assert report
    result[unit] = [monotonic_ns() - before, report]
for unit in readers:
    query = b'[52,{"get":1,"take":1,"tokens":2048}]\n'
    raw = subprocess.check_output(["sh", folder / (unit + ".sh"), "52"], input=query, timeout=20)
    op, page = json.loads(raw)
    assert op == 52 and page["ref"] == page["n"] == len(page["data"]) == 1
    row = page["data"][0]
    assert row["sha256"] == result[unit][1]["sha256"], unit
    assert all(result[unit][1][k] == v for k, v in row.items()), unit
print(json.dumps(result, ensure_ascii=False, allow_nan=False, separators=(",", ":")))
PY
