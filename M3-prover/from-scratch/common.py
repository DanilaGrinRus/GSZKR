"""Shared pieces of the from-scratch tools: the Python model and file helpers."""
import importlib.util
from pathlib import Path

HERE = Path(__file__).resolve().parent
PACKAGE = HERE.parents[1]
GENESIS = PACKAGE / "M2-programs/Source/research-genesis-receipt/guest/src/mainnet-genesis.bin"
GENESIS_STATE = PACKAGE / "M2-programs/Source/header-proof-bench/guest/src/history-genesis-state.bin"

_spec = importlib.util.spec_from_file_location("model", HERE.parent / "tools" / "make-vectors.py")
model = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(model)

PREFIX = 247          # bytes of a wire header before the proof of work nonces
CONTEXT = model.CONTEXT


def width(edge_bits):
    return PREFIX + (42 * edge_bits + 7) // 8


def frames(stream):
    """Headers from a file of [two-byte big-endian length][wire header] records."""
    while True:
        size = stream.read(2)
        if not size:
            return
        length = int.from_bytes(size, "big")
        header = stream.read(length)
        if len(size) != 2 or len(header) != length or length < PREFIX or length != width(header[246]):
            raise ValueError("damaged header file")
        yield header


def put(path, value):
    """Write a file once; an existing file must already hold the same bytes."""
    if path.exists():
        if path.read_bytes() != value:
            raise ValueError(f"existing file differs: {path}")
        return
    pending = path.with_name(path.name + ".partial")
    pending.write_bytes(value)
    pending.replace(path)
