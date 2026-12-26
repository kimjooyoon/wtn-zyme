import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
from tempfile import TemporaryDirectory

import pinned
import source_tree

ROOT = pinned.ROOT
BASE = ROOT / "ecosystem/equivalence"


def heads(root, pins):
    result = {}
    for name in pins:
        peer = root.parent / name
        if source_tree.checkout(peer):
            result[name] = (
                subprocess.check_output(
                    [
                        "git",
                        "--no-optional-locks",
                        "--no-replace-objects",
                        "-C",
                        peer,
                        "rev-parse",
                        "--verify",
                        "HEAD",
                    ]
                )
                .decode()
                .strip()
            )
    return result


def prepare(root, pins):
    for name, rev in pins.items():
        dest = root.parent / name
        dest.mkdir()
        source_tree.materialize(name, ROOT.parent / name, rev, dest)
        source_tree.verify(name, dest, rev)
    root.mkdir()
    for folder in ("bindings", "ci", "ecosystem", "proof", "src", "streams"):
        shutil.copytree(
            ROOT / folder,
            root / folder,
            symlinks=True,
            ignore=shutil.ignore_patterns(".git", "target", "__pycache__"),
        )
    for name in ("Cargo.toml", "Cargo.lock", "abi.json", "protocol.json", "std.json"):
        shutil.copy2(ROOT / name, root / name)
    (root / "ecosystem/equivalence/target").symlink_to(BASE / "target", target_is_directory=True)


def run(mode, argv):
    scripts = {"0": "integration.sh", "1": "funding.sh", "2": "question.sh"}
    assert mode in scripts and (not argv or (mode == "1" and argv in (["10"], ["11"], ["12"])))
    script = scripts[mode]
    command = ["sh", "ecosystem/equivalence/" + script, *argv]
    pins = {
        key: rev
        for key, _, rev in json.loads((ROOT / "ci/peers.json").read_bytes())
        if key in {"deals", "lines", "needs", "wtn"}
    }
    assert len(pins) == 4 and Path.cwd() == ROOT
    current = heads(ROOT, pins)
    if all(current.get(k, pins[k]) == pins[k] for k in ("needs", "lines", "deals")):
        os.environ["ZYME_PIN_SCOPE"] = "1"
        os.execvp(command[0], command)
    env = dict(os.environ, PYTHONOPTIMIZE="0")
    for key in ("ZYME", "WTN"):
        if env.get(key):
            env[key] = str(Path(env[key]).resolve(strict=True))
    if not env.get("ZYME") and (ROOT / "target/release/wtn-zyme").is_file():
        env["ZYME"] = str(ROOT / "target/release/wtn-zyme")
    (BASE / "target").mkdir(exist_ok=True)
    with TemporaryDirectory(dir=BASE / "target") as tmp:
        root = Path(tmp) / "zyme"
        prepare(root, pins)
        if env.get("WTN") and current.get("wtn", pins["wtn"]) != pins["wtn"]:
            pinned.ROOT = root
            try:
                assert Path(env["WTN"]).read_bytes() == pinned.build().read_bytes()
            finally:
                pinned.ROOT = ROOT
        result = subprocess.run(command, cwd=root, env=env)
        for name, rev in pins.items():
            source_tree.verify(name, root.parent / name, rev)
        return result.returncode


if __name__ == "__main__":
    sys.exit(run(sys.argv[1], sys.argv[2:]))
