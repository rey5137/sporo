"""Shared JCS and protocol vectors (AC-M1-01, AC-M1-32)."""

import json
import math
import struct
from pathlib import Path

import pytest

from sporo_sim import canonical_json, decode_big_uint, decode_seed, encode_big_uint, encode_seed

VECTORS = Path(__file__).resolve().parents[3] / "engine/crates/sporo-core/tests/vectors"


def _check_bytes(value: object, expected: str) -> None:
    encoded = canonical_json(value)
    assert encoded == expected.encode()
    assert encoded == canonical_json(value)
    assert encoded == canonical_json(json.loads(encoded, parse_int=float))


def test_rfc8785_numbers() -> None:
    """AC-M1-01. Appendix B, including negative zero and decimal ties."""
    rows = [line for line in (VECTORS / "rfc8785.txt").read_text().splitlines() if not line.startswith("#")]
    assert len(rows) == 26
    for row in rows:
        bits, expected = row.split()
        (value,) = struct.unpack(">d", bytes.fromhex(bits))
        if expected == "reject":
            with pytest.raises(ValueError):
                canonical_json(value)
        else:
            _check_bytes(value, expected)


def test_rfc8785_objects_and_escaping() -> None:
    """AC-M1-01. Include UTF-16 ordering inside arrays and control escapes."""
    cases = json.loads((VECTORS / "jcs.json").read_bytes())
    assert len(cases) == 3
    for case in cases:
        _check_bytes(case["input"], case["expected"])


def test_shared_protocol_bytes() -> None:
    """AC-M1-32. Include adjacent integer strings and halfway binary64 inputs."""
    cases = json.loads((VECTORS / "cross_lang.json").read_bytes())
    seeds = [encode_seed(decode_seed(s)) for s in cases["seeds"]]
    integers = [encode_big_uint(decode_big_uint(s)) for s in cases["integers"]]
    assert seeds == cases["seeds"]
    assert integers == cases["integers"]
    floats = []
    for text, bits in cases["floats"]:
        value = float(text)
        assert struct.pack(">d", value).hex() == bits
        floats.append(value)
    assert (len(seeds), len(integers), len(floats)) == (6, 7, 11)
    _check_bytes({"seeds": seeds, "integers": integers, "floats": floats}, cases["expected"])


def test_invalid_unsigned_strings_and_overflow() -> None:
    """AC-M1-32. Reject coercion and overflow in both directions."""
    for encode, decode, width in [(encode_seed, decode_seed, 64), (encode_big_uint, decode_big_uint, 128)]:
        for bad in ["", "00", "01", "+1", "-1", " 1", "1 ", "1\n", "１", "1.0", "1e3", 1, True, None, str(1 << width)]:
            with pytest.raises(ValueError):
                decode(bad)
        for bad in [-1, 1 << width, True, 1.0, "1"]:
            with pytest.raises(ValueError):
                encode(bad)


def test_rejects_non_json_and_unsafe_integers() -> None:
    """AC-M1-01, AC-M1-32. Validate nested values too."""
    for bad in [math.inf, -math.inf, math.nan, "\ud800", 2**53, -(2**53)]:
        with pytest.raises(ValueError):
            canonical_json({"data": [bad]})
    for bad in [{1: "value"}, b"bytes"]:
        with pytest.raises(TypeError):
            canonical_json(bad)
    _check_bytes([-(2**53 - 1), 2**53 - 1], "[-9007199254740991,9007199254740991]")
