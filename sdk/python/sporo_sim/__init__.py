"""Canonical simulator output and decimal protocol strings (R-IFC-02, R-M1-01).

Import sporo_sim before loading owner code. Source tracking starts at import
and cannot reliably detect files executed before the SDK was imported.
"""

import json
import math


def _encode_unsigned(value: int, bits: int) -> str:
    if type(value) is not int or not 0 <= value < 1 << bits:
        raise ValueError(f"expected an unsigned {bits}-bit integer")
    return str(value)


def _decode_unsigned(value: str, bits: int) -> int:
    if (
        not isinstance(value, str)
        or not value.isascii()
        or not value.isdecimal()
        or (len(value) > 1 and value[0] == "0")
    ):
        raise ValueError("expected a canonical unsigned decimal string")
    number = int(value)
    if number >= 1 << bits:
        raise ValueError(f"unsigned {bits}-bit integer overflow")
    return number


def encode_seed(value: int) -> str:
    return _encode_unsigned(value, 64)


def decode_seed(value: str) -> int:
    return _decode_unsigned(value, 64)


def encode_big_uint(value: int) -> str:
    return _encode_unsigned(value, 128)


def decode_big_uint(value: str) -> int:
    return _decode_unsigned(value, 128)


def _number(value: float) -> str:
    if not math.isfinite(value):
        raise ValueError("JSON requires a finite number")
    if value == 0:
        return "0"
    # repr gives shortest round-trip digits. ECMAScript switches notation at 1e-6 and 1e21.
    mantissa, marker, exponent = repr(value).partition("e")
    if not marker:
        return mantissa.removesuffix(".0")
    power = int(exponent)
    if power < -6 or power >= 21:
        return f"{mantissa}e{power:+d}"
    digits = mantissa.lstrip("-").replace(".", "")
    sign = "-" if value < 0 else ""
    if power < 0:
        return sign + "0." + "0" * (-1 - power) + digits
    return sign + digits.ljust(power + 1, "0")


def _write(value: object) -> str:
    if value is None or type(value) in (bool, str):
        return json.dumps(value, ensure_ascii=False)
    if type(value) is int:
        if abs(value) >= 1 << 53:
            raise ValueError("send large integers as decimal strings")
        return str(value)
    if type(value) is float:
        return _number(value)
    if isinstance(value, list):
        return "[" + ",".join(map(_write, value)) + "]"
    if isinstance(value, dict):
        if any(type(key) is not str for key in value):
            raise TypeError("JSON object keys must be strings")
        keys = sorted(value, key=lambda key: key.encode("utf-16-be"))
        return "{" + ",".join(_write(key) + ":" + _write(value[key]) for key in keys) + "}"
    raise TypeError(f"unsupported JSON type: {type(value).__name__}")


def canonical_json(value: object) -> bytes:
    """Encode a JSON value as RFC 8785 UTF-8 bytes."""
    return _write(value).encode("utf-8")


from .protocol import check, measure, measure_output, run, simulate, summarize  # noqa: E402
from .rng import Rng  # noqa: E402

__all__ = [
    "Rng",
    "canonical_json",
    "check",
    "decode_big_uint",
    "decode_seed",
    "encode_big_uint",
    "encode_seed",
    "measure",
    "measure_output",
    "run",
    "simulate",
    "summarize",
]
