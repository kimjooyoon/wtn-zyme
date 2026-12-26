import json
from pathlib import Path
from tempfile import TemporaryDirectory

import pinned
import source_tree


def reject(f):
    try:
        f()
    except AssertionError:
        return 1
    raise AssertionError


def test():
    project = pinned.ROOT
    with TemporaryDirectory() as temp:
        root = Path(temp)
        pins = pinned.pins()
        files = {}
        rejected = 0
        for name, revision in pins.items():
            dest = root / name
            dest.mkdir()
            source_tree.materialize(name, project.parent / name, revision, dest)
            source_tree.verify(name, dest, revision)
            assert not source_tree.checkout(dest)
            files[name] = source_tree.fingerprint(dest)[0]
            build = dest / "target"
            build.mkdir()
            (build / "artifact").write_bytes(b"0")
            source_tree.verify(name, dest, revision)
            duplicate = build / name
            duplicate.mkdir()
            source_tree.materialize(name, dest, revision, duplicate)
            source_tree.verify(name, duplicate, revision)
            assert not (duplicate / "target").exists()

            def check():
                source_tree.verify(name, dest, revision)

            file = dest / "Cargo.toml"
            original = file.read_bytes()
            file.write_bytes(bytes([original[0] ^ 1]) + original[1:])
            rejected += reject(check)
            file.write_bytes(original)
            file.chmod(0o755)
            rejected += reject(check)
            file.chmod(0o644)
            more = dest / ".extra"
            file.rename(more)
            rejected += reject(check)
            file.write_bytes(original)
            rejected += reject(check)
            more.unlink()
            more.symlink_to(file)
            rejected += reject(check)
            more.unlink()
            rejected += reject(lambda: source_tree.verify(name, dest, "0" * 40))
            check()
        ci = root / "zyme/ci"
        ci.mkdir(parents=True)
        (ci / "peers.json").write_bytes((project / "ci/peers.json").read_bytes())
        pinned.ROOT = ci.parent
        try:
            assert pinned.pins() == pins and pinned.release_pins(True) == pins
            assert list(pinned.release_pins(True)) == ["wtn", "deals", "lines", "needs"]
            assert pinned.release_pins() == {k: v for k, v in pins.items() if k != "needs"}
            for name in pins:
                extra = root / name / "src/extra.rs"
                with extra.open("xb") as file:
                    file.write(b"0")
                rejected += reject(pinned.pins)
                extra.unlink()
        finally:
            pinned.ROOT = project
        assert rejected == 7 * len(pins)
        return [files, rejected]


if __name__ == "__main__":
    print(json.dumps(test(), separators=(",", ":")))
