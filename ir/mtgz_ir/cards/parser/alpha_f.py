"""Limited Edition Alpha's cards of lane F (mtg-zero ``docs/ENGINE.md``
290.6): colour and text changes, copies, Cyclopean Tomb, Illusionary Mask and
Word of Command.

:func:`build_alpha_f_printing` runs after :mod:`alpha_c`'s, the LAST builder of
``source._build_printing_unpinned``: it claims a single-faced instant,
noncreature artifact or enchantment, or creature whose every Oracle line it
reads, so no claimed card of another pool changes. Each recognizer captures
what varies (the colour, the word kind, the permanent phrase, the counter, the
land type); Illusionary Mask's and Word of Command's sentences are read whole
(one card prints each)."""

from __future__ import annotations

import re
from dataclasses import replace

from mtgz_ir.cards.parser.alpha_c import _COLORS, _phrase

_COLOR = "|".join(_COLORS)
_LAND_TYPE = "Plains|Island|Swamp|Mountain|Forest"
_SELF = r"this (?:artifact|enchantment|creature)"

_BECOMES_COLOR = re.compile(rf"^Target spell or permanent becomes (?P<color>{_COLOR})\.$")
_CHANGE_TEXT = re.compile(
    r"^Change the text of target spell or permanent by replacing all instances of one "
    r"(?P<words>color word|basic land type) with another\.$"
)
_FORK = re.compile(
    rf"^Copy target instant or sorcery spell, except that the copy is (?P<color>{_COLOR})\. "
    r"You may choose new targets for the copy\.$"
)
_ENTER_AS_COPY = re.compile(rf"^You may have {_SELF} enter as a copy of any (?P<rest>.+)$")
_KEEPS_COLOR = re.compile(
    r"^(?P<np>[a-z]+) on the battlefield, except it doesn't copy that (?P=np)'s color and it has \"(?P<quoted>.+)\"$"
)
_UPKEEP_COPY = re.compile(
    rf"^At the beginning of your upkeep, you may have {_SELF} become a copy of target (?P<np>[a-z]+), except it "
    r"doesn't copy that (?P=np)'s color and it has this ability\.$"
)
_MARK_LAND = re.compile(
    rf"^Put an? (?P<counter>[a-z]+) counter on target non-(?P<ex>{_LAND_TYPE}) land\. That land is an? "
    rf"(?P<type>{_LAND_TYPE}) for as long as it has an? (?P=counter) counter on it\.$"
)
_UNMARK_LAND = re.compile(
    rf"^When {_SELF} is put into a graveyard from the battlefield, at the beginning of each of your upkeeps for the "
    rf"rest of the game, remove all (?P<counter>[a-z]+) counters from a land that an? (?P=counter) counter was put "
    rf"onto with {_SELF} but that an? (?P=counter) counter has not been removed from with {_SELF}\.$"
)
_MASK = re.compile(
    r"^You may choose a creature card in your hand whose mana cost could be paid by some amount of, or all of, the "
    r"mana you spent on \{X\}\. If you do, you may cast that card face down as a (?P<p>\d+)/(?P<t>\d+) creature spell "
    r"without paying its mana cost\. If the creature that spell becomes as it resolves has not been turned face up "
    r"and would assign or deal damage, be dealt damage, or become tapped, instead it's turned face up and assigns or "
    r"deals damage, is dealt damage, or becomes tapped\.$"
)
_WORD_OF_COMMAND = (
    "Look at target opponent's hand and choose a card from it. You control that player until {name} finishes "
    "resolving. The player plays that card if able. While doing so, the player can activate mana abilities only if "
    "they're from lands that player controls and only if mana they produce is spent to activate other mana abilities "
    "of lands the player controls and/or to play that card. If the chosen card is cast as a spell, you control the "
    "player while that spell is resolving."
)
_RIDER = re.compile(r"^(?P<cost>[^:\"]+): (?P<effect>.+\.)(?P<rider> Activate only (?:as a sorcery|during your upkeep)\.)$")


def _spell_effect(line: str, name: str):
    """The effect of an instant's one line, or ``None``."""
    from mtgz_ir.effects.generic import alpha_f as af

    if m := _BECOMES_COLOR.match(line):
        return af.TargetSpellOrPermanentBecomesColor(color=_COLORS[m.group("color")])
    if m := _CHANGE_TEXT.match(line):
        return af.ChangeTextOfTargetSpellOrPermanent(
            words="color" if m.group("words") == "color word" else "basic_land_type"
        )
    if m := _FORK.match(line):
        return af.CopyTargetInstantOrSorcerySpellAsColor(color=_COLORS[m.group("color")])
    if name and line == _WORD_OF_COMMAND.replace("{name}", name):
        return af.ControlTargetOpponentWhileTheyPlayAChosenCard()
    return None


def _ability_effect(text: str):
    """The effect of an activated ability of this lane, or ``None``."""
    from mtgz_ir.effects.generic import alpha_f as af

    if m := _MARK_LAND.match(text):
        return af.PutCounterOnTargetLandItIsTypeWhileItHasIt(
            counter=m.group("counter"), land_type=m.group("type"), excluded=m.group("ex")
        )
    if m := _MASK.match(text):
        return af.MayCastCreatureCardForManaSpentOnXFaceDown(power=int(m.group("p")), toughness=int(m.group("t")))
    return None


def _activated_line(line: str):
    """``<cost>: <effect> Activate only <when>.``: the cost and the rider are
    the activated grammar's, read with an effect it knows."""
    from mtgz_ir.cards.parser.activated import _parse_activated_ability_line

    m = _RIDER.match(line)
    if m is None:
        return None
    effect = _ability_effect(m.group("effect"))
    if effect is None:
        return None
    ability = _parse_activated_ability_line(f"{m.group('cost')}: Draw a card.{m.group('rider')}")
    return None if ability is None else replace(ability, effect=effect)


def _trigger_line(line: str):
    from mtgz_ir.effects.base import TriggeredAbility
    from mtgz_ir.effects.generic import alpha_f as af
    from mtgz_ir.effects.predicates import YOU, Controlled, Event, IsSelf

    if m := _UPKEEP_COPY.match(line):
        f = _phrase(m.group("np"), plural=False)
        if f is None:
            return None
        return TriggeredAbility(
            event=Event.BEGINNING_OF_UPKEEP,
            predicate=Controlled(YOU),
            effect=af.SourceMayBecomeCopyOfTargetKeepingColor(target_filter=f),
        )
    if m := _UNMARK_LAND.match(line):
        return TriggeredAbility(
            event=Event.DIES,
            predicate=IsSelf(),
            effect=af.EachOfYourUpkeepsUnmarkALandOfThisPermanent(counter=m.group("counter")),
        )
    return None


def _copy_fields(line: str):
    """Printing fields of "You may have this <permanent> enter as a copy of
    any ..." (CR 707.5), or ``None``: ``cube_creatures_ub``'s grammar, and the
    exceptions "it doesn't copy that creature's color and it has "<a triggered
    ability>"" (CR 707.9a, c)."""
    from mtgz_ir.cards.parser.cube_creatures_ub import _COPY_TYPE_WORDS, _parse_enter_as_copy_line

    m = _ENTER_AS_COPY.match(line)
    if m is None:
        return None
    if k := _KEEPS_COLOR.match(m.group("rest")):
        trigger = _trigger_line(k.group("quoted"))
        if trigger is None or k.group("np") not in _COPY_TYPE_WORDS:
            return None
        return {
            "enters_as_copy_types": (_COPY_TYPE_WORDS[k.group("np")],),
            "enters_as_copy_keep_color": True,
            "enters_as_copy_add_triggers": (trigger,),
        }
    got = _parse_enter_as_copy_line(f"You may have this creature enter as a copy of any {m.group('rest')}")
    return None if got is None else dict(got.fields)


def build_alpha_f_printing(card: dict):
    """The printing of a card of this lane's shapes, or ``None``."""
    from mtgz_ir.cards.base import make_artifact, make_creature, make_enchantment, make_instant
    from mtgz_ir.cards.parser.text import _strip_reminder_text
    from mtgz_ir.cards.parser.type_line import _parse_type_line

    if card.get("card_faces") or card.get("layout", "normal") != "normal":
        return None
    supertypes, card_types, subtypes = _parse_type_line(card.get("type_line", ""))
    kind = card_types[0] if len(card_types) == 1 else None
    if supertypes or kind not in ("Artifact", "Creature", "Enchantment", "Instant") or (subtypes and kind != "Creature"):
        return None
    name, cost = card["name"], card.get("mana_cost", "")
    lines = [x for x in (_strip_reminder_text(raw).strip() for raw in card.get("oracle_text", "").split("\n")) if x]
    if kind == "Instant":
        effect = _spell_effect(lines[0], name) if len(lines) == 1 else None
        return None if effect is None else make_instant(name, cost, effect)
    fields: dict = {}
    triggers, activated = [], []
    for line in lines:
        if (got := _copy_fields(line)) is not None and not fields:
            fields = got
        elif (trig := _trigger_line(line)) is not None:
            triggers.append(trig)
        elif (ability := _activated_line(line)) is not None:
            activated.append(ability)
        else:
            return None
    if not lines:
        return None
    if kind == "Creature":
        if not fields:
            return None
        printing = make_creature(
            name,
            cost,
            int(card["power"]),
            int(card["toughness"]),
            subtypes=tuple(subtypes),
            triggered_abilities=tuple(triggers),
            activated_abilities=tuple(activated),
        )
    else:
        printing = (make_artifact if kind == "Artifact" else make_enchantment)(
            name, cost, triggered_abilities=tuple(triggers), activated_abilities=tuple(activated)
        )
    return replace(printing, **fields) if fields else printing


__all__ = ["build_alpha_f_printing"]
