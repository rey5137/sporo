"""Simulator protocol v1 (RFC 0002 §3–5, §9)."""

import hashlib
import json
import math
import os
import platform
import sys
import tomllib
from pathlib import Path

from . import canonical_json, decode_seed

_MAX_LINE = 64 * 1024 * 1024
_handlers = {"simulate": {}, "summarize": {}, "measure": {}, "measure_output": {}, "check": {}}


def _register(kind, name):
    def register(function):
        if name in _handlers[kind] or (kind.startswith("measure") and name in _measures()):
            raise ValueError(f"duplicate {kind} {name}")
        _handlers[kind][name] = function
        return function

    return register


def simulate(function):
    """Register (tuned, input, seed: int) -> result."""
    return _register("simulate", "")(function)


def summarize(function):
    """Register (cases) -> list of {unit, record}."""
    return _register("summarize", "")(function)


def measure(name):
    """Register (selected rows) -> number."""
    return _register("measure", name)


def measure_output(name):
    """Register (tuned, baseline) -> number."""
    return _register("measure_output", name)


def check(name):
    """Register (tuned, baseline, params) -> dict with pass and optional reason."""
    return _register("check", name)


def _measures():
    return sorted(_handlers["measure"].keys() | _handlers["measure_output"].keys())


def _safe_integer(token):
    value = int(token)
    if abs(value) >= 1 << 53:
        raise ValueError("unsafe integer on the wire")
    return value


def _encode(value):
    encoded = canonical_json(value)
    # JCS may render a float (e.g. 1e20) as an integer token.
    json.loads(encoded, parse_int=_safe_integer)
    return encoded


def _digest(value):
    return hashlib.sha256(_encode(value)).hexdigest()


def _number(value):
    if type(value) not in (int, float):
        raise TypeError("expected a number")
    if type(value) is float and not math.isfinite(value):
        return str(value)
    return value


def _unique(pairs):
    obj = dict(pairs)
    if len(obj) != len(pairs):
        raise ValueError("duplicate key")
    return obj


def _safe_float(token):
    value = float(token)
    # Match _encode for non-finite values and floats that JCS prints as unsafe integers.
    if not math.isfinite(value) or abs(value) >= 1 << 53:
        _encode(value)
    return value


def _decode(line):
    # Validate while parsing. Re-encoding a whole summarize request dominates its round trip.
    data = json.loads(
        line.decode("utf-8"),
        object_pairs_hook=_unique,
        parse_int=_safe_integer,
        parse_float=_safe_float,
        parse_constant=_safe_float,
    )
    # Strict UTF-8 excludes lone surrogates except inside JSON unicode escapes.
    if b"\\u" in line:
        _encode(data)
    return data


_executed = set()


def _audit(event, args):
    if event == "exec":
        filename = args[0].co_filename
        if filename and not filename.startswith("<"):
            _executed.add(str(Path(filename).absolute()))


sys.addaudithook(_audit)


def _paths(path):
    return Path(os.path.abspath(path)), path.resolve()


class _Sources:
    """Enforce §8.9 locally, including imports made inside owner callbacks."""

    def __init__(self, manifest):
        path = Path(manifest)
        data = tomllib.loads(path.read_text(encoding="utf-8"))
        self.listed = set()
        self.roots = {p.parent for p in _paths(path)}
        for group in ("simulator", "judging"):
            for name in data[group]["files"]:
                declared, resolved = _paths(path.parent / name)
                self.listed.add(resolved)
                self.roots.update((declared.parent, resolved.parent))
        self.loaded = set()
        self.seen = set()

    def _record(self, filename):
        if filename and filename not in self.seen and not filename.startswith("<"):
            self.seen.add(filename)
            declared, resolved = _paths(Path(filename))
            if any(declared.is_relative_to(root) or resolved.is_relative_to(root) for root in self.roots):
                self.loaded.add(resolved)

    def verify(self):
        for module in tuple(sys.modules.values()):
            self._record(getattr(module, "__file__", None))
        for filename in _executed - self.seen:
            self._record(filename)
        if extra := sorted(self.loaded - self.listed):
            raise ValueError(f"unlisted source {extra[0]}")


class _Fault(Exception):
    def __init__(self, code, message):
        super().__init__(message)
        self.code = code


class _Session:
    def __init__(self, sources=None):
        self.sources = sources
        self.tuned_hash = None
        self.tables = {}
        self.case = None

    def _owner(self, op, name, *args):
        if name not in _handlers[op]:
            raise _Fault("unknown_name", f"{op} {name}")
        try:
            return _handlers[op][name](*args)
        except Exception as e:
            raise _Fault("owner_exception", f"{type(e).__name__}: {e}") from e

    def call(self, msg):
        op = msg["op"]
        if op == "hello":
            if 1 not in msg["protocol"]:
                raise _Fault("unsupported_protocol", "supported protocol 1")
            return {
                "protocol": 1,
                "language": "python",
                "language_version": f"{sys.implementation.name}-{platform.python_version()}",
                "sdk": "sporo-sim",
                "sdk_version": "0.1.0",
                "platform": f"{platform.system().lower()}-{platform.machine()}",
                "measures": _measures(),
                "checks": sorted(_handlers["check"]),
            }
        if op == "load":
            if self.tuned_hash is not None or _digest(msg["tuned"]) != msg["tuned_hash"]:
                raise ValueError("duplicate load or wrong tuned hash")
            self.tuned_hash = msg["tuned_hash"]
            self.tuned = msg["tuned"]
            return {}
        if op == "simulate":
            if self.tuned_hash is None or self.tuned_hash != msg["tuned_hash"]:
                raise ValueError("wrong tuned hash")
            results = []
            for row in msg["cases"]:
                self.case = row["case"]
                result = self._owner(op, "", self.tuned, row["input"], decode_seed(row["seed"]))
                if self.sources is not None:
                    try:
                        self.sources.verify()
                    except ValueError as exc:
                        raise _Fault("owner_exception", str(exc)) from exc
                _encode(result)
                results.append(result)
            return {"results": results}
        if op == "summarize":
            return {"records": self._owner(op, "", msg["cases"])}
        if op == "table":
            if _digest(msg["rows"]) != msg["table"]:
                raise ValueError("wrong table hash")
            self.tables[msg["table"]] = msg["rows"]
            return {}
        if op == "forget":
            del self.tables[msg["table"]]
            return {}
        if op == "measure":
            rows = self.tables[msg["table"]]
            values = []
            for selection in msg["selections"]:
                if any(type(i) is not int or not 0 <= i < len(rows) for i in selection):
                    raise ValueError("invalid selection")
                values.append(_number(self._owner(op, msg["measure"], [rows[i] for i in selection])))
            return {"values": values}
        if op == "measure_output":
            return {"value": _number(self._owner(op, msg["measure"], msg["tuned"], msg["baseline"]))}
        if op == "check":
            return self._owner(op, msg["check"], msg["tuned"], msg["baseline"], msg["params"])
        raise ValueError("unknown op")


def run(manifest):
    """Run registered callbacks. Supply the path of this habitat's .sim.toml file."""
    output = sys.stdout.buffer
    sys.stdout = sys.stderr
    sources = _Sources(manifest)
    session = _Session(sources)
    while line := sys.stdin.buffer.readline(_MAX_LINE + 1):
        if len(line) > _MAX_LINE or not line.endswith(b"\n"):
            return
        seq = 0
        session.case = None
        code = "bad_request"
        try:
            msg = _decode(line)
            if type(msg["seq"]) is not int or not 0 <= msg["seq"] < 1 << 32:
                raise ValueError("bad seq")
            seq = msg["seq"]
            result = session.call(msg)
            code = "owner_exception"
            sources.verify()
            reply = _encode({"seq": seq, "ok": result})
            if len(reply) >= _MAX_LINE:
                raise ValueError("oversized reply")
        except Exception as exc:
            message = str(exc).encode("utf-8", "replace")[:4096].decode("utf-8", "ignore")
            error = {"code": exc.code if isinstance(exc, _Fault) else code, "message": message}
            if session.case is not None:
                error["case"] = session.case
            reply = _encode({"seq": seq, "error": error})
        output.write(reply + b"\n")
        output.flush()
