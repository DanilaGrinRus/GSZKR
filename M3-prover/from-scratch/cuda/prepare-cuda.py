"""Download the NVIDIA CUDA compiler and runtime into ./build/cuda, with checksums.

Takes cuda_cccl, cuda_cudart, cuda_nvcc (and cuda_nvvm if listed) for
linux-x86_64 from NVIDIA's redistributable manifest of the version below.
Sizes and SHA-256 come from that manifest and are checked for every archive.
Nothing is installed system-wide.
"""
import hashlib
import json
from pathlib import Path, PurePosixPath
import sys
import tarfile
from urllib.request import urlopen

ROOT = Path(__file__).resolve().parent / "build" / "cuda"
BASE = "https://developer.download.nvidia.com/compute/cuda/redist/"
VERSION = "12.9.1"


def unprefix(member, destination):
    parts = PurePosixPath(member.name).parts
    if len(parts) <= 1:
        return None
    name = "/".join(parts[1:])
    if member.islnk():
        target = PurePosixPath(member.linkname).parts
        if len(target) < 2 or target[0] != parts[0]:
            raise ValueError("hard link is outside its CUDA archive")
        member = member.replace(linkname="/".join(target[1:]))
    return tarfile.data_filter(member.replace(name=name), destination)


def fetch(metadata, directory):
    relative = PurePosixPath(metadata["relative_path"])
    assert not relative.is_absolute() and ".." not in relative.parts
    size = int(metadata["size"])
    assert 0 < size <= 500_000_000
    destination = directory / relative.name
    digest = hashlib.sha256()
    if destination.exists():
        with destination.open("rb") as stream:
            while data := stream.read(1024 * 1024):
                digest.update(data)
        if destination.stat().st_size == size and digest.hexdigest() == metadata["sha256"]:
            return destination
    digest = hashlib.sha256()
    partial = destination.with_suffix(".partial")
    written = 0
    with urlopen(BASE + str(relative), timeout=90) as response, partial.open("wb") as stream:
        while data := response.read(1024 * 1024):
            written += len(data)
            if written > size:
                raise ValueError("CUDA archive exceeds its manifest size")
            digest.update(data)
            stream.write(data)
    if written != size or digest.hexdigest() != metadata["sha256"]:
        raise ValueError("CUDA archive does not match its manifest")
    partial.replace(destination)
    return destination


def fix_glibc_declarations(toolkit):
    # The CUDA 12.9 declarations predate the C23 prototypes of glibc 2.41.
    # The correction stays inside the extracted toolkit.
    path = toolkit / "include" / "crt" / "math_functions.h"
    data = path.read_bytes()
    for signature in (b"sinpi(double x)", b"cospi(double x)",
                      b"sinpif(float x)", b"cospif(float x)"):
        original = signature + b";"
        fixed = signature + b" noexcept(true);"
        if data.count(original) == 1:
            data = data.replace(original, fixed, 1)
        elif data.count(fixed) != 1:
            raise ValueError(f"unexpected CUDA declaration: {signature!r}")
    temp = path.with_suffix(".tmp")
    temp.write_bytes(data)
    temp.replace(path)


def main():
    archives = ROOT / "archives"
    toolkit = ROOT / "toolkit"
    if sys.argv[1:] == ["--fix-glibc-only"]:
        fix_glibc_declarations(toolkit)
        return
    archives.mkdir(parents=True, exist_ok=True)
    manifest_file = archives / "manifest.json"
    if not manifest_file.exists():
        with urlopen(f"{BASE}redistrib_{VERSION}.json", timeout=60) as response:
            payload = response.read(256 * 1024 + 1)
        if len(payload) > 256 * 1024:
            raise ValueError("unexpected CUDA manifest size")
        manifest_file.write_bytes(payload)
    manifest = json.loads(manifest_file.read_bytes())
    assert manifest["release_label"] == VERSION
    toolkit.mkdir(exist_ok=True)
    required = ["cuda_cccl", "cuda_cudart", "cuda_nvcc"]
    if "cuda_nvvm" in manifest:
        required.append("cuda_nvvm")
    for name in required:
        info = manifest[name]["linux-x86_64"]
        archive = fetch(info, archives)
        with tarfile.open(archive) as source:
            source.extractall(toolkit, filter=unprefix)
        print(f"{name} sha256={info['sha256']} archive_bytes={info['size']}", flush=True)
    fix_glibc_declarations(toolkit)


if __name__ == "__main__":
    main()
