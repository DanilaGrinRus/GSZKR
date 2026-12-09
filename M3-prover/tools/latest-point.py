"""Print "<height> <path>" of the point with the greatest height in a folder."""
from pathlib import Path
import sys

best = None
for path in list(Path(sys.argv[1]).glob("*.gspoint")) + list(Path(sys.argv[1]).glob("*.gsz")):
    data = path.read_bytes()
    if data[:8] != b"GRINPT1\0" or data[12:20] != b"GRINGP1\0":
        continue
    journal = data[20:20 + 264]
    height = int.from_bytes(journal[152:160], "big")
    if best is None or height > best[0]:
        best = (height, path)
if best is None:
    raise SystemExit("no point files found")
print(best[0], best[1])
