"""Text-changing effects (CR 612; mtg-zero ``docs/ENGINE.md`` 290.6): what a
card is once its color words or basic land type words are replaced.

"Change the text of target spell or permanent by replacing all instances of one
color word with another" (Sleight of Mind), "... one basic land type with
another" (Magical Hack). The changed card is read by the parser like any other:
the words of its rules text and type line are replaced and the result is
parsed, so every ability a word is in changes, whatever it is (a filter, a
landwalk, protection, a land's type and the mana it taps for, CR 305.6).

Only words used as color words and basic land types change (CR 612.2): not the
card's own name or another card's ("Island Fish Jasconius", 612.2a; the ruling
"you can't change proper nouns"), not a mana symbol (``{B}`` is no word), and not
a word inside another ("redirected").

A sequence of changes is a function of the printed words: replacing black by
red and then red by green makes the printed black and red green.
``variants`` gives a card's text under every such function of the words it has
(the identity left out).
"""

from __future__ import annotations

import itertools
import re
from typing import Mapping

COLOR_WORDS = ("white", "blue", "black", "red", "green")
LAND_WORDS = ("Plains", "Island", "Swamp", "Mountain", "Forest")

# A color word stands alone or after "non" ("nonblack"); a basic land type alone,
# after "non-" ("non-Swamp"), in the plural, or in its landwalk ("swampwalk", CR
# 702.14: "a [type]walk ability").
_COLOR = re.compile(r"(?<![A-Za-z])([Nn]on-?)?(white|blue|black|red|green)(?![A-Za-z])", re.IGNORECASE)
_LAND = re.compile(
    r"(?:(?P<art>\b[Aa]n?) )?(?<![A-Za-z])(?P<non>[Nn]on-?)?"
    r"(?P<word>plains|island|swamp|mountain|forest)(?P<plural>s(?![A-Za-z]))?(?P<walk>walk(?:er)?)?(?![A-Za-z])",
    re.IGNORECASE,
)
# Before a "Plains" that is one land; else it is the plural.
_SINGULAR = re.compile(
    r"(?:\b(?:a|an|target|another|this|that|the|one|each|every|nonbasic|basic|enchanted)(?: \w+)?) $", re.IGNORECASE
)
_NAMED = re.compile(r"\bnamed ([A-Z][\w',-]*(?: (?:[A-Z][\w',-]*|of|the|and))*)")


def _masked(card: Mapping, text: str) -> list[tuple[str, bool]]:
    """``text`` in pieces; True for one whose words may change: not the card's
    name, a name after "named", a mana symbol."""
    names = {card.get("name", "")} | {m.group(1) for m in _NAMED.finditer(text)}
    names |= {n.split(",")[0] for n in names if "," in n}
    parts = [re.escape(n) for n in sorted(names, key=len, reverse=True) if n and any(w in n.lower() for w in _ALL_LOWER)]
    parts.append(r"\{[^}]*\}")
    pieces: list[tuple[str, bool]] = []
    at = 0
    for m in re.finditer("|".join(parts), text):
        pieces.append((text[at:m.start()], True))
        pieces.append((m.group(0), False))
        at = m.end()
    pieces.append((text[at:], True))
    return pieces


_ALL_LOWER = tuple(COLOR_WORDS) + tuple(w.lower() for w in LAND_WORDS)


def _like(word: str, pattern: str) -> str:
    return word.capitalize() if pattern[:1].isupper() else word.lower()


def _change(card: Mapping, text: str, colors: Mapping[str, str], lands: Mapping[str, str]) -> str:
    def color(m: re.Match) -> str:
        new = colors.get(m.group(2).lower())
        return m.group(0) if new is None else (m.group(1) or "") + _like(new, m.group(2))

    out = []
    for piece, free in _masked(card, text):
        if not free:
            out.append(piece)
            continue
        piece = _COLOR.sub(color, piece)

        def land(m: re.Match, piece: str = piece) -> str:
            old = m.group("word").capitalize()
            new = lands.get(old)
            if new is None:
                return m.group(0)
            walk = m.group("walk") or ""
            one = bool(walk) or bool(m.group("art")) or bool(m.group("non"))
            if old == "Plains" and not one:
                one = _SINGULAR.search(piece[: m.start()]) is not None
            plural = bool(m.group("plural")) or old == "Plains" and not one
            word = _like(new, m.group("word")) + ("s" if plural and new != "Plains" else "")
            art = m.group("art")
            if art and not m.group("non"):
                art = art[0] + ("n" if new == "Island" else "")
            return (art + " " if art else "") + (m.group("non") or "") + word + walk

        out.append(_LAND.sub(land, piece))
    return "".join(out)


def _change_types(type_line: str, lands: Mapping[str, str]) -> str:
    """The type line: each subtype once."""
    left, dash, right = type_line.partition(" — ")
    if not dash:
        return type_line
    subs: list[str] = []
    for s in right.split(" "):
        s = lands.get(s, s)
        if s not in subs:
            subs.append(s)
    return left + dash + " ".join(subs)


_MANA = {"Plains": "{W}", "Island": "{U}", "Swamp": "{B}", "Mountain": "{R}", "Forest": "{G}"}
_REMINDER = re.compile(r"\s*\([^()]*\)")


def words_of(card: Mapping) -> tuple[tuple[str, ...], tuple[str, ...]]:
    """The color words and the basic land types in the card's rules text and
    type line (not in reminder text, which has no rules meaning, CR 207.2)."""
    colors: set[str] = set()
    lands: set[str] = set()
    text = _REMINDER.sub("", card.get("oracle_text") or "")
    for piece, free in _masked(card, text):
        if free:
            colors |= {m.group(2).lower() for m in _COLOR.finditer(piece)}
            lands |= {m.group("word").capitalize() for m in _LAND.finditer(piece)}
    _, _, right = (card.get("type_line") or "").partition(" — ")
    lands |= {s for s in right.split(" ") if s in LAND_WORDS}
    return tuple(w for w in COLOR_WORDS if w in colors), tuple(w for w in LAND_WORDS if w in lands)


def changed(card: Mapping, words: Mapping[str, str]) -> dict:
    """The raw record of ``card`` with each word of ``words`` replaced (all at
    once)."""
    colors = {a: b for a, b in words.items() if a in COLOR_WORDS}
    lands = {a: b for a, b in words.items() if a in LAND_WORDS}
    out = dict(card)
    # (Reminder text goes: it explains the printed words. But a land's "({T}: Add
    # {G}.)" is how the parser reads the mana ability its basic land types give
    # it, CR 305.6: the new types' is written instead.)
    out["oracle_text"] = _change(card, _REMINDER.sub("", card.get("oracle_text") or ""), colors, lands)
    out["type_line"] = _change_types(card.get("type_line") or "", lands)
    left, _, right = out["type_line"].partition(" — ")
    mana = [_MANA[s] for s in right.split(" ") if s in _MANA] if "Land" in left else []
    if mana:
        listed = " or ".join(mana) if len(mana) < 3 else ", ".join(mana[:-1]) + ", or " + mana[-1]
        rest = out["oracle_text"].strip()
        out["oracle_text"] = f"({{T}}: Add {listed}.)" + ("\n" + rest if rest else "")
    return out


def variants(card: Mapping) -> list[tuple[dict[str, str], dict]]:
    """Every (word -> word, changed record) of the card but its own text; the
    words each function keeps left out."""
    colors, lands = words_of(card)
    found = []
    for tos in itertools.product(*([COLOR_WORDS] * len(colors) + [LAND_WORDS] * len(lands))):
        words = {a: b for a, b in zip(colors + lands, tos) if a != b}
        if words:
            found.append((words, changed(card, words)))
    return found


__all__ = ["COLOR_WORDS", "LAND_WORDS", "changed", "variants", "words_of"]
