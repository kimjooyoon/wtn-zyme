import json
import os
import shutil
import sys
from pathlib import Path
import subprocess
from concurrent.futures import ThreadPoolExecutor


def fetch(row):
    directory, project, revision = row
    assert directory in {"wtn", "wtn-scale", "wtn-mdm", "wtn-vpn", "deals", "needs", "lines"}
    assert project == ("wtn" if directory == "wtn-scale" else directory)
    root = Path("..") / directory
    root.mkdir()
    repo = "https://github.com/kimjooyoon/" + project + ".git"
    for args in [["init", "-q"], ["fetch", "-q", "--no-tags", "--depth=1", repo, revision],
                 ["checkout", "-q", "--detach", "FETCH_HEAD"]]:
        subprocess.check_call(["git", *args], cwd=root)
    assert subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=root).decode().strip() == revision
    return root


if __name__ == "__main__":
    rows = json.loads(Path("ci/peers.json").read_bytes())
    phase = sys.argv[1] if len(sys.argv) == 2 else "all"
    assert phase in ("0", "1", "all")
    if phase != "1":
        with ThreadPoolExecutor(4) as pool:
            roots = list(pool.map(fetch, rows))
    if phase == "0":
        sys.exit()
    roots = [Path("..") / row[0] for row in rows]
    for directory, (_, _, revision) in zip(roots, rows):
        assert subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=directory).decode().strip() == revision
    exe = roots[0] / "target/release/wtn"
    if os.getenv("ZYME_REFS") == "hit":
        exe.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2("target/refs/release", exe)
    else:
        host = subprocess.check_output(["sh", "ci/arm.sh", "target"], text=True).strip()
        for directory in roots[:4]:
            subprocess.check_call(["cargo", "fetch", "--locked", "--target", host], cwd=directory)
        subprocess.check_call(["cargo", "build", "--locked", "--release", "--bin", "wtn"], cwd=roots[0])
        if os.getenv("ZYME_REFS") == "miss":
            shutil.copy2(exe, "target/refs/release")
