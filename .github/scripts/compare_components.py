"""Compare a rebuilt WebAssembly component with the committed one, section by section.

compare_components.py COMMITTED REBUILT        Exits 1 with one line for each difference.

Only the payload of the custom section `name` in a core module is left out. It holds symbol names for debugging, and
they carry crate hashes that depend on the path of the checkout. Every other byte must be the same. At some paths the
hashes also reorder functions, which counts as a difference: rebuild at the path the CI runner uses (D-86).
"""

import sys
from pathlib import Path

MODULE = b"\0asm\x01\0\0\0"
COMPONENT = b"\0asm\x0d\0\x01\0"


def number(data, at):
    value = shift = 0
    while True:
        if at >= len(data) or shift > 28:
            raise ValueError("bad section size")
        byte = data[at]
        at += 1
        value |= (byte & 127) << shift
        shift += 7
        if byte < 128:
            return value, at


def sections(data, where="component"):
    """The (label, bytes) of each section, with the sections of every core module in place of the module."""
    header = data[:8]
    if header not in (MODULE, COMPONENT):
        raise ValueError(f"{where}: not a module or component")
    yield f"{where} header", header
    at = 8
    while at < len(data):
        kind = data[at]
        size, start = number(data, at + 1)
        at = start + size
        if at > len(data):
            raise ValueError(f"{where}: truncated section")
        body = data[start:at]
        label = f"{where} section {kind}"
        if header == COMPONENT and kind in (1, 4):  # a core module or a nested component
            yield from sections(body, label)
        elif header == MODULE and kind == 0 and custom_name(body) == b"name":
            yield f"{label} name", b""
        else:
            yield label, body


def custom_name(body):
    size, start = number(body, 0)
    return body[start : start + size]


def differences(left, right):
    a, b = list(sections(left)), list(sections(right))
    if len(a) != len(b):
        return [f"{len(a)} sections against {len(b)}"]
    return [f"differs: {x[0]}" for x, y in zip(a, b) if x != y]


if __name__ == "__main__":
    if len(sys.argv) != 3:
        sys.exit("usage: compare_components.py COMMITTED REBUILT")
    found = differences(*(Path(name).read_bytes() for name in sys.argv[1:]))
    print("\n".join(found) or "same outside the name sections")
    sys.exit(bool(found))
