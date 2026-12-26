from hashlib import sha256
import json
import os
from pathlib import Path
import stat
import subprocess
from tempfile import TemporaryDirectory


if not __debug__:
    raise SystemExit(2)


def checkout(root):
    return os.path.lexists(root / ".git")


def entries(root):
    for file in root.iterdir():
        if file.name in {".git", "target"}:
            continue
        yield file
        if file.is_dir() and not file.is_symlink():
            yield from file.rglob("*")


def fingerprint(root, copy=None):
    assert stat.S_ISDIR(root.lstat().st_mode)
    records = []
    for file in sorted(entries(root)):
        name = file.relative_to(root).as_posix()
        mode = file.lstat().st_mode
        if stat.S_ISDIR(mode):
            continue
        assert stat.S_ISREG(mode), name
        data = file.read_bytes()
        executable = bool(mode & 0o111)
        records.append([name, executable, len(data), sha256(data).hexdigest()])
        if copy is not None:
            destination = copy / name
            destination.parent.mkdir(exist_ok=True, parents=True)
            with destination.open("xb") as out:
                out.write(data)
            destination.chmod(0o755 if executable else 0o644)
    return [len(records), sha256(json.dumps(records, separators=(",", ":")).encode()).hexdigest()]


def verify(name, root, revision, copy=None):
    known = json.loads(Path(__file__).with_name("sources.json").read_bytes())
    assert known[name] == [revision, *fingerprint(root, copy)], name


def materialize(name, root, revision, destination):
    if not checkout(root):
        verify(name, root, revision, destination)
        return
    with TemporaryDirectory(dir=destination.parent) as tmp:
        source = Path(tmp) / "source.tar"
        subprocess.run(
            [
                "git",
                "--no-optional-locks",
                "--no-replace-objects",
                "-C",
                root,
                "archive",
                "--format=tar",
                "--output",
                source,
                revision,
            ],
            check=True,
        )
        subprocess.run(["tar", "-xf", source, "-C", destination], check=True)
