from hashlib import sha256
import json
import os
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory

if __package__:
    from . import source_tree
else:
    import source_tree

ROOT = Path(__file__).resolve().parents[3]
BUILD = Path(__file__).resolve().parent.parent / "target/settlement"


def pins():
    names = {"wtn", "deals", "lines", "needs"}
    wanted = {key: rev for key, _, rev in json.loads((ROOT / "ci/peers.json").read_bytes()) if key in names}
    assert names == wanted.keys()
    for name, rev in wanted.items():
        root = ROOT.parent / name
        if not source_tree.checkout(root):
            source_tree.verify(name, root, rev)
            continue
        args = ["git", "--no-optional-locks", "--no-replace-objects", "-C", root]
        target = rev + "^{commit}" if name == "wtn" else "HEAD"
        assert subprocess.check_output([*args, "rev-parse", "--verify", target]).decode().strip() == rev
        if name != "wtn":
            assert not subprocess.check_output(
                [
                    *args,
                    "status",
                    "--porcelain",
                    "--untracked-files=normal",
                    "--",
                    ".cargo",
                    "build.rs",
                    "src",
                    "Cargo.toml",
                    "Cargo.lock",
                ]
            )
    return wanted


def release_pins(include_needs=False):
    versions = pins()
    root = ROOT.parent / "wtn"
    if source_tree.checkout(root):
        args = ["git", "--no-optional-locks", "--no-replace-objects", "-C", root]
        head = subprocess.check_output([*args, "rev-parse", "HEAD"]).decode().strip()
        if head != versions["wtn"]:
            supplied = Path(os.environ["WTN"]).resolve()
            expected = build()
            assert supplied.samefile(expected) or supplied.read_bytes() == expected.read_bytes()
    names = ("wtn", "deals", "lines")
    if include_needs:
        names += ("needs",)
    return {name: versions[name] for name in names}


def options(binpath):
    release = binpath.parent
    for metadata in (release / ".fingerprint").glob(f"{binpath.name}-*/bin-{binpath.name}.json"):
        key = metadata.parent.name.rsplit("-", 1)[1]
        binary = release / "deps" / (binpath.name.replace("-", "_") + "-" + key)
        if binary.is_file() and (binary.samefile(binpath) or binary.read_bytes() == binpath.read_bytes()):
            data = json.loads(metadata.read_bytes())
            return [data["rustc"], data["rustflags"], data["profile"]]
    return None


def conditions(origin, program, requested):
    a, b = map(options, [origin, program])
    assert a and a == b and a[1] == [], (a, b)
    return {
        "compiler": str(a[0]),
        "flags": a[1],
        "profile": str(a[2]),
        "origin": sha256(origin.read_bytes()).hexdigest(),
        "supplied": sha256(requested.read_bytes()).hexdigest(),
        "candidate": sha256(program.read_bytes()).hexdigest(),
    }


def build():
    commit = pins()["wtn"]
    target = BUILD / ("origin-" + commit)
    program = target / "release/wtn"
    receipt = target / "origin.json"
    if receipt.is_file() and program.is_file():
        if json.loads(receipt.read_bytes()) == [commit, sha256(program.read_bytes()).hexdigest()]:
            opts = options(program)
            if opts and opts[1] == []:
                return program
    BUILD.mkdir(exist_ok=True, parents=True)
    with TemporaryDirectory(dir=BUILD) as directory:
        folder = Path(directory)
        source_tree.materialize("wtn", ROOT.parent / "wtn", commit, folder)
        subprocess.run(
            [
                "cargo",
                "build",
                "--quiet",
                "--offline",
                "--locked",
                "--release",
                "--bin",
                "wtn",
                "--manifest-path",
                folder / "Cargo.toml",
                "--target-dir",
                target,
            ],
            check=True,
            cwd=ROOT,
            env=dict(os.environ, RUSTFLAGS="", CARGO_ENCODED_RUSTFLAGS=""),
        )
        record = folder / "origin.json"
        record.write_text(json.dumps([commit, sha256(program.read_bytes()).hexdigest()]))
        record.replace(receipt)
    return program


if __name__ == "__main__":
    print(build())
