import json
import os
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
    with ThreadPoolExecutor(4) as pool:
        roots = list(pool.map(fetch, rows))
    for directory in roots[:4]:
        subprocess.check_call(["cargo", "fetch", "--locked", "--target", "x86_64-unknown-linux-gnu"], cwd=directory)
    subprocess.check_call(["cargo", "build", "--locked", "--bin", "wtn"], cwd=roots[0],
                          env=dict(os.environ, CARGO_PROFILE_DEV_OPT_LEVEL="0", CARGO_PROFILE_DEV_DEBUG="0"))
