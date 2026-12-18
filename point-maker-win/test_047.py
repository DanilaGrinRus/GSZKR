"""Point Maker 0.4.7. Offline publication, tip framing and optional Linux CLI checks."""
import argparse
import importlib.util
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest
from unittest.mock import MagicMock, patch

ROOT = Path(__file__).resolve().parents[1]
ASSETS = ROOT / "point-maker-win/assets/node"
spec = importlib.util.spec_from_file_location("peer", ROOT / "M3-prover/tools/peer.py")
peer = importlib.util.module_from_spec(spec)
spec.loader.exec_module(peer)


class PeerTests(unittest.TestCase):
    def test_end_of_stream_is_not_a_complete_download(self):
        point = dict(genesis=bytes(32), height=50, total_work=100,
                     header_hash=bytes(32), peaks=[])
        with patch.object(peer.socket, "create_connection", return_value=MagicMock()), \
             patch.object(peer, "_receive", side_effect=[bytes(56), bytes(2)] * 2):
            self.assertEqual(list(peer.stream("127.0.0.1", point)), [])
            with self.assertRaisesRegex(ValueError, "fewer headers"):
                peer.download("127.0.0.1", point, None, 1)

    def test_strict_count_and_eof(self):
        self.assertEqual(list(peer._headers(b"\0\0")), [])
        for raw in (b"", b"\0", b"\0\0\0", b"\0\1", b"\x02\x01"):
            with self.subTest(raw=raw), self.assertRaises(ValueError):
                list(peer._headers(raw))

    @unittest.skipUnless(os.name == "posix", "bash test")
    def test_wrapper_forwards_local_verifier(self):
        with tempfile.TemporaryDirectory(prefix="point kit ") as td:
            root = Path(td)
            generator = root / "generators"
            generator.mkdir()
            shell = generator / "check-point.sh"
            shutil.copyfile(ROOT / "generators" / shell.name, shell)
            verify = root / "M4-verifier/build/release/grin-history-verify"
            verify.parent.mkdir(parents=True)
            verify.write_text("#!/bin/sh\necho 'VALID point test'\n")
            verify.chmod(0o755)
            (generator / "check-point-peers.py").write_text(
                "import os, sys, subprocess\n"
                "assert sys.argv[2:] == ['127.0.0.1']\n"
                "assert os.environ['GSZKR_VERIFY'] == " + repr(str(verify)) + "\n"
                "subprocess.run([os.environ['GSZKR_VERIFY'],sys.argv[1]],check=True)\n")
            point = root / "input file.gsz"
            point.touch()
            env = dict(os.environ, GSZKR_VERIFY="unused", PATH="/usr/bin:/bin")
            result = subprocess.run(["bash", shell, point, "127.0.0.1"], env=env,
                                    check=True, stdout=subprocess.PIPE)
            self.assertIn(b"PASS", result.stdout)


def hosts(directory):
    # Use the shipped verified Mainnet base. No external prover is started.
    with tempfile.TemporaryDirectory() as td:
        root = Path(td)
        journal, proof = root / "journal", root / "receipt"
        for tool, suffix, guest, size in [
            ("extend", "gsz", "cut_header", 264),
            ("kprove", "gskpoint", "kernel_join", 250),
            ("rprove", "gsrpoint", "rangeproof_join", 328),
        ]:
            src = (ASSETS / ("base." + suffix)).read_bytes()
            payload = src[12:12 + int.from_bytes(src[8:12], "big")]
            journal.write_bytes(payload[8:8+size])
            raw = payload[8+size:]
            cmd = [directory / tool, "verify", ASSETS / (guest + ".elf"), journal, proof]
            for label, data in [("valid", raw), ("short", raw[:-1]), ("padded", raw+b"\0"),
                                ("type", bytes(12)), ("size", bytes((2 << 20)+1))]:
                proof.write_bytes(data)
                ret = subprocess.run(cmd, capture_output=True, timeout=70)
                if ret.returncode != int(label != "valid"):
                    raise RuntimeError((tool, label, ret.returncode, ret.stderr[-300:]))
            print("PASS", tool, "real proof, truncation, trailing byte, type and limit")
        image = root / "id"
        image.write_text("00" * 32)
        journal.write_bytes(bytes(130))
        for data in (bytes(12), bytes((2 << 20)+1)):
            proof.write_bytes(data)
            result = subprocess.run([directory / "research-grin-batch-receipt", "verify",
                                     image, journal, proof], capture_output=True, timeout=15)
            if result.returncode != 1:
                raise RuntimeError(("batch input", result.returncode))
        print("PASS M2 batch CLI rejects incorrect type and oversize input")


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--hosts", type=Path)
    args = parser.parse_args()
    suite = unittest.defaultTestLoader.loadTestsFromTestCase(PeerTests)
    if not unittest.TextTestRunner(verbosity=2).run(suite).wasSuccessful():
        raise SystemExit(1)
    if args.hosts:
        hosts(args.hosts.resolve())
