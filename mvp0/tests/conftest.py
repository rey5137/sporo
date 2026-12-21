"""Fixed decks for the simulator and parity checks (R-M0-03) and promotion access checks (INV-2)."""

import os
from pathlib import Path

import pytest


@pytest.fixture
def forbid_open(monkeypatch):
    """Watch both path-based reads and the guarded descriptor open (AC-M0-05)."""

    def forbid(protected):
        root = protected.resolve()

        def guard(original):
            def checked(path, *args, **kwargs):
                if Path(path).resolve().is_relative_to(root):
                    pytest.fail(f"unexpected promotion access: {path}")
                return original(path, *args, **kwargs)

            return checked

        monkeypatch.setattr(Path, "open", guard(Path.open))
        monkeypatch.setattr(os, "open", guard(os.open))

    return forbid


@pytest.fixture
def fast():
    return (25, 2, 3, 5, 6, 7, 9, 11, 24, 26, 28, 29, 30, 69, 85) * 2


@pytest.fixture
def slow():
    return (141, 154, 63, 93, 148, 155, 105, 106, 107, 110, 114, 74, 75, 82, 116) * 2


@pytest.fixture
def combo():
    return (83, 136, 38, 118, 48, 117, 7, 41, 64, 84, 49, 123, 40, 10, 137) * 2


@pytest.fixture
def simultaneous():
    return (
        (30, 29, 25, 25, 69, 11, 29, 3, 28, 85, 11, 6, 69, 28, 26, 2, 5, 24, 7, 7, 6, 3, 30, 85, 9, 26, 9, 5, 2, 24),
        (7, 5, 11, 26, 3, 6, 26, 25, 30, 9, 7, 24, 2, 28, 9, 29, 28, 69, 30, 6, 3, 24, 29, 2, 85, 11, 69, 85, 5, 25),
    )
