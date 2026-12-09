#!/usr/bin/env python3
"""Exercise queue persistence and SSH command construction without GPU work."""

from hashlib import sha256
import json
import os
from pathlib import Path
import signal
import subprocess
import sys
from tempfile import TemporaryDirectory
import time
import unittest


QUEUE = Path(__file__).with_name("run-hf1-queue.py")
LEAF = b"GRINX01\0"
ROLL = b"GRINR01\0"
IMAGE = bytes.fromhex("01" * 32)

FAKE_EXTEND = r'''#!/usr/bin/env python3
from hashlib import sha256
from pathlib import Path
import os
import sys
import time


def signed(elf, expected):
    return sha256(Path(elf).read_bytes() + Path(expected).read_bytes()).digest()


def check(elf, expected, receipt):
    if signed(elf, expected) != Path(receipt).read_bytes():
        sys.exit(3)


def publish(out, body):
    destination = Path(out)
    destination.mkdir()
    (destination / 'history.receipt').write_bytes(body)


args = sys.argv[1:]
if args[0] == 'verify':
    check(*args[1:])
elif args[0] == 'batch':
    elf, incoming, expected, out = args[1:]
    assert os.environ.get('CUDA_VISIBLE_DEVICES') in ('0', '1')
    payload = Path(incoming).read_bytes()
    assert Path(expected).read_bytes()[8:16] == payload[-8:]
    label = payload[:-8].decode()
    if os.environ.get('QUEUE_TEST_PAUSE') == label:
        Path(os.environ['QUEUE_TEST_READY']).touch()
        time.sleep(30)
    bad = os.environ.get('QUEUE_TEST_BAD') == label
    publish(out, b'corrupt' if bad else signed(elf, expected))
else:
    assert args[0] == 'history-join'
    join, batch, left, left_proof, right, right_proof, expected, out = args[1:]
    journals = []
    for journal, proof in ((left, left_proof), (right, right_proof)):
        body = Path(journal).read_bytes()
        check(join if body.startswith(b'GRINR01\0') else batch, journal, proof)
        journals.append(body[-224:])
    assert journals[0][112:] == journals[1][:112]
    image = bytes.fromhex(Path(join).with_name('join.id').read_text().strip())
    assert Path(expected).read_bytes() == b'GRINR01\0' + image + journals[0][:112] + journals[1][112:]
    publish(out, signed(join, expected))
'''


def checkpoint(height):
    return height.to_bytes(8, "big") + bytes([height % 256]) * 104


def write_executable(path, body):
    path.write_text(body, encoding="utf-8")
    path.chmod(0o755)


class QueueTest(unittest.TestCase):
    def setUp(self):
        self.temporary = TemporaryDirectory(prefix="grin-queue-test-")
        self.addCleanup(self.temporary.cleanup)
        self.root = Path(self.temporary.name)
        self.bundle = self.root / "bundle"
        self.bundle.mkdir()
        write_executable(self.bundle / "extend", FAKE_EXTEND)
        for name, payload in (("r0vm", b"stub"), ("batch.elf", b"batch"), ("join.elf", b"join"),
                              ("join.id", IMAGE.hex().encode())):
            (self.bundle / name).write_bytes(payload)
        self.manifest = self.ledger("jobs", 1, 5)
        self.state = self.root / "state"

    def ledger(self, name, first, last):
        folder = self.root / name
        folder.mkdir()
        jobs = []
        for number in range(first, last + 1):
            label = f"b{number:04d}"
            witness = folder / f"{label}.input"
            expected = folder / f"{label}.expected"
            witness.write_bytes(label.encode() + checkpoint(number - 1)[:8])
            expected.write_bytes(LEAF + checkpoint(number - 1) + checkpoint(number))
            jobs.append({"first": number, "last": number, "name": label, "input": witness.name,
                         "journal": expected.name, "input_sha256": sha256(witness.read_bytes()).hexdigest(),
                         "journal_sha256": sha256(expected.read_bytes()).hexdigest()})
        manifest = folder / "manifest.json"
        manifest.write_text(json.dumps({"schema": "grin-history-queue-v1", "first": first,
                                        "last": last, "jobs": jobs}))
        return manifest

    def invoke(self, action, *extra, manifest=None, state=None, env=None, okay=True):
        process = subprocess.run([sys.executable, QUEUE, action, "--manifest", manifest or self.manifest,
                                  "--bundle", self.bundle, "--state", state or self.state,
                                  "--timeout", "5", *extra], env=env, stdout=subprocess.PIPE,
                                 stderr=subprocess.STDOUT, text=True, timeout=60)
        self.assertEqual(process.returncode, 0 if okay else 1, process.stdout)
        return process.stdout

    def test_local_recovery_and_append(self):
        self.assertEqual(json.loads(self.invoke("plan"))["joins"], 4)
        self.assertFalse(self.state.exists())
        self.invoke("prove", "--attempts", "1", env=dict(os.environ, QUEUE_TEST_BAD="b0002"), okay=False)
        self.assertFalse((self.state / "leaves/b0002.receipt").exists())
        first = self.state / "leaves/b0001.receipt"
        saved_time = first.stat().st_mtime_ns
        output = self.invoke("prove")
        self.assertIn("start b0002", output)
        self.assertNotIn("start b0001", output)
        self.assertEqual(first.stat().st_mtime_ns, saved_time)
        (self.state / "leaves/b0003.receipt").write_bytes(b"broken")
        output = self.invoke("prove")
        self.assertIn("Rejected saved receipt b0003", output)
        self.assertIn("start b0003", output)
        self.assertEqual(len(list((self.state / "rejected").iterdir())), 1)
        self.invoke("join")
        self.assertIn("verified final 0..5", self.invoke("verify"))
        self.assertEqual(len(list((self.state / "joins").glob("*.receipt"))), 4)
        following = self.ledger("next", 6, 7)
        state = self.root / "next-state"
        self.invoke("prove", manifest=following, state=state)
        self.invoke("append", "--parent-state", self.state, manifest=following, state=state)
        self.assertIn("verified final 0..7", self.invoke("verify", "--parent-state", self.state,
                                                         manifest=following, state=state))

    def test_corrupt_input_is_refused(self):
        (self.manifest.parent / "b0002.input").write_bytes(b"broken")
        self.assertIn("Checksum mismatch", self.invoke("plan", okay=False))

    def test_pilot_is_reused_by_full_queue(self):
        self.assertIn("Unknown batch", self.invoke("prove", "--job", "missing", okay=False))
        self.invoke("prove", "--job", "b0001")
        pilot = self.state / "leaves/b0001.receipt"
        saved_time = pilot.stat().st_mtime_ns
        self.assertEqual(list(pilot.parent.iterdir()), [pilot])
        self.assertNotIn("start b0001", self.invoke("prove"))
        self.assertEqual(pilot.stat().st_mtime_ns, saved_time)
        self.invoke("join")
        self.assertIn("verified final 0..5", self.invoke("verify"))

    def test_ctrl_c_preserves_completed_batches(self):
        marker = self.root / "proof-started"
        env = dict(os.environ, QUEUE_TEST_PAUSE="b0002", QUEUE_TEST_READY=str(marker))
        with subprocess.Popen([sys.executable, QUEUE, "prove", "--manifest", self.manifest,
                               "--bundle", self.bundle, "--state", self.state, "--timeout", "45"],
                              env=env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                              text=True, start_new_session=True) as process:
            try:
                deadline = time.monotonic() + 15
                while process.poll() is None and not marker.exists() and time.monotonic() < deadline:
                    time.sleep(0.1)
                self.assertTrue(marker.exists(), "Second proof must be in progress")
                process.send_signal(signal.SIGINT)
                output, _ = process.communicate(timeout=15)
                self.assertEqual(process.returncode, 130, output)
            finally:
                if process.poll() is None:
                    process.terminate()
                    process.wait(timeout=15)
        first = self.state / "leaves/b0001.receipt"
        self.assertTrue(first.exists())
        self.assertFalse((self.state / "leaves/b0002.receipt").exists())
        saved = first.read_bytes()
        output = self.invoke("prove")
        self.assertNotIn("start b0001", output)
        self.assertIn("start b0002", output)
        self.assertEqual(first.read_bytes(), saved)

    def test_ssh_workers_prove_and_join(self):
        # Exercise local representations of the exact OpenSSH commands. No server is contacted.
        bin_dir = self.root / "bin"
        bin_dir.mkdir()
        write_executable(bin_dir / "ssh", "#!/usr/bin/env python3\nimport os,sys\nos.execvp('bash',['bash','-c',sys.argv[-1]])\n")
        write_executable(bin_dir / "scp", "#!/usr/bin/env python3\nimport os,shutil,sys\nfrom pathlib import Path\n"
                         "with open(os.environ['COPY_LOG'], 'a') as log: print(Path(sys.argv[-2]).name, file=log)\n"
                         "shutil.copyfile(sys.argv[-2],sys.argv[-1].split(':',1)[1])\n")
        write_executable(bin_dir / "nvidia-smi", "#!/bin/sh\nprintf '0\\n1\\n'\n")
        config = self.root / "workers.json"
        config.write_text(json.dumps({"workers": [{"name": "first", "host": "localhost", "port": 22, "gpu": 0},
                                                  {"name": "second", "host": "localhost", "port": 22, "gpu": 1}]}))
        copy_log = self.root / "copy.log"
        env = dict(os.environ, PATH=f"{bin_dir}:{os.environ['PATH']}", COPY_LOG=str(copy_log))
        log = self.invoke("prove", "--workers", config, env=env)
        self.assertIn("worker=first", log)
        self.assertIn("worker=second", log)
        self.assertEqual(copy_log.read_text().splitlines().count("r0vm"), 1)
        self.invoke("join", "--workers", config, env=env)
        self.assertIn("verified final 0..5", self.invoke("verify"))

    def test_segmented_plan_can_link_to_a_parent(self):
        first = self.ledger("part-one", 6, 8)
        second = self.ledger("part-two", 9, 11)
        plan = self.root / "plan.json"
        parts = [{"directory": path.parent.name, "sha256": sha256(path.read_bytes()).hexdigest()}
                 for path in (first, second)]
        plan.write_text(json.dumps({"schema": "grin-history-plan-v1", "parts": parts}))
        extension = self.root / "extension"
        result = self.root / "linked"
        self.invoke("prove")
        self.invoke("join")
        self.invoke("prove", manifest=plan, state=extension)
        self.invoke("join", manifest=plan, state=extension)
        self.invoke("link", "--parent-state", self.state, "--extension-state", extension,
                    manifest=plan, state=result)
        self.assertIn("verified final 0..11", self.invoke("verify", "--parent-state", self.state,
                                                         manifest=plan, state=result))
        parts.reverse()
        plan.write_text(json.dumps({"schema": "grin-history-plan-v1", "parts": parts}))
        self.assertIn("discontinuous", self.invoke("plan", manifest=plan, okay=False))


if __name__ == "__main__":
    unittest.main()
