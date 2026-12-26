set -eu
dir=ecosystem/equivalence
export PYTHONOPTIMIZE=0
if [ -z "${WTN:-}" ]; then
    WTN=$(python3 -B "$dir/settlement/pinned.py")
fi
export WTN
python3 -B - "$dir" <<'PY'
import json
from pathlib import Path
import subprocess
import sys
from time import monotonic_ns

folder = Path(sys.argv[1])
result = {}
for unit in ("phase_stream", "then", "then_pack", "delivery", "order", "review", "settle", "chain"):
    before = monotonic_ns()
    raw = subprocess.check_output(["sh", folder / (unit + ".sh")])
    assert len(raw.splitlines()) == 1
    report = json.loads(raw)
    assert report
    result[unit] = [monotonic_ns() - before, report]
print(json.dumps(result, ensure_ascii=False, allow_nan=False, separators=(",", ":")))
PY
