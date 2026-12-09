#!/usr/bin/env python3
"""Run, resume and assemble verified Grin header-proof batches on Linux."""

from argparse import ArgumentParser
from collections import deque
from concurrent.futures import FIRST_COMPLETED, ThreadPoolExecutor, wait
from contextlib import contextmanager
from dataclasses import dataclass, replace
from hashlib import sha256
from pathlib import Path
from selectors import DefaultSelector, EVENT_READ
from tempfile import TemporaryDirectory
import ipaddress
import json
import os
import re
import shlex
import signal
import subprocess
import sys
import threading
import time


SCHEMA = "grin-history-queue-v1"
LEAF_MAGIC = b"GRINX01\0"
ROLL_MAGIC = b"GRINR01\0"
STATE_SIZE = 112
RECEIPT_MAX = 2 * 1024 * 1024
BUNDLE_FILES = ("extend", "r0vm", "batch.elf", "join.elf", "join.id")
SIMPLE_NAME = re.compile(r"[A-Za-z0-9][A-Za-z0-9_.-]{0,63}\Z")
HEX_SHA = re.compile(r"[0-9a-f]{64}\Z")
REMOTE_ROOT = re.compile(r"/tmp/grinsight-hf1\.[A-Za-z0-9]+\Z")


class QueueError(Exception):
    pass


class WorkerUnavailable(QueueError):
    pass


def require(condition, message):
    if not condition:
        raise QueueError(message)


def sha_file(path):
    digest = sha256()
    with path.open("rb") as stream:
        for chunk in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def digest_valid(path, declared):
    return bool(HEX_SHA.fullmatch(declared)) and path.is_file() and sha_file(path) == declared


def named_file(directory, name):
    require(isinstance(name, str) and SIMPLE_NAME.fullmatch(name), f"Invalid file name: {name!r}")
    return directory / name


def height(checkpoint):
    return int.from_bytes(checkpoint[:8], "big")


def checkpoints(journal, join_id=None):
    if len(journal) == 8 + 2 * STATE_SIZE and journal.startswith(LEAF_MAGIC):
        offset = 8
    elif (len(journal) == 40 + 2 * STATE_SIZE and journal.startswith(ROLL_MAGIC)
          and join_id is not None and journal[8:40] == join_id):
        offset = 40
    else:
        raise QueueError("Unexpected journal schema or recursive ImageID")
    start = journal[offset:offset + STATE_SIZE]
    end = journal[offset + STATE_SIZE:]
    require(height(start) < height(end), "Journal has no forward progress")
    return start, end


@dataclass(frozen=True)
class Job:
    name: str
    first: int
    last: int
    witness: Path
    journal: Path
    statement: bytes


@dataclass(frozen=True)
class Bundle:
    path: Path
    join_id: bytes
    checksums: dict

    @classmethod
    def read(cls, path):
        path = path.resolve()
        hashes = {}
        for name in BUNDLE_FILES:
            item = path / name
            require(item.is_file() and not item.is_symlink(), f"Missing bundle file: {item}")
            hashes[name] = sha_file(item)
        image_hex = (path / "join.id").read_text(encoding="ascii").strip()
        require(HEX_SHA.fullmatch(image_hex), "join.id must contain the recursive ImageID in hex")
        return cls(path, bytes.fromhex(image_hex), hashes)

    def elf(self, statement):
        checkpoints(statement, self.join_id)
        return self.path / ("join.elf" if statement.startswith(ROLL_MAGIC) else "batch.elf")


def read_manifest(path, allow_plan=True):
    raw = path.read_bytes()
    manifest = json.loads(raw)
    if allow_plan and isinstance(manifest, dict) and manifest.get("schema") == "grin-history-plan-v1":
        jobs = []
        previous = None
        parts = manifest["parts"]
        require(isinstance(parts, list) and 1 <= len(parts) <= 16, "Invalid proof plan parts")
        for index, part in enumerate(parts):
            directory = named_file(path.parent, part["directory"])
            require(not directory.is_symlink() and directory.resolve().parent == path.parent.resolve(),
                    "Proof plan directory escaped the build")
            leaves, digest = read_manifest(directory / "manifest.json", False)
            require(digest == part["sha256"], "Proof plan manifest checksum changed")
            start = checkpoints(leaves[0].statement)[0]
            require(previous is None or previous == start, "Proof plan parts are discontinuous")
            previous = checkpoints(leaves[-1].statement)[1]
            jobs.extend(replace(job, name=f"p{index:02d}-{job.name}") for job in leaves)
        return jobs, sha256(raw).hexdigest()
    require(isinstance(manifest, dict) and manifest.get("schema") == SCHEMA, "Unexpected manifest schema")
    jobs, prior = [], None
    first, last = manifest["first"], manifest["last"]
    require(type(first) is int and type(last) is int and 1 <= first <= last, "Invalid manifest range")
    require(isinstance(manifest["jobs"], list) and manifest["jobs"], "Manifest has no jobs")
    cursor, names = first, set()
    for entry in manifest["jobs"]:
        name = entry["name"]
        require(isinstance(name, str) and SIMPLE_NAME.fullmatch(name) and name not in names,
                f"Invalid or repeated batch name: {name!r}")
        begin, end = entry["first"], entry["last"]
        require(type(begin) is int and type(end) is int and begin == cursor and begin <= end <= last
                and end - begin < 1024, f"Invalid or discontinuous range for {name}")
        witness = named_file(path.parent, entry["input"])
        journal = named_file(path.parent, entry["journal"])
        for item, key in ((witness, "input_sha256"), (journal, "journal_sha256")):
            require(not item.is_symlink() and isinstance(entry[key], str) and digest_valid(item, entry[key]),
                    f"Checksum mismatch: {item}")
        statement = journal.read_bytes()
        start, finish = checkpoints(statement)
        require(height(start) == begin - 1 and height(finish) == end, f"Journal range mismatch for {name}")
        require(prior is None or prior == start, f"Checkpoint mismatch before {name}")
        jobs.append(Job(name, begin, end, witness, journal, statement))
        cursor, prior = end + 1, finish
        names.add(name)
    require(cursor == last + 1, "Jobs do not cover the declared range")
    return jobs, sha256(raw).hexdigest()


def atomic_write(path, payload):
    path.parent.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory(prefix=".publish-", dir=path.parent) as scratch:
        temporary = Path(scratch) / "value"
        with temporary.open("wb") as stream:
            stream.write(payload)
            stream.flush()
            os.fsync(stream.fileno())
        temporary.replace(path)


def set_immutable(path, data):
    if path.exists():
        require(path.read_bytes() == data, f"Existing state disagrees: {path}")
    else:
        atomic_write(path, data)


@contextmanager
def state_lock(directory, bundle, manifest_hash):
    import fcntl

    directory.mkdir(parents=True, exist_ok=True)
    with (directory / ".lock").open("ab") as lock:
        try:
            fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except BlockingIOError as error:
            raise QueueError(f"State directory is already in use: {directory}") from error
        identity = {"manifest_sha256": manifest_hash, "bundle_sha256": bundle.checksums}
        set_immutable(directory / "identity.json", json.dumps(identity, sort_keys=True).encode() + b"\n")
        yield


def stop(process):
    if process.poll() is not None:
        return
    try:
        os.killpg(process.pid, signal.SIGTERM)
        process.wait(timeout=5)
    except (ProcessLookupError, subprocess.TimeoutExpired):
        try:
            os.killpg(process.pid, signal.SIGKILL)
        except ProcessLookupError:
            pass
        process.wait()


def execute(command, log, *, timeout, cancelled, env=None, capture_limit=None):
    if cancelled.is_set():
        raise QueueError("Cancelled")
    log.parent.mkdir(parents=True, exist_ok=True)
    deadline = time.monotonic() + timeout
    with log.open("ab") as stream:
        process = subprocess.Popen(command, stdin=subprocess.DEVNULL,
                                   stdout=stream if capture_limit is None else subprocess.PIPE,
                                   stderr=stream, env=env, start_new_session=True)
        captured = bytearray()
        try:
            if capture_limit is not None:
                with DefaultSelector() as selector:
                    selector.register(process.stdout, EVENT_READ)
                    while selector.get_map():
                        require(not cancelled.is_set(), "Cancelled")
                        require(time.monotonic() < deadline, f"Command timed out, see {log}")
                        for key, _ in selector.select(0.25):
                            block = os.read(key.fd, 64 * 1024)
                            if block:
                                captured.extend(block)
                                require(len(captured) <= capture_limit, f"Oversized command output, see {log}")
                            else:
                                selector.unregister(key.fileobj)
            while process.poll() is None:
                require(not cancelled.is_set(), "Cancelled")
                require(time.monotonic() < deadline, f"Command timed out, see {log}")
                cancelled.wait(0.25)
            if process.returncode != 0:
                error = WorkerUnavailable if process.returncode == 255 and command[0] == "ssh" else QueueError
                raise error(f"Command returned {process.returncode}, see {log}")
            return bytes(captured)
        finally:
            stop(process)
            if process.stdout is not None:
                process.stdout.close()


def prove_environment(r0vm, gpu):
    env = dict(os.environ)
    env.pop("RISC0_DEV_MODE", None)
    env.update(RISC0_SERVER_PATH=str(r0vm), CUDA_VISIBLE_DEVICES=str(gpu))
    env.setdefault("RAYON_NUM_THREADS", "12")
    return env


class LocalWorker:
    def __init__(self, bundle, gpu, timeout, cancelled):
        self.name, self.bundle = f"local-gpu{gpu}", bundle
        self.timeout, self.cancelled = timeout, cancelled
        self.env = prove_environment(bundle.path / "r0vm", gpu)

    def proof(self, command, inputs, scratch, log):
        files = [str(self.bundle.path / name) for name in command[1:]]
        target = scratch / "out"
        execute([str(self.bundle.path / "extend"), command[0], *files,
                 *(str(path) for path in inputs), str(target)],
                log, timeout=self.timeout, cancelled=self.cancelled, env=self.env)
        return target / "history.receipt"

    def close(self, log):
        pass


class RemoteBundle:
    def __init__(self):
        self.lock = threading.Lock()
        self.root = None


class RemoteWorker:
    def __init__(self, configuration, bundle, timeout, cancelled):
        name, host = configuration["name"], configuration["host"]
        user, port, gpu = configuration.get("user", "root"), configuration["port"], configuration["gpu"]
        require(isinstance(name, str) and SIMPLE_NAME.fullmatch(name), "Invalid worker name")
        require(isinstance(host, str), "Invalid worker host")
        try:
            ip = ipaddress.ip_address(host)
        except ValueError:
            require(re.fullmatch(r"[A-Za-z0-9][A-Za-z0-9.-]{0,252}", host), "Invalid worker host")
            ip = None
        require(isinstance(user, str) and re.fullmatch(r"[a-z_][a-z0-9_-]{0,31}", user), "Invalid SSH user")
        require(type(port) is int and 1 <= port <= 65535, "Invalid SSH port")
        require(type(gpu) is int and gpu >= 0, "Invalid GPU slot")
        self.name, self.gpu, self.bundle = name, gpu, bundle
        self.destination = f"{user}@{host}"
        self.copy_destination = f"{user}@[{host}]" if isinstance(ip, ipaddress.IPv6Address) else self.destination
        self.endpoint = (host, port, gpu)
        self.bundle_endpoint = (self.destination, port)
        self.remote_bundle = RemoteBundle()
        ssh_options = ["-o", "BatchMode=yes", "-o", "StrictHostKeyChecking=yes", "-o", "ConnectTimeout=12",
                       "-o", "ServerAliveInterval=15", "-o", "ServerAliveCountMax=3"]
        self.ssh = ["ssh", *ssh_options, "-p", str(port), self.destination]
        compress = ["-C"] if os.environ.get("GRIN_HF1_SCP_COMPRESS") == "1" else []
        self.scp = ["scp", *compress, *ssh_options, "-P", str(port)]
        self.timeout, self.cancelled, self.root = timeout, cancelled, None
        self.sequence = 0

    def remote(self, args, log, *, timeout=60, limit=None, terminal=False):
        client = [*self.ssh[:-1], "-tt", self.destination] if terminal else self.ssh
        return execute([*client, shlex.join(args)], log, timeout=timeout,
                       cancelled=self.cancelled, capture_limit=limit)

    def send(self, source, destination, log):
        require(destination.startswith(self.root + "/"), "Remote path escaped its worker directory")
        execute([*self.scp, str(source.resolve()), f"{self.copy_destination}:{destination}"],
                log, timeout=900 if source.name == "r0vm" else 300, cancelled=self.cancelled)

    def prepare(self, log):
        if self.root is not None:
            return
        with self.remote_bundle.lock:
            if self.remote_bundle.root is None:
                self.upload_bundle(log)
                self.remote_bundle.root = self.root
            else:
                self.root = self.remote_bundle.root
        indices = self.remote(["nvidia-smi", "--query-gpu=index", "--format=csv,noheader,nounits"],
                              log, limit=4096).decode("ascii").split()
        require(str(self.gpu) in indices, f"No GPU slot {self.gpu} on {self.name}")

    def upload_bundle(self, log):
        raw = self.remote(["mktemp", "-d", "/tmp/grinsight-hf1.XXXXXXXX"], log, limit=256)
        root = raw.decode("ascii").strip()
        require(REMOTE_ROOT.fullmatch(root), "Unexpected remote temporary directory")
        self.root = root
        accepted = False
        try:
            for name in BUNDLE_FILES:
                self.send(self.bundle.path / name, f"{root}/{name}", log)
            sums = [f"{digest}  {name}" for name, digest in self.bundle.checksums.items()]
            self.remote(["bash", "-c",
                         'set -eu; cd "$1"; shift; printf "%s\\n" "$@" | sha256sum -c -; chmod u+x extend r0vm',
                         "verify-bundle", root, *sums], log)
            accepted = True
        finally:
            if not accepted:
                self.remove_bundle(root, log)
                self.root = None

    def proof(self, command, inputs, scratch, log):
        try:
            self.prepare(log)
        except (QueueError, OSError) as error:
            raise WorkerUnavailable(str(error)) from error
        self.sequence += 1
        directory = f"job{self.gpu:03d}-{self.sequence:06d}"
        work = f"{self.root}/{directory}"
        self.remote(["mkdir", "--", work], log)
        names = [f"input{i}" for i in range(len(inputs))]
        try:
            for source, name in zip(inputs, names):
                self.send(source, f"{work}/{name}", log)
            argv = [command[0], *(f"{self.root}/{item}" for item in command[1:]), *names, "out"]
            self.remote(["bash", "-c",
                         'set -eu; cd "$1"; export CUDA_VISIBLE_DEVICES="$2" RISC0_SERVER_PATH="$3" RAYON_NUM_THREADS=12; '
                         'unset RISC0_DEV_MODE; duration=$4; shift 4; exec timeout -k 30s "$duration" "$@"',
                         "prove-job", work, str(self.gpu), f"{self.root}/r0vm", str(self.timeout),
                         f"{self.root}/extend", *argv], log, timeout=self.timeout + 45, terminal=True)
            payload = self.remote(["head", "-c", str(RECEIPT_MAX + 1), f"{work}/out/history.receipt"],
                                  log, timeout=120, limit=RECEIPT_MAX)
            require(payload, f"Worker returned an empty receipt, see {log}")
            local = scratch / "remote.receipt"
            local.write_bytes(payload)
            return local
        finally:
            if not self.cancelled.is_set():
                try:
                    self.remote(["bash", "-c",
                                 'cd "$1" || exit 0; shift; rm -f -- "$@" out/history.receipt out/journal.bin; '
                                 'rmdir -- out 2>/dev/null || true; cd ..; rmdir -- "$0" 2>/dev/null || true',
                                 directory, work, *names], log, timeout=15)
                except (QueueError, OSError) as error:
                    print(f"{self.name}: remote working files retained ({error})", file=sys.stderr)

    def close(self, log):
        with self.remote_bundle.lock:
            root = self.remote_bundle.root
            if root is not None:
                self.remove_bundle(root, log)
                self.remote_bundle.root = None
        self.root = None

    def remove_bundle(self, root, log):
        if self.cancelled.is_set():
            return
        try:
            self.remote(["bash", "-c", 'cd "$1" || exit 0; shift; rm -f -- "$@"; '
                         'cd ..; rmdir -- "$0" 2>/dev/null || true',
                         root.rsplit("/", 1)[1], root, *BUNDLE_FILES], log, timeout=15)
        except (QueueError, OSError) as error:
            print(f"{self.name}: remote bundle retained ({error})", file=sys.stderr)


@dataclass(frozen=True)
class Proof:
    journal: Path
    statement: bytes
    receipt: Path


class Queue:
    def __init__(self, state, bundle, cancelled):
        self.state, self.bundle, self.cancelled = state, bundle, cancelled

    def log(self, name):
        return self.state / "logs" / f"{name}.log"

    def verify(self, proof, log):
        require(proof.journal.read_bytes() == proof.statement, f"Journal changed: {proof.journal}")
        require(not proof.receipt.is_symlink() and proof.receipt.is_file()
                and 0 < proof.receipt.stat().st_size <= RECEIPT_MAX, f"Missing or invalid receipt: {proof.receipt}")
        execute([str(self.bundle.path / "extend"), "verify", str(self.bundle.elf(proof.statement)),
                 str(proof.journal), str(proof.receipt)], log, timeout=120, cancelled=self.cancelled,
                env=prove_environment(self.bundle.path / "r0vm", ""))

    def publish(self, proof, command, inputs, worker, log):
        directory = self.state / "scratch"
        directory.mkdir(exist_ok=True)
        with TemporaryDirectory(prefix="attempt-", dir=directory) as attempt:
            candidate = worker.proof(command, inputs, Path(attempt), log)
            self.verify(Proof(proof.journal, proof.statement, candidate), log)
            atomic_write(proof.receipt, candidate.read_bytes())

    def leaf(self, job):
        return Proof(job.journal, job.statement, self.state / "leaves" / f"{job.name}.receipt")

    def verify_saved(self, proof, log):
        if not proof.receipt.exists():
            return False
        try:
            self.verify(proof, log)
        except QueueError as error:
            if self.cancelled.is_set():
                raise
            rejected = self.state / "rejected"
            rejected.mkdir(exist_ok=True)
            destination = rejected / f"{proof.receipt.stem}-{time.time_ns()}.receipt"
            proof.receipt.rename(destination)
            print(f"Rejected saved receipt {proof.receipt.name}: {error}; kept at {destination}", file=sys.stderr)
            return False
        return True

    def leaves(self, jobs, workers, attempts):
        pending = deque()
        for job in jobs:
            proof = self.leaf(job)
            if not self.verify_saved(proof, self.log(f"resume-{job.name}")):
                pending.append((job, 1))
        if not pending:
            print(f"All {len(jobs)} batches already verified")
            return

        def handle(job, worker, attempt):
            proof = self.leaf(job)
            print(f"start {job.name} {job.first}..{job.last} worker={worker.name} attempt={attempt}", flush=True)
            self.publish(proof, ("batch", "batch.elf"), (job.witness, job.journal), worker,
                         self.log(f"{job.name}-attempt-{attempt:02d}-{worker.name}"))
            print(f"verified {job.name}", flush=True)

        running, failures = {}, []
        available = deque(workers)
        pool = ThreadPoolExecutor(max_workers=len(workers))
        try:
            while running or (pending and available):
                while pending and available:
                    job, attempt = pending.popleft()
                    worker = available.popleft()
                    running[pool.submit(handle, job, worker, attempt)] = (job, worker, attempt)
                done, _ = wait(running, return_when=FIRST_COMPLETED)
                for future in done:
                    job, worker, attempt = running.pop(future)
                    try:
                        future.result()
                    except (QueueError, OSError) as error:
                        print(f"failed {job.name} on {worker.name}: {error}", file=sys.stderr)
                        if not isinstance(error, WorkerUnavailable):
                            available.append(worker)
                        if attempt < attempts:
                            pending.append((job, attempt + 1))
                        else:
                            failures.append(job.name)
                    else:
                        available.append(worker)
        except BaseException:
            self.cancelled.set()
            raise
        finally:
            pool.shutdown(wait=True, cancel_futures=True)
            for worker in workers:
                worker.close(self.log(f"cleanup-{worker.name}"))
        failures.extend(job.name for job, _ in pending)
        require(not failures, f"Unfinished batches: {', '.join(failures)}; verified batches are saved")

    def merge(self, left, right, name, worker):
        start, boundary = checkpoints(left.statement, self.bundle.join_id)
        right_boundary, end = checkpoints(right.statement, self.bundle.join_id)
        require(boundary == right_boundary, f"Checkpoint mismatch at merge {name}")
        output = ROLL_MAGIC + self.bundle.join_id + start + end
        combined = Proof(self.state / "joins" / f"{name}.expected", output,
                         self.state / "joins" / f"{name}.receipt")
        log = self.log(name)
        set_immutable(combined.journal, combined.statement)
        if not self.verify_saved(combined, log):
            self.publish(combined, ("history-join", "join.elf", "batch.elf"),
                         (left.journal, left.receipt, right.journal, right.receipt, combined.journal),
                         worker, log)
        return combined

    def balanced(self, jobs, worker):
        nodes = [self.leaf(job) for job in jobs]
        for proof in nodes:
            self.verify(proof, self.log("join-leaf-verification"))
        level = 0
        while len(nodes) > 1:
            following = [self.merge(nodes[i], nodes[i + 1], f"l{level:02d}-{i // 2:04d}", worker)
                         if i + 1 < len(nodes) else nodes[i] for i in range(0, len(nodes), 2)]
            nodes, level = following, level + 1
        return nodes[0]

    def balanced_parallel(self, jobs, workers):
        nodes = [self.leaf(job) for job in jobs]
        for proof in nodes:
            self.verify(proof, self.log("join-leaf-verification"))
        level = 0
        with ThreadPoolExecutor(max_workers=len(workers)) as executor:
            try:
                while len(nodes) > 1:
                    pairs = list(enumerate(zip(nodes[::2], nodes[1::2])))

                    def partition(slot):
                        return [(i, self.merge(a, b, f"l{level:02d}-{i:04d}", workers[slot]))
                                for i, (a, b) in pairs[slot::len(workers)]]

                    merged = [result for lane in executor.map(partition, range(len(workers))) for result in lane]
                    following = [proof for _, proof in sorted(merged)]
                    if len(nodes) % 2:
                        following.append(nodes[-1])
                    nodes, level = following, level + 1
            except BaseException:
                self.cancelled.set()
                raise
        return nodes[0]

    def parent(self, parent_state):
        journal = parent_state / "final.expected"
        statement = journal.read_bytes()
        require(statement.startswith(ROLL_MAGIC), "Append requires a recursive parent receipt")
        return Proof(journal, statement, parent_state / "final.receipt")

    def append(self, jobs, parent_state, worker):
        parent = self.parent(parent_state)
        self.verify(parent, self.log("append-inputs"))
        require(checkpoints(parent.statement, self.bundle.join_id)[1] == checkpoints(jobs[0].statement)[0],
                "Parent does not meet the next batch")
        extension = self.balanced(jobs, worker)
        return self.merge(parent, extension, "append", worker)

    def final(self, proof):
        self.verify(proof, self.log("final-verification"))
        set_immutable(self.state / "final.expected", proof.statement)
        set_immutable(self.state / "final.receipt", proof.receipt.read_bytes())

    def verify_final(self, jobs, parent_state):
        journal = self.state / "final.expected"
        proof = Proof(journal, journal.read_bytes(), self.state / "final.receipt")
        first, end = checkpoints(proof.statement, self.bundle.join_id)
        expected_start = checkpoints(jobs[0].statement)[0]
        if parent_state is not None:
            require(proof.statement.startswith(ROLL_MAGIC), "Invalid append result schema")
            parent = self.parent(parent_state)
            self.verify(parent, self.log("final-verification"))
            expected_start, boundary = checkpoints(parent.statement, self.bundle.join_id)
            require(boundary == checkpoints(jobs[0].statement)[0], "Parent does not meet the next batch")
        elif len(jobs) > 1:
            require(proof.statement.startswith(ROLL_MAGIC), "The final receipt must be recursive")
        require(first == expected_start and end == checkpoints(jobs[-1].statement)[1],
                "Final checkpoints do not match the verified input plan")
        self.verify(proof, self.log("final-verification"))
        print(f"verified final {height(first)}..{height(end)} sha256={sha_file(proof.receipt)}")


def workers_from(args, bundle, cancelled):
    if args.workers is None:
        require(args.worker is None, "--worker requires --workers")
        return [LocalWorker(bundle, args.gpu, args.timeout, cancelled)]
    configs = json.loads(args.workers.read_bytes())["workers"]
    require(isinstance(configs, list) and configs, "No SSH workers listed")
    workers = [RemoteWorker(item, bundle, args.timeout, cancelled) for item in configs]
    require(len({worker.name for worker in workers}) == len(workers), "Repeated worker name")
    require(len({worker.endpoint for worker in workers}) == len(workers), "Repeated SSH host/port/GPU slot")
    if args.worker is not None:
        workers = [worker for worker in workers if worker.name == args.worker]
        require(workers, "Unknown SSH worker")
    remote_bundles = {}
    for worker in workers:
        worker.remote_bundle = remote_bundles.setdefault(worker.bundle_endpoint, worker.remote_bundle)
    return workers


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("action", choices=("plan", "prove", "join", "append", "link", "verify"))
    parser.add_argument("--manifest", type=Path, required=True)
    parser.add_argument("--bundle", type=Path, required=True)
    parser.add_argument("--state", type=Path, required=True)
    parser.add_argument("--workers", type=Path)
    parser.add_argument("--worker")
    parser.add_argument("--job", help="prove one batch from the full manifest and keep it for resume")
    parser.add_argument("--gpu", type=int, default=0)
    parser.add_argument("--timeout", type=int, default=9000, help="seconds per remote or local GPU job")
    parser.add_argument("--attempts", type=int, default=2)
    parser.add_argument("--parent-state", type=Path)
    parser.add_argument("--extension-state", type=Path)
    args = parser.parse_args()
    require(args.gpu >= 0 and args.timeout > 0 and args.attempts > 0, "Invalid GPU or retry settings")
    require(args.action in ("append", "link", "verify") or args.parent_state is None,
            "--parent-state is for append and verification of its result")
    require((args.action == "link") == (args.extension_state is not None),
            "--extension-state is required for link only")
    jobs, manifest_hash = read_manifest(args.manifest.resolve())
    if args.job is not None:
        require(args.action == "prove", "--job is for prove")
        jobs = [job for job in jobs if job.name == args.job]
        require(jobs, "Unknown batch")
    bundle = Bundle.read(args.bundle)
    cancelled = threading.Event()
    workers = workers_from(args, bundle, cancelled)
    if args.action == "plan":
        print(json.dumps({"first": jobs[0].first, "last": jobs[-1].last, "leaves": len(jobs),
                          "joins": len(jobs) - 1, "workers": [worker.name for worker in workers],
                          "manifest_sha256": manifest_hash, "bundle_sha256": bundle.checksums}, indent=2))
        return
    if args.action in ("append", "link"):
        require(args.parent_state is not None, "append or link requires --parent-state")
    state = args.state.resolve()
    if args.parent_state is not None:
        require(args.parent_state.resolve() != state, "Parent and result must have separate state directories")
    queue = Queue(state, bundle, cancelled)
    with state_lock(state, bundle, manifest_hash):
        if args.action == "prove":
            queue.leaves(jobs, workers, args.attempts)
        elif args.action in ("join", "append", "link"):
            require(args.action == "join" or len(workers) == 1, "Select one append worker with --worker")
            worker = workers[0]
            try:
                if args.action == "link":
                    require(args.extension_state.resolve() != state, "Extension and result need separate directories")
                    Queue(args.extension_state.resolve(), bundle, cancelled).verify_final(jobs, None)
                    parent = queue.parent(args.parent_state.resolve())
                    extension = queue.parent(args.extension_state.resolve())
                    queue.verify(parent, queue.log("link-inputs"))
                    result = queue.merge(parent, extension, "link", worker)
                elif args.action == "append":
                    result = queue.append(jobs, args.parent_state.resolve(), worker)
                elif len(workers) == 1:
                    result = queue.balanced(jobs, worker)
                else:
                    result = queue.balanced_parallel(jobs, workers)
                queue.final(result)
            except KeyboardInterrupt:
                cancelled.set()
                raise
            finally:
                for worker in workers:
                    worker.close(queue.log(f"cleanup-{worker.name}"))
        else:
            queue.verify_final(jobs, args.parent_state.resolve() if args.parent_state is not None else None)


if __name__ == "__main__":
    try:
        main()
    except KeyboardInterrupt:
        print("Interrupted; verified receipts have been retained", file=sys.stderr)
        raise SystemExit(130)
    except (QueueError, OSError, KeyError, TypeError, ValueError) as error:
        print(f"hf1 queue: {error}", file=sys.stderr)
        raise SystemExit(1)
