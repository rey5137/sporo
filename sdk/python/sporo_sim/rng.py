"""Raw ChaCha20, rejection sampling and Fisher–Yates (D-63)."""

import hashlib
import struct

from . import decode_seed

_MASK = (1 << 32) - 1


def _quarter(x, a, b, c, d):
    for i, j, k, shift in ((a, b, d, 16), (c, d, b, 12), (a, b, d, 8), (c, d, b, 7)):
        x[i] = (x[i] + x[j]) & _MASK
        word = x[k] ^ x[i]
        x[k] = ((word << shift) & _MASK) | (word >> (32 - shift))


def _case_rng_key(seed: int | str) -> bytes:
    if isinstance(seed, str):
        seed = decode_seed(seed)
    if type(seed) is not int or not 0 <= seed < 1 << 64:
        raise ValueError("expected an unsigned 64-bit case seed")
    return hashlib.sha256(b"sporo/case-rng/v1\0" + struct.pack(">Q", seed)).digest()


class Rng:
    """Start from a u64 case seed or its decimal string (D-69), or a raw 32-byte stream key (D-63)."""

    def __init__(self, seed: int | str | bytes):
        key = seed if isinstance(seed, bytes) else _case_rng_key(seed)
        if len(key) != 32:
            raise ValueError("expected a 32-byte stream key")
        self._state = [*struct.unpack("<12I", b"expand 32-byte k" + key), 0, 0, 0, 0]
        self._words = iter(())

    def word(self) -> int:
        if (word := next(self._words, None)) is not None:
            return word
        if self._state[12] > _MASK:
            raise OverflowError("stream exhausted")
        x = self._state.copy()
        for _ in range(10):
            for offset in (0, 1):
                for i in range(4):
                    _quarter(x, i, 4 + (i + offset) % 4, 8 + (i + 2 * offset) % 4, 12 + (i + 3 * offset) % 4)
        self._words = iter([(a + b) & _MASK for a, b in zip(x, self._state, strict=True)])
        self._state[12] += 1
        return next(self._words)

    def below(self, n: int) -> int:
        if type(n) is not int or not 1 <= n <= _MASK:
            raise ValueError("expected a positive u32")
        limit = (1 << 32) - (1 << 32) % n
        while (word := self.word()) >= limit:
            pass
        return word % n

    def shuffle(self, values: list) -> None:
        for i in range(len(values) - 1, 0, -1):
            j = self.below(i + 1)
            values[i], values[j] = values[j], values[i]
