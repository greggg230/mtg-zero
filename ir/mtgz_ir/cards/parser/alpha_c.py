"""Limited Edition Alpha's cards of lane C (mtg-zero ``docs/ENGINE.md``
290.3): noncreature artifacts, triggered and taxing enchantments, X spells and
other spells.

:func:`build_alpha_c_printing` is the LAST builder of
``source._build_printing_unpinned``: it sees only cards every earlier builder
declined, so no claimed card of another pool changes. It claims a single-faced
noncreature artifact, enchantment (not an Aura), instant or sorcery whose
every oracle line one of three groups reads:

* a board line (:func:`_board_line`): a printing field (a board rule, a spell
  tax, "enters tapped", "no maximum hand size");
* a triggered ability line (:func:`_trigger_line`): an event clause
  (``_EVENTS``) and an effect (:func:`_effect`);
* an activated ability line (``<cost>: <effect>``), or, on an instant or
  sorcery, the spell's effect (:func:`_effect`).

Every recognizer captures what varies (the number, the colour, the permanent
phrase, read by ``roto_board.permanent_phrase``); a line none of them reads
leaves the card unclaimed. A few sentences are read whole: one Alpha card
prints each (noted at each), and a broader grammar waits for a second card."""

from __future__ import annotations

import re
from dataclasses import replace

_COLORS = {"white": "W", "blue": "U", "black": "B", "red": "R", "green": "G"}
_COLOR = "|".join(_COLORS)
_NUMBER = {"two": 2, "three": 3, "four": 4, "five": 5, "six": 6, "seven": 7}
_SELF = r"this (?:artifact|enchantment)"
_COST = r"(?:\{(?:\d+|[WUBRGC])\})+"


def _phrase(np: str, *, plural: bool):
    """``roto_board.permanent_phrase``, then "<permanent> with power N or
    greater", "<permanent> with[out] flying", and a conjunction of permanent
    phrases ("artifacts, creatures, and enchantments": each of them)."""
    from mtgz_ir.cards.parser.roto_board import permanent_phrase
    from mtgz_ir.effects.object_predicates import HasKeyword, HasPowerAtLeast, ObjectNot

    np = np.strip()
    if m := re.match(r"^(?P<np>.+) with power (?P<n>\d+) or greater$", np):
        base = _phrase(m.group("np"), plural=plural)
        return None if base is None else base & HasPowerAtLeast(int(m.group("n")))
    if m := re.match(r"^(?P<np>.+) with(?P<out>out)? flying$", np):
        base = _phrase(m.group("np"), plural=plural)
        if base is None:
            return None
        return base & (ObjectNot(HasKeyword("flying")) if m.group("out") else HasKeyword("flying"))
    if plural and (m := re.match(r"^(?P<list>[a-z]+(?:, [a-z]+)+), and (?P<last>[a-z]+)$", np)):
        parts = [_phrase(x, plural=True) for x in (*m.group("list").split(", "), m.group("last"))]
        if any(x is None for x in parts):
            return None
        out = parts[0]
        for x in parts[1:]:
            out = out | x
        return out
    if m := re.match(rf"^(?P<color>{_COLOR}) (?P<np>.+)$", np):
        from mtgz_ir.effects.value_predicates import HasColor

        base = _phrase(m.group("np"), plural=plural)
        return None if base is None else base & HasColor(_COLORS[m.group("color")])
    return permanent_phrase(np, plural=plural) or permanent_phrase(np[:1].lower() + np[1:], plural=plural)


def _basic_land_type(np: str, *, plural: bool):
    """A basic land type as a permanent phrase, singular or plural ("Forest",
    "Plains", "Swamps"; CR 205.3i)."""
    from mtgz_ir.cards.parser.legacy_lands_c import _BASIC_LAND_TYPES, basic_land_type_phrase
    from mtgz_ir.effects.object_predicates import HasSubtype

    if plural:
        return basic_land_type_phrase(np, plural=True)
    return HasSubtype(np) if np in _BASIC_LAND_TYPES else None


# ---------------------------------------------------------------------------
# Board lines.
# ---------------------------------------------------------------------------

_UNTAP_LIMIT = re.compile(
    r"^Players can't untap more than (?P<n>one|two|three) (?P<np>[a-z]+) during their untap steps\.$"
)
_DOESNT_UNTAP = re.compile(r"^(?P<np>.+) don't untap during their controllers' untap steps\.$")
_SKIP_UNTAP = "Players skip their untap steps."
_SPELL_TAX = re.compile(rf"^(?P<color>{_COLOR}) spells cost \{{(?P<n>[1-9])\}} more to cast\.$", re.I)
_ACTIVATION_TAX = re.compile(
    r"^Activated abilities of (?P<np>.+) cost \{(?P<n>[1-9])\} more to activate\.$"
)
_SPEND_AS = re.compile(
    rf"^You may spend (?P<a>{_COLOR}) mana as though it were (?P<b>{_COLOR}) mana\.$"
)
_ENTERS_TAPPED = re.compile(rf"^{_SELF} enters tapped\.$", re.I)
_CHOOSE_OPPONENT = re.compile(rf"^As {_SELF} enters, choose an opponent\.$")
# (Library of Leng: the one card with this replacement.)
_DISCARD_TO_TOP = (
    "If an effect causes you to discard a card, discard it, but you may put it on top of your "
    "library instead of into your graveyard."
)
_TAX_PER_TARGET = re.compile(
    r"^This spell costs \{(?P<n>[1-9])\} more to cast for each target beyond the first\.$"
)
_ONLY_COLOR_ON_X = re.compile(rf"^Spend only (?P<color>{_COLOR}) mana on X\.$")


def _board_line(line: str, spell: bool):
    """Printing fields of a board line, or ``None``."""
    from mtgz_ir.effects.generic import alpha_c as ac
    from mtgz_ir.effects.generic.card_flow import CardFilter
    from mtgz_ir.roto_board_statics import DoesntUntap, UntapLimit

    def rule(r):
        return {"board_rules": (r,)}

    if spell:
        if m := _TAX_PER_TARGET.match(line):
            return rule(ac.CostsMorePerTargetBeyondFirst(amount=int(m.group("n"))))
        if m := _ONLY_COLOR_ON_X.match(line):
            return rule(ac.SpendOnlyColorOnX(color=_COLORS[m.group("color")]))
        return None
    if m := _UNTAP_LIMIT.match(line):
        f = _phrase(m.group("np"), plural=m.group("n") != "one")
        if f is None:
            return None
        n = {"one": 1, "two": 2, "three": 3}[m.group("n")]
        return rule(UntapLimit(permanent_filter=f, limit=n, label=m.group("np")))
    if m := _DOESNT_UNTAP.match(line):
        np = m.group("np")
        f = _phrase(np[:1].lower() + np[1:], plural=True)
        return None if f is None else rule(DoesntUntap(permanent_filter=f, label=np.lower()))
    if line == _SKIP_UNTAP:
        return rule(ac.PlayersSkipUntapSteps())
    if m := _SPELL_TAX.match(line):
        color = _COLORS[m.group("color").lower()]
        return {"spell_cost_increases": ((CardFilter(color=color), int(m.group("n"))),)}
    if m := _ACTIVATION_TAX.match(line):
        f = _phrase(m.group("np"), plural=True)
        if f is None:
            return None
        return rule(ac.ActivatedAbilitiesCostMore(permanent_filter=f, amount=int(m.group("n")), label=m.group("np")))
    if m := _SPEND_AS.match(line):
        return rule(ac.SpendManaAsThoughAnotherColor(spend=_COLORS[m.group("a")], as_though=_COLORS[m.group("b")]))
    if _ENTERS_TAPPED.match(line):
        return {"enters_tapped": True}
    if _CHOOSE_OPPONENT.match(line):
        return rule(ac.ChooseOpponentAsEnters())
    if line == _DISCARD_TO_TOP:
        return rule(ac.DiscardToTopOfLibraryInstead())
    return None


# ---------------------------------------------------------------------------
# Triggered abilities: the event clause, then the effect.
# ---------------------------------------------------------------------------

_TRIGGER = re.compile(r"^(?P<event>(?:Whenever|At) [^,]+(?:, if [^,]+)?), (?P<effect>.+)$")
_STEPS = {"upkeep": "BEGINNING_OF_UPKEEP", "draw step": "BEGINNING_OF_DRAW_STEP", "end step": "BEGINNING_OF_END_STEP"}


def _event(clause: str):
    """``(event, predicate)`` of a trigger's event clause (with its
    intervening "if"), or ``None``."""
    from mtgz_ir.effects.generic import alpha_c as ac
    from mtgz_ir.effects.object_predicates import IsTapped, ObjectNot
    from mtgz_ir.effects.value_predicates import HasColor
    from mtgz_ir.effects.predicates import OPPONENT, YOU, Always, Controlled, Event, Source, StateBound, Subject

    if m := re.match(r"^At the beginning of each player's (?P<step>upkeep|draw step|end step)(?P<rest>, if .+)?$", clause):
        event, pred, rest = Event[_STEPS[m.group("step")]], Always(), m.group("rest")
        if rest is None:
            return event, pred
        if re.match(rf"^, if {_SELF} is untapped$", rest):
            return event, Source(ObjectNot(IsTapped()))
        return None
    if re.match(r"^At the beginning of the chosen player's upkeep$", clause):
        return Event.BEGINNING_OF_UPKEEP, ac.IsChosenPlayer()
    if re.match(r"^At the beginning of your upkeep$", clause):
        return Event.BEGINNING_OF_UPKEEP, Controlled(YOU)
    if m := re.match(r"^At the beginning of the end step, if no (?P<np>[a-z ]+) are on the battlefield$", clause):
        f = _phrase(m.group("np"), plural=True)
        return None if f is None else (Event.BEGINNING_OF_END_STEP, StateBound(ac.NoneOnTheBattlefield(f)))
    if m := re.match(r"^Whenever an? (?P<np>[a-z ]+) enters$", clause):
        f = _phrase(m.group("np"), plural=False)
        return None if f is None else (Event.ENTERS, Subject("obj", f))
    if m := re.match(r"^Whenever an? (?P<np>[a-z ]+) (?:is put into a graveyard from the battlefield|dies)$", clause):
        f = _phrase(m.group("np"), plural=False)
        return None if f is None else (Event.DIES, Subject("obj", f))
    if m := re.match(r"^Whenever an? (?P<np>[A-Za-z]+) an opponent controls becomes tapped$", clause):
        f = _basic_land_type(m.group("np"), plural=False) or _phrase(m.group("np"), plural=False)
        return None if f is None else (Event.BECOMES_TAPPED, Subject("obj", f) & Controlled(OPPONENT))
    if m := re.match(rf"^Whenever a player casts an? (?P<color>{_COLOR}) spell$", clause):
        return Event.IS_CAST, Subject("spell", HasColor(_COLORS[m.group("color")]))
    if m := re.match(r"^Whenever a player taps an? (?P<np>[a-z ]+) for mana$", clause):
        f = _phrase(m.group("np"), plural=False)
        return None if f is None else (Event.TAPPED_FOR_MANA, Subject("obj", f))
    return None


def _trigger_line(line: str):
    from mtgz_ir.effects.base import TriggeredAbility
    from mtgz_ir.effects.predicates import Event

    m = _TRIGGER.match(line)
    if m is None:
        return None
    ev = _event(m.group("event"))
    if ev is None:
        return None
    effect = _effect(m.group("effect"), "", trigger=ev[0])
    if effect is None:
        return None
    from mtgz_ir.effects.generic import alpha_c as ac

    if isinstance(effect, ac.AddOneManaOfTypeProduced) and ev[0] != Event.TAPPED_FOR_MANA:
        return None
    return TriggeredAbility(event=ev[0], predicate=ev[1], effect=effect)


# ---------------------------------------------------------------------------
# Effects.
# ---------------------------------------------------------------------------


def _amount(text: str):
    from mtgz_ir.effects.formulas import ResolvingX

    return ResolvingX() if text == "X" else int(text)


def _effect(text: str, name: str, trigger=None):
    """The effect of one whole ability or spell text (capital first letter,
    final period; ``name`` the card's, "" where the text says "this
    <permanent>"), or ``None``. ``trigger``: the ability's event."""
    text = text[:1].upper() + text[1:]
    for rec in (_damage_effect, _trigger_effect, _removal_effect, _spell_effect):
        eff = rec(text, name, trigger)
        if eff is not None:
            return eff
    return None


def _that_players(np: str):
    """A formula about "that player" ("the number of ..."), or ``None``."""
    from mtgz_ir.effects.generic import alpha_c as ac

    if m := re.match(r"^cards in their hand minus (?P<n>\d+)$", np):
        return ac.ThatPlayersCardsInHandMinus(n=int(m.group("n")))
    if np == "untapped lands they controlled at the beginning of this turn":
        return ac.ThatPlayersUntappedLandsAsTurnBegan()
    if m := re.match(r"^(?P<np>.+) they control$", np):
        f = _basic_land_type(m.group("np"), plural=True) or _phrase(m.group("np"), plural=True)
        return None if f is None else ac.ThatPlayersPermanentsMatching(predicate=f)
    return None


def _damage_effect(text: str, name: str, trigger):
    from mtgz_ir.effects.generic import alpha_c as ac

    who = re.escape(name) if name else _SELF
    m = re.match(rf"^(?:{who}) deals (?P<rest>.+)\.$", text, re.I if not name else 0)
    if m is None:
        return None
    rest = m.group("rest")
    if trigger is not None:
        if m := re.match(r"^(?P<n>\d+) damage to that player$", rest):
            return ac.DealDamageToThatPlayer(amount=int(m.group("n")))
        if m := re.match(r"^(?P<n>\d+) damage to that (?P<np>[a-z]+)'s controller$", rest):
            return ac.DealDamageToItsController(amount=int(m.group("n")))
        m = re.match(r"^X damage to that player, where X is the number of (?P<np>.+)$", rest) or re.match(
            r"^damage to that player equal to the number of (?P<np>.+)$", rest
        )
        f = _that_players(m.group("np")) if m else None
        return None if f is None else ac.DealDamageToThatPlayer(amount=f)
    if m := re.match(r"^(?P<n>\d+|X) damage to each (?P<np>creature(?: with(?:out)? flying)?) and each player$", rest):
        return ac.DealDamageToEachCreatureAndEachPlayer(
            amount=_amount(m.group("n")), creature_filter=_phrase(m.group("np"), plural=False)
        )
    if m := re.match(r"^(?P<n>\d+) damage to any target and (?P<you>\d+) damage to you$", rest):
        return ac.DealDamageAnyTargetAndYou(amount=int(m.group("n")), to_you=int(m.group("you")))
    if m := re.match(r"^(?P<n>\d+|X) damage divided evenly, rounded down, among any number of targets$", rest):
        return ac.DealDamageDividedEvenlyAmongAnyNumberOfTargets(amount=_amount(m.group("n")))
    if m := re.match(
        r"^(?P<n>\d+|X) damage to any target\. If it's a creature, it can't be regenerated this turn, and if it "
        r"would die this turn, exile it instead$",
        rest,
    ):
        return ac.DealDamageNoRegenerationExileIfDies(amount=_amount(m.group("n")))
    if m := re.match(
        r"^(?P<n>\d+|X) damage to any target\. You gain life equal to the damage dealt, but not more life than the "
        r"player's life total before the damage was dealt, the planeswalker's loyalty before the damage was dealt, "
        r"or the creature's toughness$",
        rest,
    ):
        return ac.DealDamageGainLifeCappedByTarget(amount=_amount(m.group("n")))
    return None


def _trigger_effect(text: str, name: str, trigger):
    from mtgz_ir.effects import GainLife, OptionalManaCostThenEffect, SacrificeSelf
    from mtgz_ir.effects.generic import alpha_c as ac
    from mtgz_ir.effects.generic.legacy_spells import PayManaOrElse

    if trigger is None:
        return None
    if m := re.match(r"^You gain (?P<n>\d+) life\.$", text):
        return GainLife(amount=int(m.group("n")))
    if m := re.match(rf"^You may pay (?P<cost>{_COST})\. If you do, (?P<effect>.+)$", text):
        inner = _effect(m.group("effect"), name, trigger)
        return None if inner is None else OptionalManaCostThenEffect(cost_str=m.group("cost"), inner_effect=inner)
    if re.match(rf"^Sacrifice {_SELF}\.$", text):
        return SacrificeSelf()
    if m := re.match(rf"^Sacrifice {_SELF} unless you pay (?P<cost>{_COST})\.$", text):
        return PayManaOrElse(cost=m.group("cost"), otherwise=SacrificeSelf())
    if text == "That player draws an additional card.":
        return ac.ThatPlayerDraws(count=1)
    if m := re.match(r"^That player adds one mana of any type that (?P<np>[a-z]+) produced\.$", text):
        return ac.AddOneManaOfTypeProduced()
    return None


def _removal_effect(text: str, name: str, trigger):
    from mtgz_ir.effects.generic import alpha_c as ac
    from mtgz_ir.effects.generic.targeted_removal import RemoveAllMatching, RemoveTargetPermanents

    if m := re.match(r"^Destroy all (?P<np>.+)\.$", text):
        np = m.group("np")
        f = _basic_land_type(np, plural=True) or _phrase(np, plural=True)
        return None if f is None else RemoveAllMatching(permanent_filter=f, label=f"all {np}")
    if m := re.match(
        rf"^Destroy X target (?P<np>[A-Za-z]+)\. {re.escape(name)} deals damage to each creature and each player "
        r"equal to the number of (?P<np2>[A-Za-z]+) put into a graveyard this way\.$",
        text,
    ):
        if not name or m.group("np") != m.group("np2"):
            return None
        f = _basic_land_type(m.group("np"), plural=True)
        return None if f is None else ac.DestroyXTargetsThenDamagePerDestroyed(target_filter=f)
    if m := re.match(r"^Destroy target (?P<np>.+)\. It can't be regenerated\.$", text):
        f = _destroy_phrase(m.group("np"))
        if f is None:
            return None
        return RemoveTargetPermanents(action="destroy", target_filter=f, can_be_regenerated=False)
    return None


def _destroy_phrase(np: str):
    """A target phrase of "Destroy target <np>": a creature type alone
    ("Wall": a permanent with that creature type, CR 205.3m), "non<type>,
    non<color> <permanent>", else a permanent phrase."""
    from mtgz_ir.effects.object_predicates import HasSubtype, IsArtifact, ObjectNot
    from mtgz_ir.effects.value_predicates import HasColor

    if re.match(r"^[A-Z][a-z]+$", np):
        return HasSubtype(np)
    quals = []
    while m := re.match(rf"^non(?P<what>artifact|{_COLOR}),? (?P<np>.+)$", np):
        what, np = m.group("what"), m.group("np")
        quals.append(ObjectNot(IsArtifact() if what == "artifact" else HasColor(_COLORS[what])))
    base = _phrase(np, plural=False)
    if base is None:
        return None
    for q in quals:
        base = base & q
    return base


# The sentences one Alpha card prints each, read whole (a broader grammar
# waits for a second card with the shape).
def _spell_effect(text: str, name: str, trigger):
    from mtgz_ir.effects.generic import alpha_c as ac
    from mtgz_ir.effects.generic.artifact_mechanics import MayTapOrUntapTarget
    from mtgz_ir.effects.targets import TargetSpec

    if trigger is not None:
        return None
    if m := re.match(r"^Target player gains (?P<n>\d+|X) life\.$", text):
        return ac.TargetPlayerGainsLife(amount=_amount(m.group("n")))
    # Spell Blast.
    if text == "Counter target spell with mana value X.":
        return ac.CounterTargetSpellWithManaValueX()
    # Power Sink.
    if text == (
        "Counter target spell unless its controller pays {X}. If that player doesn't, they tap all lands with mana "
        "abilities they control and lose all unspent mana."
    ):
        return ac.CounterUnlessPaysXElseTapsLandsLosesMana()
    # Mana Short.
    if text == "Tap all lands target player controls and that player loses all unspent mana.":
        return ac.TapTargetPlayersLandsAndEmptyManaPool()
    # Drain Power.
    if text == (
        "Target player activates a mana ability of each land they control. Then that player loses all unspent mana "
        "and you add the mana lost this way."
    ):
        return ac.TargetPlayerActivatesLandsManaYouAddIt()
    if m := re.match(r"^You may tap or untap target (?P<np>.+)\.$", text):
        f = _or_list(m.group("np"))
        return None if f is None else MayTapOrUntapTarget(targets=(TargetSpec(f),))
    if m := re.match(
        r"^Look at the top (?P<n>[a-z]+) cards of target player's library, then put them back in any order\. "
        r"You may have that player shuffle\.$",
        text,
    ):
        n = _NUMBER.get(m.group("n"))
        return None if n is None else ac.ReorderTargetPlayersTopCardsMayShuffle(count=n)
    if m := re.match(r"^Add an amount of \{(?P<c>[WUBRGC])\} equal to the sacrificed creature's mana value\.$", text):
        return ac.AddManaEqualToSacrificedManaValue(color=m.group("c"))
    # Simulacrum.
    if name and text == (
        f"You gain life equal to the damage dealt to you this turn. {name} deals damage to target creature you "
        "control equal to the damage dealt to you this turn."
    ):
        return ac.GainLifeAndDamageYourCreatureByDamageDealtToYouThisTurn()
    return None


def _or_list(np: str):
    """"artifact, creature, or land": any of the permanent phrases."""
    parts = re.split(r", or |, | or ", np)
    preds = [_phrase(x, plural=False) for x in parts]
    if any(p is None for p in preds):
        return None
    out = preds[0]
    for p in preds[1:]:
        out = out | p
    return out


# ---------------------------------------------------------------------------
# The builder.
# ---------------------------------------------------------------------------


def _activated_line(line: str, name: str):
    """``<cost>: <effect>``: the existing activated grammar, else its cost
    with one of this module's effects."""
    from mtgz_ir.cards.parser.activated import _parse_activated_ability_line

    ability = _parse_activated_ability_line(line)
    if ability is not None:
        return ability
    m = re.match(r"^(?P<cost>[^:\"]+): (?P<effect>.+)$", line)
    if m is None:
        return None
    effect = _effect(m.group("effect"), "")
    if effect is None:
        return None
    # (The cost is read by the same grammar, with an effect it knows.)
    ability = _parse_activated_ability_line(f"{m.group('cost')}: Draw a card.")
    return None if ability is None else replace(ability, effect=effect)


def build_alpha_c_printing(card: dict):
    """The printing of a card of this lane's shapes, or ``None``."""
    from mtgz_ir.cards.base import make_artifact, make_enchantment, make_instant, make_sorcery
    from mtgz_ir.cards.parser.text import _strip_reminder_text
    from mtgz_ir.cards.parser.type_line import _parse_type_line

    if card.get("card_faces") or card.get("layout", "normal") != "normal":
        return None
    supertypes, card_types, subtypes = _parse_type_line(card.get("type_line", ""))
    if supertypes or subtypes or tuple(card_types) not in (("Artifact",), ("Enchantment",), ("Instant",), ("Sorcery",)):
        return None
    name, cost, kind = card["name"], card.get("mana_cost", ""), card_types[0]
    spell = kind in ("Instant", "Sorcery")
    fields: dict = {}
    triggers, activated, statics, effect = [], [], [], None
    for raw in card.get("oracle_text", "").split("\n"):
        line = _strip_reminder_text(raw).strip()
        if not line:
            continue
        got = _board_line(line, spell)
        if got is not None:
            for k, v in got.items():
                fields[k] = fields.get(k, ()) + v if isinstance(v, tuple) else v
            continue
        if spell:
            from mtgz_ir.cards.parser.spell_builder import _substrate_additional_cost_fields

            m = re.match(r"^As an additional cost to cast this spell, (?P<body>.+)\.$", line)
            cost_fields = _substrate_additional_cost_fields(m.group("body")) if m else None
            if cost_fields:
                fields.update(cost_fields)
                continue
            if effect is not None:
                return None
            effect = _effect(line, name)
            if effect is None:
                return None
            continue
        trig = _trigger_line(line)
        if trig is not None:
            triggers.append(trig)
            continue
        ability = _activated_line(line, name)
        if ability is not None:
            activated.append(ability)
            continue
        from mtgz_ir.cards.parser.statics import _parse_static_ability_line

        st = _parse_static_ability_line(line)
        if not st:
            return None
        statics.extend(st)
    if spell:
        if effect is None:
            return None
        printing = (make_instant if kind == "Instant" else make_sorcery)(name, cost, effect)
    else:
        printing = (make_artifact if kind == "Artifact" else make_enchantment)(
            name,
            cost,
            triggered_abilities=tuple(triggers),
            static_abilities=tuple(statics),
            activated_abilities=tuple(activated),
        )
    return replace(printing, **fields) if fields else printing


__all__ = ["build_alpha_c_printing"]
