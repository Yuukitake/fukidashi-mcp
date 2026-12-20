"""Build a Linux model archive from the same pinned files as the Qt installer."""
import hashlib
import json
from pathlib import Path
import sys
import tarfile
import tempfile
from urllib.request import urlopen


def package(output: Path, cache: Path | None = None):
    catalog = (Path(__file__).resolve().parents[1] / "qt/ocr_catalog.h").read_text("utf-8")
    packs = json.loads(catalog.split('R"PACK(', 1)[1].split(')PACK"', 1)[0])
    files = {}
    for pack in packs:
        for entry in pack["files"]:
            path = Path(entry["path"])
            if path.is_absolute() or ".." in path.parts or not path.parts:
                raise ValueError(path)
            if files.setdefault(path, entry) != entry:
                raise ValueError(f"Conflicting catalog entries for {path}")
    if not files:
        raise ValueError("Empty model catalog")
    with tempfile.TemporaryDirectory(dir=output.parent) as work:
        archive = Path(work) / "bundle.tar.gz"
        with tarfile.open(archive, "w:gz", compresslevel=1) as tar:
            for path, entry in sorted(files.items()):
                local = Path(work) / "download"
                digest = hashlib.sha256()
                with ((cache / path).open("rb") if cache else urlopen(entry["url"], timeout=120)) as src:
                    with local.open("wb") as dst:
                        while chunk := src.read(1024 * 1024):
                            if dst.tell() + len(chunk) > entry["size"]:
                                raise ValueError(f"Oversized file {path}")
                            digest.update(chunk)
                            dst.write(chunk)
                if local.stat().st_size != entry["size"] or digest.hexdigest() != entry["sha256"]:
                    raise ValueError(f"Verification failed for {path}")
                tar.add(local, arcname=str(Path("models") / path))
        archive.replace(output)
    print(f"Verified {len(files)} files from {len(packs)} packs")


if __name__ == "__main__":
    package(Path(sys.argv[1]), Path(sys.argv[2]) if len(sys.argv) > 2 else None)
