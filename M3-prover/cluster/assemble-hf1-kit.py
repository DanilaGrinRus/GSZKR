#!/usr/bin/env python3
"""Package and re-read the offline HF1 launch kit."""

from gzip import GzipFile
from hashlib import sha256
from importlib import import_module
from io import BytesIO
import json
from pathlib import Path
import tarfile
from tempfile import TemporaryDirectory

queue = import_module("run-hf1-queue")


def pinned(path, digest):
    if queue.sha_file(path) != digest:
        raise ValueError(f"Unexpected source: {path}")
    return path.read_bytes()


def archive_files(archive_path, sources, generated):
    checksums = {name: queue.sha_file(path) for name, path in sources.items()}
    checksums.update({name: sha256(data).hexdigest() for name, data in generated.items()})
    generated["SHA256SUMS.txt"] = "".join(
        f"{digest}  {name}\n" for name, digest in sorted(checksums.items())
    ).encode("ascii")
    checksums["SHA256SUMS.txt"] = sha256(generated["SHA256SUMS.txt"]).hexdigest()
    with archive_path.open("wb") as raw, GzipFile(filename="", mode="wb", fileobj=raw, mtime=0) as compressed:
        with tarfile.open(fileobj=compressed, mode="w|", format=tarfile.USTAR_FORMAT) as archive:
            for name in sorted(checksums):
                with sources[name].open("rb") if name in sources else BytesIO(generated[name]) as stream:
                    member = tarfile.TarInfo(name)
                    member.size = sources[name].stat().st_size if name in sources else len(generated[name])
                    member.mode = 0o755 if name in {"bundle/extend", "bundle/r0vm"} else 0o644
                    archive.addfile(member, stream)
    with tarfile.open(archive_path, "r|gz") as archive:
        for member in archive:
            if not member.isfile() or member.name not in checksums:
                raise ValueError(f"Unexpected archive member: {member.name}")
            digest = sha256()
            with archive.extractfile(member) as stream:
                for chunk in iter(lambda: stream.read(1024 * 1024), b""):
                    digest.update(chunk)
            if digest.hexdigest() != checksums.pop(member.name):
                raise ValueError(f"Archive hash mismatch: {member.name}")
    if checksums:
        raise ValueError(f"Archive members missing: {sorted(checksums)}")


def main():
    root = Path(__file__).resolve().parent
    build = root / "build"
    source = build / "hf1-input"
    bundle = build / "hf1-bundle"
    rehearsal = build / "hf1-rehearsal"
    names = ("batch.elf", "batch.id", "extend", "genesis.state", "join.elf", "join.id", "r0vm", "SHA256SUMS.txt")
    sources = {f"bundle/{name}": bundle / name for name in names}
    for line in (bundle / "SHA256SUMS.txt").read_text(encoding="ascii").splitlines():
        checksum, name = line.split("  ", 1)
        if queue.sha_file(sources[f"bundle/{name}"]) != checksum:
            raise ValueError(f"Unexpected binary: {name}")

    manifest = source / "manifest.json"
    jobs, manifest_hash = queue.read_manifest(manifest)
    if manifest_hash != "e68b9afffc1060e8d9696d165bc1db2d5aa519886066237b51e6e364a5f21007":
        raise ValueError("Unpinned HF1 manifest")
    start = pinned(source / "start.state", "2196ec5231e3a3c3a46b874404050d651426f8086cf608cbaa5a7e3bfbc5eed5")
    end = pinned(source / "end.state", "0e5746c70b3c096d8551247b4e4b0124b0eb9b36e2dadbebb1803b926b2c9564")
    if (len(jobs), jobs[0].first, jobs[-1].last) != (256, 1, 262079):
        raise ValueError("Unexpected range or job count")
    if start != queue.checkpoints(jobs[0].statement)[0] or end != queue.checkpoints(jobs[-1].statement)[1]:
        raise ValueError("Boundaries differ from pinned checkpoints")
    if start != (bundle / "genesis.state").read_bytes():
        raise ValueError("Bundle has a different genesis")
    image = bytes.fromhex((bundle / "join.id").read_text(encoding="ascii").strip())
    if image.hex() != "8a6b7979c2d26e891a41c7fed254e5785f6421e21c406496266e7b4e7c277cf7":
        raise ValueError("Unexpected recursive ImageID")

    for file in (manifest, source / "start.state", source / "end.state"):
        sources[f"input/{file.name}"] = file
    for job in jobs:
        for file in (job.witness, job.journal):
            sources[f"input/{file.name}"] = file
    for name in ("run-hf1-queue.py", "HF1-QUEUE.ru.md", "HF1-START.ru.md"):
        sources[name] = root / name
    smoke_jobs, _ = queue.read_manifest(rehearsal / "manifest.json")
    smoke = json.loads((rehearsal / "manifest.json").read_bytes())
    smoke["last"] = smoke_jobs[0].last
    smoke["jobs"] = smoke["jobs"][:1]
    for file in (smoke_jobs[0].witness, smoke_jobs[0].journal):
        sources[f"smoke/{file.name}"] = file
    workers = {"workers": [
        {"name": f"l4-{number:02d}", "host": f"l4-{number:02d}.example", "user": "root", "port": 22, "gpu": 0}
        for number in range(1, 11)
    ]}
    generated = {
        "final-hf1.expected": queue.ROLL_MAGIC + image + start + end,
        "smoke/manifest.json": (json.dumps(smoke, indent=2) + "\n").encode("ascii"),
        "workers.example.json": (json.dumps(workers, indent=2) + "\n").encode("ascii"),
    }
    target = build / "hf1-launch-kit.tar.gz"
    with TemporaryDirectory(prefix="hf1-package-", dir=build) as temporary:
        pending = Path(temporary) / target.name
        archive_files(pending, sources, generated)
        pending.replace(target)
    result = f"{queue.sha_file(target)}  {target.name}\n"
    target.with_suffix(".gz.sha256").write_text(result, encoding="ascii")
    print(f"files={len(sources) + len(generated)} archive_bytes={target.stat().st_size}\n{result}", end="")


if __name__ == "__main__":
    main()
