"""Fixed-width seed encodings and integer streams (R-M0-16, R-DET-02)."""

from collections.abc import MutableSequence
from hashlib import sha256

from .config import Values


def _name(value: str) -> bytes:
    raw = value.encode()
    return len(raw).to_bytes(1) + raw


def season_seed(project_seed: int, season_no: int) -> bytes:
    return sha256(b"sporo0/season/v1\0" + project_seed.to_bytes(8) + season_no.to_bytes(4)).digest()


def stream_key(seed: bytes, purpose: str, niche: str, child_no: int) -> bytes:
    if len(seed) != 32:
        raise ValueError("expected a 32-byte season seed")
    return sha256(b"sporo0/stream/v1\0" + seed + _name(purpose) + _name(niche) + child_no.to_bytes(4)).digest()


def match_key(match_seed: int) -> bytes:
    return sha256(b"sporo0/match/v1\0" + match_seed.to_bytes(8)).digest()


def promotion_key(project_seed: int) -> bytes:
    return sha256(b"sporo0/promotion/v1\0" + project_seed.to_bytes(8)).digest()


def genome_hash(genes: tuple[Values, ...]) -> bytes:
    """Hash triples supplied in creature id order."""
    if len(genes) != 116:
        raise ValueError("expected 116 creature triples")
    raw = bytes(x for g in genes for x in (g.cost, g.attack, g.defense))
    return sha256(b"sporo0/genome/v1\0" + raw).digest()


class Stream:
    def __init__(self, key: bytes) -> None:
        self.key = key
        self.counter = 0
        self.block = b""

    def u64(self) -> int:
        if not self.block:
            self.block = sha256(self.key + self.counter.to_bytes(8)).digest()
            self.counter += 1
        number = int.from_bytes(self.block[:8])
        self.block = self.block[8:]
        return number

    def below(self, n: int) -> int:
        if type(n) is not int or not 1 <= n <= 2**64:
            raise ValueError("bound must be in 1..2^64")
        limit = 2**64 - (2**64 % n)
        while (value := self.u64()) >= limit:
            pass
        return value % n

    def shuffle(self, values: MutableSequence) -> None:
        for i in range(len(values) - 1, 0, -1):
            j = self.below(i + 1)
            values[i], values[j] = values[j], values[i]


def inputs_key(name: str, seed: int) -> bytes:
    if name not in ("train", "promotion") or type(seed) is not int or not 0 <= seed < 2**64:
        raise ValueError("invalid input set or seed")
    return sha256(b"sporo0/inputs/v1\0" + _name(name) + seed.to_bytes(8)).digest()
