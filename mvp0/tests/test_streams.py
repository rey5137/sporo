"""Step 1, stable integer streams (R-M0-16)."""

import pytest

from sporo0.config import Values
from sporo0.streams import Stream, genome_hash, match_key, promotion_key, season_seed, stream_key


def _vectors():
    seed = season_seed(42, 1)
    key = stream_key(seed, "mutate", "fast", 3)
    numbers, small, large = Stream(key), Stream(key), Stream(key)
    deck = list(range(10))
    Stream(key).shuffle(deck)
    a, b = list(range(1, 31)), list(range(1, 31))
    stream = Stream(match_key(42))
    stream.shuffle(a)
    stream.shuffle(b)
    return (
        seed.hex(),
        key.hex(),
        match_key(42).hex(),
        promotion_key(42).hex(),
        genome_hash((Values(1, 2, 3),) * 116).hex(),
        [numbers.u64() for _ in range(6)],
        [small.below(17) for _ in range(6)],
        [large.below(2**63 + 1) for _ in range(4)],
        deck,
        a[:6],
        b[:6],
    )


def test_sim_stream_vectors():
    """AC-M0-21: fixed keys, block boundary, rejection, single and consecutive shuffles."""
    assert (
        _vectors()
        == _vectors()
        == (
            "1a10ee6f86a6f213008b3d05f0f90ee3d4234846bcd2f0a6bf83207c0a66837a",
            "7835abf34aae96878a6fa4eb94044194d508db72df2cd90d0dd747eea039de68",
            "b9c1ce95413d28c2bae3e887fd2e4be68b6c3c78bed12b0bd3bc5f32607e6113",
            "a297b7a84717c08a89de0c97614641fa9e6dbc9c02fb809b10fb65ac0d122fb9",
            "32ea0d222eca3c68bc45f2872d3e3f370f1a12ab609cd21f9afe7f6e92308649",
            [
                3306994639699112649,
                2698668941663753290,
                620350094160706087,
                16096464033247970506,
                18290628475977165126,
                16393642638884008207,
            ],
            [6, 16, 4, 11, 16, 16],
            # The fourth word exceeds the limit and must be rejected.
            [3306994639699112649, 2698668941663753290, 620350094160706087, 3252246826892260798],
            [5, 3, 6, 4, 2, 0, 8, 7, 1, 9],
            [19, 9, 24, 16, 25, 14],
            [21, 10, 9, 30, 18, 24],
        )
    )


def test_sim_stream_invalid_inputs():
    """AC-M0-21: reject invalid widths and impossible sampling bounds."""
    for bound in (0, 2**64 + 1, True):
        with pytest.raises(ValueError):
            Stream(bytes(32)).below(bound)
    with pytest.raises(ValueError):
        stream_key(b"", "parents", "combo", 0)
    with pytest.raises(ValueError):
        genome_hash(())
