"""Regenerate the exact Point Check source tree included in Point Maker 0.4.6."""
import argparse
import hashlib
import subprocess
import tempfile
import zipfile
from pathlib import Path

BASE_SHA256 = "132520de565548e097f81e9800bf02915b8348bd96e23f8fe9f780e503c3f43b"

def prepare(source, dest):
    patch = Path(__file__).resolve().with_name("0.4.6.patch")
    with tempfile.TemporaryDirectory() as d:
        root = Path(d)
        with source.open("rb") as handle:
            if hashlib.sha256(handle.read()).hexdigest() != BASE_SHA256:
                raise ValueError("expected the nested Point Check source archive from 0.4.5")
            handle.seek(0)
            with zipfile.ZipFile(handle) as archive:
                archive.extractall(root)
        subprocess.run(["git", "-c", "core.autocrlf=false", "apply", "--no-index",
                        "--whitespace=nowarn", str(patch)], check=True, cwd=root)
        dest.mkdir(parents=True, exist_ok=True)
        with zipfile.ZipFile(dest / "GSZKR-Point-Check-source.zip", "w") as z:
            for f in sorted(root.rglob("*")):
                if f.is_file():
                    item = zipfile.ZipInfo(f.relative_to(root).as_posix())
                    z.writestr(item, f.read_bytes(), compress_type=zipfile.ZIP_DEFLATED)

if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path)
    parser.add_argument("dest", type=Path)
    args = parser.parse_args()
    prepare(args.source, args.dest)
