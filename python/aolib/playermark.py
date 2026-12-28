"""Akashi's player mark: ``@<player>#`` in front of a frame, when one connection has several players."""

from __future__ import annotations

import re
from typing import Optional, Tuple

from .errors import AolibError

_MARK = re.compile(r"@([0-9]+)#")
_INT_MAX = 2**31 - 1
_INT_MAX_DIGITS = 10


def split_player_mark(frame: str) -> Tuple[Optional[int], str]:
    """Split a FantaCode or JSON frame into its player and the packet.

    The player is ``None`` for a frame without a valid mark, which is returned unchanged.
    """
    mark = _MARK.match(frame)
    if mark is None or len(mark.group(1).lstrip("0")) > _INT_MAX_DIGITS:
        return None, frame
    player = int(mark.group(1))
    if player > _INT_MAX:
        return None, frame
    return player, frame[mark.end() :]


def add_player_mark(player: int, packet: str) -> str:
    """Put the mark of ``player`` in front of an encoded packet."""
    if not 0 <= player <= _INT_MAX:
        raise AolibError(f"aolib: {player} is not a player number")
    return f"@{player}#{packet}"
