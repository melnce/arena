"""Reproducible game-level splits by hash of (archive, game index)."""

from __future__ import annotations

import hashlib

# data127: 70 / 10 / 20. data143: 90 / 10 / none.
SPLIT_RULES = {
    "data127": {"train": (0, 70), "val": (70, 80), "holdout": (80, 100)},
    "data143": {"train": (0, 90), "val": (90, 100)},
}


def game_bucket(archive: str, game_index: int) -> int:
    """0..99 from sha256(archive:index). ``game_index`` is the 0-based line in the archive."""
    h = hashlib.sha256(f"{archive}:{game_index}".encode("utf-8")).hexdigest()
    return int(h[:8], 16) % 100


def split_of(archive: str, game_index: int) -> str:
    bucket = game_bucket(archive, game_index)
    rules = SPLIT_RULES[archive]
    for name, (lo, hi) in rules.items():
        if lo <= bucket < hi:
            return name
    raise KeyError(f"no split for {archive} bucket={bucket}")
