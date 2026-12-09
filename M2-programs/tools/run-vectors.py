"""Execute the leaf program on every vector (no proving) and check the outcome.

usage: run-vectors.py <extend binary> <batch.elf> <vectors dir>
Needs RISC0_SERVER_PATH pointing at r0vm 3.1.0.
"""
import json, subprocess, sys
from pathlib import Path

tool, elf, directory = sys.argv[1], sys.argv[2], Path(sys.argv[3])
failed = 0
for case in json.loads((directory / "index.json").read_text()):
    name = case["name"]
    expected = directory / case.get("valid_journal", f"{name}.expected")
    run = subprocess.run([tool, "batch", elf, str(directory / f"{name}.input"), str(expected)],
                         capture_output=True, text=True)
    text = run.stdout + run.stderr
    if "valid_journal" in case:
        want = case["must_fail_with"]
        reason = next((line.strip() for line in text.splitlines() if "panicked" in line or "assertion" in line or "Error:" in line), "")
        detail = " ".join(text.split())
        pow_messages = ("endpoints don't match up", "edges not ascending", "edge too big", "cycle", "branch in cycle", "cycle dead ends")
        hit = any(m in text for m in pow_messages) if want == "POW" else want in text
        ok = run.returncode != 0 and "execution journal mismatch" not in text and hit
        shown = "proof of work" if want == "POW" else want
        print(f"{'PASS' if ok else 'FAIL'}  {name:32} rejected: {shown}")
    else:
        ok = run.returncode == 0 and "execute_s=" in text
        cycles = text.split("total_cycles=")[-1].split()[0] if ok else "-"
        print(f"{'PASS' if ok else 'FAIL'}  {name:32} {case['first']}..{case['last']}  {','.join(case['kinds']):22} cycles {cycles}")
    if not ok:
        failed += 1
        print("      " + " ".join(text.split())[:400])
print(f"{'ALL PASS' if not failed else str(failed) + ' FAILED'}")
sys.exit(1 if failed else 0)
