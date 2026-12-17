"""Limited Edition Alpha's combat rewriters (pool ``alpha``, lane e;
docs/ENGINE.md 290.5).

* :func:`build_alpha_combat_printing` -- the last builder of
  ``source._build_printing_unpinned``: an instant or an enchantment whose
  every paragraph this module reads (so no claimed card changes);
* :func:`parse_alpha_combat_effect` -- effect phrases of permanents'
  abilities (``roto_board.parse_roto_board_effect``).

The classes are ``effects.generic.alpha_combat``. Each sentence of these
cards is printed once in the pools, so it is read whole; what a sentence
names (a subtype, the window of a turn, the colour word of a permanent
phrase) is captured."""

from __future__ import annotations

import re
from dataclasses import replace

_CAST_ONLY = re.compile(r"^Cast this spell only (?P<window>.+)\.$")

_BLOCKS_EACH = re.compile(
    r"^target (?P<np>creature) defending player controls can block any number of "
    r"creatures this turn\. It blocks each attacking creature this turn if able$"
)
_PILES_INSTEAD = (
    "this turn, instead of declaring blockers, each defending player chooses any number of "
    "creatures they control and divides them into a number of piles equal to the number of "
    "attacking creatures for whom that player is the defending player. Creatures those "
    "players control that can block additional creatures may likewise be put into "
    "additional piles. Assign each pile to a different one of those attacking creatures at "
    "random. Each creature in a pile that can block the creature that pile is assigned to "
    "does so"
)
_REMOVE_AND_REBLOCK = re.compile(
    r"^remove target (?P<np>creature) defending player controls from combat\. Creatures it "
    r"was blocking that had become blocked by only that creature this combat become "
    r"unblocked\. You may have it block an attacking creature of your choice$"
)
_LABELLED_PILES = (
    'each defending player divides all creatures without flying they control into a "left" '
    'pile and a "right" pile. Then, for each attacking creature you control, choose "left" '
    'or "right." That creature can\'t be blocked this combat except by creatures with '
    "flying and creatures in a pile with the chosen label"
)
_ATTACKS_OR_DESTROYED = re.compile(
    r"^choose target (?:non-(?P<sub>[A-Z][a-z]+) )?creature the active player has controlled "
    r"continuously since the beginning of the turn\. That creature attacks this turn if "
    r"able\. Destroy it at the beginning of the next end step if it didn't attack this turn$"
)
_ALL_ATTACK_OR_DESTROYED = re.compile(
    r"^creatures the active player controls attack this turn if able\nat the beginning of "
    r"the next end step, destroy all non-(?P<sub>[A-Z][a-z]+) creatures that player controls "
    r"that didn't attack this turn\. Ignore this effect for each creature the player didn't "
    r"control continuously since the beginning of the turn$"
)


def combat_window(words: str) -> str | None:
    """The key of ``COMBAT_WINDOWS`` the words name, or ``None``."""
    from mtgz_ir.effects.generic.alpha_combat import COMBAT_WINDOWS

    for key, text in COMBAT_WINDOWS.items():
        if words == text:
            return key
    return None


def parse_alpha_combat_effect(phrase: str):
    """The effect of a normalized phrase (lower-case first letter, no final
    period; paragraphs joined by a newline), or ``None``."""
    from mtgz_ir.effects import object_predicates as op
    from mtgz_ir.effects.generic import alpha_combat as ac
    from mtgz_ir.effects.targets import TargetSpec

    if _BLOCKS_EACH.match(phrase):
        f = op.IsCreature() & ac.ControlledByDefendingPlayer()
        return ac.TargetBlocksEachAttackerThisTurn(targets=(TargetSpec(f),))
    if phrase == _PILES_INSTEAD:
        return ac.DefendersDividePilesInsteadOfBlocking()
    if _REMOVE_AND_REBLOCK.match(phrase):
        f = op.IsCreature() & ac.ControlledByDefendingPlayer()
        return ac.RemoveTargetFromCombatMayReblock(targets=(TargetSpec(f),))
    if phrase == _LABELLED_PILES:
        return ac.DefendersDivideCreaturesIntoLabelledPiles()
    m = _ATTACKS_OR_DESTROYED.match(phrase)
    if m is not None:
        f = op.IsCreature()
        if m.group("sub"):
            f = f & ~op.HasSubtype(m.group("sub"))
        f = f & ac.ControlledByActivePlayerSinceTurnBegan()
        return ac.TargetAttacksThisTurnOrIsDestroyed(targets=(TargetSpec(f),))
    m = _ALL_ATTACK_OR_DESTROYED.match(phrase)
    if m is not None:
        return ac.ActivePlayersCreaturesAttackOrAreDestroyed(except_subtype=m.group("sub"))
    return None


def _normalize(paragraph: str) -> str:
    return (paragraph[:1].lower() + paragraph[1:]).removesuffix(".")


def build_alpha_combat_printing(card: dict):
    """The printing of an instant ("Cast this spell only ...", then one
    effect) or an enchantment (triggered abilities "Whenever one or more
    creatures you control attack, ...") of this module's shapes."""
    from mtgz_ir.cards.base import make_enchantment, make_instant
    from mtgz_ir.cards.parser.text import _strip_reminder_text
    from mtgz_ir.cards.parser.type_line import _parse_type_line
    from mtgz_ir.effects.base import TriggeredAbility
    from mtgz_ir.effects.generic.alpha_combat import CastOnlyDuring
    from mtgz_ir.effects.predicates import YOU, Controlled, Event

    if card.get("card_faces") or card.get("layout", "normal") != "normal":
        return None
    supertypes, card_types, subtypes = _parse_type_line(card.get("type_line", ""))
    if supertypes or subtypes or tuple(card_types) not in (("Instant",), ("Enchantment",)):
        return None
    lines = [_strip_reminder_text(x).strip() for x in card.get("oracle_text", "").split("\n")]
    lines = [x for x in lines if x]
    name, cost = card["name"], card.get("mana_cost", "")
    if tuple(card_types) == ("Enchantment",):
        triggers = []
        for line in lines:
            m = re.match(r"^Whenever one or more creatures you control attack, (?P<eff>.+)\.$", line)
            effect = parse_alpha_combat_effect(m.group("eff")) if m else None
            if effect is None or effect.requires_target():
                return None
            triggers.append(TriggeredAbility(
                event=Event.YOU_ATTACK, predicate=Controlled(YOU), effect=effect,
            ))
        return make_enchantment(name, cost, triggered_abilities=tuple(triggers)) if triggers else None
    rules, body = [], []
    for line in lines:
        m = _CAST_ONLY.match(line)
        if m is None:
            body.append(_normalize(line))
            continue
        window = combat_window(m.group("window"))
        if window is None:
            return None
        rules.append(CastOnlyDuring(window=window))
    effect = parse_alpha_combat_effect("\n".join(body))
    if effect is None:
        return None
    printing = make_instant(name, cost, effect)
    return replace(printing, board_rules=tuple(rules)) if rules else printing


__all__ = ["build_alpha_combat_printing", "combat_window", "parse_alpha_combat_effect"]
