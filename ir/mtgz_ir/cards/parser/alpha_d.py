"""Limited Edition Alpha's cards of lane D (mtg-zero ``docs/ENGINE.md``
290.4): damage prevention, redirection and other replacement effects.

:func:`build_alpha_d_printing` is the last builder of
``source._build_printing_unpinned``: it sees only cards every earlier builder
declined, so no claimed card of another pool changes. It claims a single-faced
artifact, enchantment (not an Aura), instant, sorcery or creature with a
numeric power and toughness whose every oracle line is a board line
(:func:`_board_line`), a triggered ability line (:func:`_trigger_line`), an
activated ability line, or a spell's effect (:func:`_effect`; with "Choose one
—", one mode a line). What these readers decline is read by the shared
grammars; a line nothing reads leaves the card unclaimed."""

from __future__ import annotations

import re
from dataclasses import replace

_COLORS = {"white": "W", "blue": "U", "black": "B", "red": "R", "green": "G"}
_COLOR = "|".join(_COLORS)
_SELF = r"this (?:creature|artifact|enchantment|permanent)"
_KW = "flying|plainswalk|islandwalk|swampwalk|mountainwalk|forestwalk"


def _amount(text: str):
    from mtgz_ir.effects.formulas import ResolvingX

    return ResolvingX() if text == "X" else int(text)


_RECIPIENT = r"(?P<to>you|any target|" + _SELF + ")"
_PREVENT_NEXT = rf"Prevent the next (?P<n>\d+|X) damage that would be dealt to {_RECIPIENT} this turn\."
_PREVENT_NEXT_RE = re.compile(rf"^{_PREVENT_NEXT}$")
_PREVENT_NEXT_AND_PAY = re.compile(
    rf"^{_PREVENT_NEXT} Until end of turn, you may pay (?P<cost>(?:\{{(?:\d+|[WUBRGC])\}})+) any time you could cast "
    r"an instant\. If you do, prevent the next (?P<more>\d+) damage that would be dealt to that permanent or player "
    r"this turn\.$"
)
_PREVENT_NEXT_TIME = re.compile(
    rf"^The next time an? (?:(?P<color>{_COLOR}) )?source of your choice would deal damage to you this turn, prevent "
    r"that damage\.(?P<gain> You gain life equal to the damage prevented this way\.)?$"
)
_ALL_BUT = re.compile(
    r"^The next time an unblocked creature of your choice would deal combat damage to you this turn, prevent all but "
    r"(?P<n>\d+) of that damage\.$"
)
_REDIRECT_TIME = re.compile(
    r"^The next time a source of your choice would deal damage to target creature this turn, that source deals that "
    r"damage to you instead\.$"
)
_REDIRECT_NEXT = re.compile(
    r"^The next (?P<n>\d+) damage that would be dealt to this creature this turn is dealt to its owner instead\.$"
)


def _recipient(np: str) -> str:
    return {"you": "you", "any target": "any_target"}.get(np, "self")


def _effect(text: str, name: str):
    """The effect of one whole spell, mode or activated ability, or ``None``."""
    from mtgz_ir.effects.combinators import Sequence
    from mtgz_ir.effects.generic import alpha_d as ad

    if m := _PREVENT_NEXT_RE.match(text):
        return ad.PreventNextDamageThisTurn(_amount(m.group("n")), _recipient(m.group("to")))
    if m := _PREVENT_NEXT_AND_PAY.match(text):
        # ("that permanent or player": only a target is either.)
        if m.group("to") != "any target":
            return None
        return Sequence(
            effects=(
                ad.PreventNextDamageThisTurn(_amount(m.group("n")), "any_target"),
                ad.MayPayForMorePreventionThisTurn(m.group("cost"), int(m.group("more"))),
            )
        )
    if m := _PREVENT_NEXT_TIME.match(text):
        color = _COLORS[m.group("color")] if m.group("color") else None
        return ad.PreventNextTimeChosenSourceDamagesYou(color, bool(m.group("gain")))
    if m := _ALL_BUT.match(text):
        return ad.PreventAllButFromChosenUnblockedCreature(int(m.group("n")))
    if _REDIRECT_TIME.match(text):
        return ad.RedirectNextTimeChosenSourceDamagesTargetToYou()
    if m := _REDIRECT_NEXT.match(text):
        return ad.RedirectNextDamageFromSelfToOwner(int(m.group("n")))
    return None


_COUNTER_SHIELD = re.compile(
    r"^For each 1 damage that would be dealt to this creature, if it has an? (?P<k>[+-]\d/[+-]\d|[a-z]+) counter on "
    r"it, remove an? (?P=k) counter from it and prevent that 1 damage\.$"
)
_BODYGUARD = re.compile(
    r"^(?P<untapped>As long as this creature is untapped, )?[aA]ll damage that would be dealt to you by unblocked "
    r"creatures is dealt to this creature instead\.$"
)
_SKIP_DRAW = re.compile(
    r"^If you would draw a card during your draw step, instead you may skip that draw\. If you do, until your next "
    rf"turn, you can't be attacked except by creatures with (?P<a>{_KW})(?: and/or (?P<b>{_KW}))?\.$"
)


def _board_line(line: str):
    """The board rule of a static ability line, or ``None``."""
    from mtgz_ir.effects.generic import alpha_d as ad

    if m := _COUNTER_SHIELD.match(line):
        return ad.RemoveCounterToPreventEachDamage(m.group("k"))
    if m := _BODYGUARD.match(line):
        return ad.RedirectUnblockedCreaturesDamageToSelf(bool(m.group("untapped")))
    if m := _SKIP_DRAW.match(line):
        return ad.MaySkipDrawStepDrawForNoAttacks(tuple(k for k in (m.group("a"), m.group("b")) if k))
    if re.match(rf"^As {_SELF} enters, you lose life equal to your life total\.$", line):
        return ad.LoseLifeEqualToLifeTotalAsEnters()
    if line == "You don't lose the game for having 0 or less life.":
        return ad.DontLoseForNoLife()
    if line == "If you would gain life, draw that many cards instead.":
        return ad.DrawInsteadOfGainingLife()
    return None


def _trigger_line(line: str):
    """A triggered ability this lane's grammar reads, or ``None``."""
    from mtgz_ir.cards.base import TriggeredAbility
    from mtgz_ir.effects.generic import alpha_d as ad
    from mtgz_ir.effects.generic.roto_walkers import LoseTheGame
    from mtgz_ir.effects.predicates import YOU, Controlled, Event, IsSelf

    m = re.match(r"^When(?:ever)? (?P<event>[^,]+), (?P<effect>.+)$", line)
    if m is None:
        return None
    event, predicate = None, None
    if m.group("event") == "you're dealt damage":
        event, predicate = Event.PLAYER_DEALT_DAMAGE, Controlled(YOU)
    elif re.match(rf"^{_SELF} (?:dies|is put into a graveyard from the battlefield)$", m.group("event")):
        event, predicate = Event.DIES, IsSelf()
    effect = {
        "sacrifice that many nontoken permanents. If you can't, you lose the game.": (
            ad.SacrificeThatManyNontokenPermanentsOrLose() if event == Event.PLAYER_DEALT_DAMAGE else None
        ),
        "you lose the game.": LoseTheGame(),
        "its owner loses half their life, rounded up.": (
            ad.SourcesOwnerLosesHalfLifeRoundedUp() if event == Event.DIES else None
        ),
    }.get(m.group("effect"))
    if event is None or effect is None:
        return None
    return TriggeredAbility(event=event, effect=effect, predicate=predicate)


def _activated_line(line: str):
    """``<cost>: <effect>[ <rider>]``: the shared grammar, else its cost and
    rider with one of this module's effects."""
    from mtgz_ir.cards.parser.activated import _inline_phase_riders, _parse_activated_ability_line

    ability = _parse_activated_ability_line(line)
    if ability is not None:
        return ability
    m = re.match(r"^(?P<cost>[^:\"]+): (?P<effect>.+)$", line)
    if m is None:
        return None
    text, rider = m.group("effect"), ""
    for suffix, _ in _inline_phase_riders():
        if text.endswith(suffix):
            text, rider = text[: -len(suffix)], suffix
            break
    effect = _effect(text, "")
    if effect is None:
        return None
    # (Cost and rider are read by the shared grammar, with an effect it knows.)
    ability = _parse_activated_ability_line(f"{m.group('cost')}: Draw a card.{rider}")
    return None if ability is None else replace(ability, effect=effect)


def _spell_effect(lines: list[str], name: str):
    from mtgz_ir.cards.parser.alpha_c import _effect as _alpha_c_effect
    from mtgz_ir.effects.combinators import ModalChooseOne

    def one(text: str):
        return _effect(text, name) or _alpha_c_effect(text, name)

    if lines and lines[0] == "Choose one —":
        modes = [one(x[2:]) if x.startswith("• ") else None for x in lines[1:]]
        if len(modes) < 2 or any(x is None for x in modes):
            return None
        return ModalChooseOne(modes=tuple(modes), or_both=False)
    return one(lines[0]) if len(lines) == 1 else None


def build_alpha_d_printing(card: dict):
    """The printing of a card of this lane's shapes, or ``None``."""
    from mtgz_ir.cards.base import make_artifact, make_creature, make_enchantment, make_instant, make_sorcery
    from mtgz_ir.cards.parser.creature_builder import _parse_enters_with_x_counters_line
    from mtgz_ir.cards.parser.text import _strip_reminder_text
    from mtgz_ir.cards.parser.type_line import _parse_type_line

    if card.get("card_faces") or card.get("layout", "normal") != "normal":
        return None
    supertypes, card_types, subtypes = _parse_type_line(card.get("type_line", ""))
    kinds = (("Artifact",), ("Enchantment",), ("Instant",), ("Sorcery",), ("Creature",))
    if supertypes or tuple(card_types) not in kinds or (subtypes and card_types[0] != "Creature"):
        return None
    name, cost, kind = card["name"], card.get("mana_cost", ""), card_types[0]
    lines = [x for x in (_strip_reminder_text(raw).strip() for raw in card.get("oracle_text", "").split("\n")) if x]
    if kind in ("Instant", "Sorcery"):
        effect = _spell_effect(lines, name)
        return None if effect is None else (make_instant if kind == "Instant" else make_sorcery)(name, cost, effect)
    rules, triggers, activated, x_counters = [], [], [], None
    for line in lines:
        if kind == "Creature" and _parse_enters_with_x_counters_line(line):
            x_counters = "x"
        elif (rule := _board_line(line)) is not None:
            rules.append(rule)
        elif (trig := _trigger_line(line)) is not None:
            triggers.append(trig)
        elif (ability := _activated_line(line)) is not None:
            activated.append(ability)
        else:
            return None
    abilities = {"triggered_abilities": tuple(triggers), "activated_abilities": tuple(activated)}
    if kind == "Creature":
        try:
            power, toughness = int(card["power"]), int(card["toughness"])
        except (KeyError, ValueError):
            return None
        printing = make_creature(
            name, cost, power, toughness, subtypes=tuple(subtypes), enters_with_counters_from_x=x_counters, **abilities
        )
    else:
        printing = (make_artifact if kind == "Artifact" else make_enchantment)(name, cost, **abilities)
    return replace(printing, board_rules=tuple(rules)) if rules else printing


__all__ = ["build_alpha_d_printing"]
