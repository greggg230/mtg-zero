"""Auras composed line by line (Limited Edition Alpha's Auras, mtg-zero's
docs/ENGINE.md 290.1).

:func:`build_alpha_aura` claims a single-faced "Enchantment -- Aura" card
whose EVERY Oracle line one of the recognizers below (or the unified clause
grammar) reads; a line nobody reads leaves the card unclaimed, so nothing is
dropped. It is the enchantment builder's last resort, after every earlier
one. (The older Aura path, ``enchantment_builder._build_aura_via_oracle_text``,
is gated per name and drops some lines knowingly; nothing here goes through
it.)

The recognizers are parameterized per printed shape; "<noun>" is any of the
words an Aura's line calls its host by (creature, artifact, land,
enchantment, permanent, or a subtype such as Wall):

* ``Enchant <noun>``;
* ``Enchanted <noun> gets +N/+N.``, ``... has <keywords>.``, ``... gets
  +N/+N and has <keywords>.``, ``You control enchanted <noun>.``, ``...
  doesn't untap during its controller's untap step.``;
* the static abilities about the enchanted permanent
  (``effects.generic.alpha_auras.EnchantedPermanentRule``), as
  ``board_rules``;
* ``At the beginning of the upkeep of enchanted <noun>'s controller,
  <effect>.``, ``When[ever] enchanted <noun> becomes tapped, <effect>.``,
  ``When enchanted creature dies, <effect>.``, ``Whenever you're dealt
  damage, <effect>.``, ``When this Aura enters, if enchanted creature has
  <keyword>, <effect>.``;
* the effect phrases those lines and the activated abilities use
  (:func:`parse_aura_effect`, part of the unified effect grammar's last
  fallbacks, so ``{W}: Enchanted creature gets +1/+1 until end of turn.``
  parses as any activated ability does).
"""

from __future__ import annotations

import re
from dataclasses import dataclass, field, replace

from mtgz_ir.cards.base import (
    ActivatedAbility,
    CardPrinting,
    TriggeredAbility,
    make_aura,
)
from mtgz_ir.cards.parser.text import _strip_reminder_text
from mtgz_ir.cards.parser.type_line import _parse_type_line
from mtgz_ir.effects.generic import alpha_auras as aa
from mtgz_ir.effects.object_predicates import HasKeyword, HasSubtype, IsLand
from mtgz_ir.effects.predicates import YOU, Controlled, Event, IsFormerHost, IsHost, IsSelf

_COLORS = "white|blue|black|red|green"
_BASIC_TYPES = "Plains|Island|Swamp|Mountain|Forest"
# What an Aura's text calls the permanent it is attached to.
_HOST = r"(?:creature|artifact|land|enchantment|permanent|[A-Z][a-z]+)"
# The keywords an Aura's "has" line grants (parameterless, as printed); any
# other keyword leaves the line unread.
_KEYWORDS = frozenset({
    "flying", "first strike", "double strike", "reach", "trample",
    "vigilance", "haste", "lifelink", "deathtouch", "menace", "hexproof",
    "shroud", "indestructible", "defender", "fear",
    "plainswalk", "islandwalk", "swampwalk", "mountainwalk", "forestwalk",
})
_NUMBERS = {"a": 1, "an": 1, "one": 1, "two": 2, "three": 3, "four": 4, "five": 5}


@dataclass
class _Aura:
    """What the lines read so far say."""

    enchant_type: str | None = None
    enchant_subtype: str = ""
    power: int = 0
    toughness: int = 0
    granted: set[str] = field(default_factory=set)
    grants_control: bool = False
    prevents_untap: bool = False
    chooses_land_type: bool = False
    rules: list = field(default_factory=list)
    triggers: list[TriggeredAbility] = field(default_factory=list)
    activated: list[ActivatedAbility] = field(default_factory=list)
    keywords: set[str] = field(default_factory=set)


# ---------------------------------------------------------------------------
# Effect phrases (normalized: no trailing period, first letter lowercased)
# ---------------------------------------------------------------------------

_PUMP = re.compile(r"^enchanted creature gets (?P<p>[+-]\d+)/(?P<t>[+-]\d+) until end of turn$")
_UNTAP = re.compile(rf"^untap enchanted {_HOST}$")
_REGENERATE = re.compile(r"^regenerate enchanted creature$")


def parse_aura_effect(phrase: str):
    """An effect on the enchanted permanent, from a normalized phrase
    (``effects._parse_effect``'s form), or ``None``."""
    m = _PUMP.match(phrase)
    if m is not None:
        return aa.PumpEnchantedCreatureUEOT(power_bonus=int(m.group("p")), toughness_bonus=int(m.group("t")))
    if _UNTAP.match(phrase):
        return aa.UntapEnchantedPermanent()
    if _REGENERATE.match(phrase):
        return aa.RegenerateEnchantedCreature()
    return None


# ---------------------------------------------------------------------------
# Static lines
# ---------------------------------------------------------------------------

_ENCHANT = re.compile(r"^Enchant (?P<what>creature|artifact|land|enchantment|[A-Z][a-z]+)$")


def _enchant_line(line: str, a: _Aura) -> bool:
    """``Enchant <card type>`` / ``Enchant <subtype>`` (CR 702.5)."""
    m = _ENCHANT.match(line)
    if m is None or a.enchant_type is not None:
        return False
    what = m.group("what")
    if what[0].isupper():
        a.enchant_type, a.enchant_subtype = "subtype", what
    else:
        a.enchant_type = what
    return True


def _keyword_list(text: str) -> list[str] | None:
    words = [w for w in re.split(r", and |, | and ", text) if w]
    return words if words and all(w in _KEYWORDS for w in words) else None


_BONUS = re.compile(
    rf"^Enchanted {_HOST} (?:gets (?P<p>[+-]\d+)/(?P<t>[+-]\d+))?(?P<and> and )?(?:has (?P<kws>[a-z ,]+))?\.$"
)


def _bonus_line(line: str, a: _Aura) -> bool:
    """``Enchanted <noun> gets +N/+N[ and has <keywords>].`` / ``...has
    <keywords>.`` (CR 613.4c, 613.1f)."""
    m = _BONUS.match(line)
    if m is None:
        return False
    p, kws = m.group("p"), m.group("kws")
    if (p is not None and kws is not None) != (m.group("and") is not None) or (p is None and kws is None):
        return False
    words: list[str] = []
    if kws is not None:
        got = _keyword_list(kws)
        if got is None:
            return False
        words = got
    if p is not None:
        a.power += int(p)
        a.toughness += int(m.group("t"))
    a.granted.update(words)
    return True


_CONTROL = re.compile(rf"^You control enchanted {_HOST}\.$")
_NO_UNTAP = re.compile(rf"^Enchanted {_HOST} doesn't untap during its controller's untap step\.$")


def _flag_lines(line: str, a: _Aura) -> bool:
    if _CONTROL.match(line):
        a.grants_control = True
        return True
    if _NO_UNTAP.match(line):
        a.prevents_untap = True
        return True
    if line == "As this Aura enters, choose a basic land type.":
        # (Literal: a fixed sentence with nothing to vary.)
        a.chooses_land_type = True
        return True
    return False


_PROTECTION = re.compile(
    rf"^Enchanted {_HOST} has protection from (?P<q>{_COLORS})\.(?P<keep> This effect doesn't remove this Aura\.)?$"
)
_AS_THOUGH_HASTE = re.compile(rf"^Enchanted {_HOST} can attack as though it had haste\.$")
_AS_THOUGH_NO_DEFENDER = re.compile(rf"^Enchanted {_HOST} can attack as though it didn't have defender\.$")
_EXCEPT_BY = re.compile(r"^Enchanted creature can't be blocked except by (?P<sub>[A-Z][a-z]+)s\.$")
_LURE = re.compile(r"^All creatures able to block enchanted creature do so\.$")
_NO_OTHER_AURAS = re.compile(rf"^Enchanted {_HOST} has (?P<kws>[a-z ,]+) and can't be enchanted by other Auras\.$")
_IS_TYPE = re.compile(rf"^Enchanted land is (?:an? (?P<t>{_BASIC_TYPES})|the (?P<chosen>chosen) type)\.$")
_ANIMATE = re.compile(
    r"^As long as enchanted artifact isn't a creature, it's an artifact creature with power and toughness each "
    r"equal to its mana value\.$"
)
_HALF = re.compile(
    rf"^Enchanted creature gets \+X/\+Y, where X is half the number of (?P<n1>{_BASIC_TYPES}|[A-Z][a-z]+)s? you "
    rf"control, rounded (?P<r1>down|up), and Y is half the number of (?P<n2>{_BASIC_TYPES}|[A-Z][a-z]+)s? you "
    rf"control, rounded (?P<r2>down|up)\.$"
)
_HAS_TRIGGER = re.compile(rf"^Enchanted {_HOST} has \"(?P<ability>.+)\"$")
_TAPPED_FOR_MANA = re.compile(
    r"^Whenever enchanted land is tapped for mana, its controller adds an additional (?P<mana>(?:\{[WUBRGC]\})+)\.$"
)
_LOSES = re.compile(r"^Enchanted creature loses (?P<kw>[a-z ]+)\.$")


def enchanted_rule(line: str):
    """The :class:`~mtgz_ir.effects.generic.alpha_auras.EnchantedPermanentRule`
    a static line about the enchanted permanent states, or ``None``."""
    m = _PROTECTION.match(line)
    if m is not None:
        return aa.EnchantedHasProtection(f"protection from {m.group('q')}", keeps_this_aura=m.group("keep") is not None)
    if _AS_THOUGH_HASTE.match(line):
        return aa.EnchantedAttacksAsThoughHaste()
    if _AS_THOUGH_NO_DEFENDER.match(line):
        return aa.EnchantedAttacksAsThoughNoDefender()
    m = _EXCEPT_BY.match(line)
    if m is not None:
        return aa.EnchantedCantBeBlockedExceptBy(HasSubtype(m.group("sub")))
    if _LURE.match(line):
        return aa.EnchantedMustBeBlockedByAllAble()
    m = _IS_TYPE.match(line)
    if m is not None:
        return aa.EnchantedLandIsType(m.group("t") or "")
    if _ANIMATE.match(line):
        return aa.EnchantedIsArtifactCreatureWithManaValuePT()
    m = _HALF.match(line)
    if m is not None:
        if m.group("n1") != m.group("n2"):
            return None
        return aa.EnchantedGetsHalfCount(
            HasSubtype(m.group("n1")), power_rounds_up=m.group("r1") == "up", toughness_rounds_up=m.group("r2") == "up",
        )
    m = _TAPPED_FOR_MANA.match(line)
    if m is not None:
        return aa.EnchantedTappedForManaAdds(m.group("mana"))
    m = _LOSES.match(line)
    if m is not None and m.group("kw") in _KEYWORDS:
        return aa.EnchantedLosesKeyword(m.group("kw"))
    m = _HAS_TRIGGER.match(line)
    if m is not None:
        from mtgz_ir.cards.parser.clause import _parse_clause

        # (The ability is the host's: no card's name is its source's. The
        # grammar needs some name; this one occurs in no quoted ability.)
        clause = _parse_clause(m.group("ability"), name="Enchanted Permanent")
        if clause is None or len(clause.triggers) != 1 or clause.keywords or clause.activated or clause.statics:
            return None
        return aa.EnchantedHasTriggeredAbility(clause.triggers[0])
    return None


def _rule_lines(line: str, a: _Aura) -> bool:
    m = _NO_OTHER_AURAS.match(line)
    if m is not None:
        # "Enchanted land has indestructible and can't be enchanted by other
        # Auras.": a keyword grant and a rule in one sentence.
        words = _keyword_list(m.group("kws"))
        if words is None:
            return False
        a.granted.update(words)
        a.rules.append(aa.EnchantedCantBeEnchantedByOtherAuras())
        return True
    rule = enchanted_rule(line)
    if rule is None:
        return False
    a.rules.append(rule)
    return True


# ---------------------------------------------------------------------------
# Triggered abilities
# ---------------------------------------------------------------------------

_DAMAGE_THAT_PLAYER = re.compile(r"^this Aura deals (?P<n>\d+) damage to that player\.$")
_PAY_THEN_UNTAP = re.compile(
    r"^that player may pay (?P<cost>(?:\{[^}]+\})+)\. If the player does, untap the (?:creature|artifact|land|permanent)\.$"
)
_PAY_ANY = re.compile(
    r"^that player may pay any amount of mana\. This Aura deals (?P<n>\d+) damage to that player\. Prevent X of that "
    r"damage, where X is the amount of mana that player paid this way\.$"
)


def _upkeep_effect(body: str):
    """What happens at the upkeep of the enchanted permanent's controller
    ("that player")."""
    m = _DAMAGE_THAT_PLAYER.match(body)
    if m is not None:
        return aa.SourceDealsDamageToThatPlayer(int(m.group("n")))
    m = _PAY_THEN_UNTAP.match(body)
    if m is not None:
        return aa.ThatPlayerMayPayThen(m.group("cost"), aa.UntapEnchantedPermanent())
    m = _PAY_ANY.match(body)
    if m is not None:
        return aa.ThatPlayerMayPayAnyAmountToPreventSourceDamage(int(m.group("n")))
    return None


_DAMAGE_THAT_CONTROLLER = re.compile(
    r"^this Aura deals (?P<n>\d+) damage to that (?:creature|artifact|land|enchantment|permanent)'s controller\.$"
)
_DESTROY_REATTACH = re.compile(r"^destroy it\. That land's controller may attach this Aura to a land of their choice\.$")


def _becomes_tapped_effect(body: str):
    m = _DAMAGE_THAT_CONTROLLER.match(body)
    if m is not None:
        return aa.SourceDealsDamageToThatPermanentsController(int(m.group("n")))
    if _DESTROY_REATTACH.match(body):
        return aa.DestroyThatPermanentThenItsControllerMayAttachSource(IsLand())
    return None


_UPKEEP = re.compile(rf"^At the beginning of the upkeep of enchanted {_HOST}'s controller, (?P<body>.+)$")
_TAPPED = re.compile(rf"^When(?:ever)? enchanted {_HOST} becomes tapped, (?P<body>.+)$")
_DIES_TOUGHNESS = re.compile(
    r"^When enchanted creature dies, this Aura deals damage equal to that creature's toughness to the creature's "
    r"controller\.$"
)
_DEALT_DAMAGE = re.compile(r"^Whenever you're dealt damage, put that many (?P<kind>[a-z]+) counters on this Aura\.$")
_REMOVE_COUNTER = re.compile(
    r"^At the beginning of your upkeep, you may remove an? (?P<kind>[a-z]+) counter from this Aura\. If you do, "
    r"(?P<body>.+)\.$"
)
_ENTERS_IF_KEYWORD = re.compile(
    r"^When this Aura enters, if enchanted creature has (?P<kw>[a-z ]+), this Aura deals (?P<n>\d+) damage to that "
    r"creature and this Aura gains \"(?P<static>.+)\"$"
)


def _trigger_line(line: str, a: _Aura) -> bool:
    event = predicate = effect = None
    m = _UPKEEP.match(line)
    if m is not None:
        event, predicate, effect = Event.BEGINNING_OF_UPKEEP, aa.EventPlayerControlsHost(), _upkeep_effect(m.group("body"))
    elif (m := _TAPPED.match(line)) is not None:
        event, predicate, effect = Event.BECOMES_TAPPED, IsHost(), _becomes_tapped_effect(m.group("body"))
    elif _DIES_TOUGHNESS.match(line):
        event, predicate = Event.DIES, IsFormerHost()
        effect = aa.SourceDealsToughnessDamageToDeadCreaturesController()
    elif (m := _DEALT_DAMAGE.match(line)) is not None:
        event, predicate = Event.PLAYER_DEALT_DAMAGE, Controlled(YOU)
        effect = aa.PutThatManyCountersOnSource(m.group("kind"))
    elif (m := _REMOVE_COUNTER.match(line)) is not None:
        from mtgz_ir.cards.parser.effects import _parse_effect

        inner = _parse_effect(m.group("body"))
        event, predicate = Event.BEGINNING_OF_UPKEEP, Controlled(YOU)
        effect = None if inner is None else aa.MayRemoveCounterFromSourceThen(m.group("kind"), inner)
    elif (m := _ENTERS_IF_KEYWORD.match(line)) is not None:
        from mtgz_ir.effects.combinators import Sequence

        rule = enchanted_rule(m.group("static"))
        if rule is None or m.group("kw") not in _KEYWORDS:
            return False
        event, predicate = Event.ENTERS, IsSelf() & aa.HostMatches(HasKeyword(m.group("kw")))
        effect = Sequence((
            aa.SourceDealsDamageToEnchantedCreature(int(m.group("n"))),
            aa.SourceGainsStaticAbility(rule),
        ))
    if effect is None:
        return False
    a.triggers.append(TriggeredAbility(event=event, predicate=predicate, effect=effect))
    return True


def _clause_line(line: str, a: _Aura, name: str) -> bool:
    """Any other triggered, activated or keyword line, by the unified
    grammar."""
    from mtgz_ir.cards.parser.clause import _parse_clause

    clause = _parse_clause(line, name=name)
    if clause is None or clause.statics:
        return False
    a.keywords.update(clause.keywords)
    a.triggers.extend(clause.triggers)
    if clause.activated is not None:
        a.activated.append(clause.activated)
    return True


_LINES = (_enchant_line, _bonus_line, _flag_lines, _rule_lines, _trigger_line)


def build_alpha_aura(card: dict) -> CardPrinting | None:
    """The Aura's printing, or ``None`` when some line isn't read."""
    if card.get("card_faces") or card.get("layout", "normal") != "normal":
        return None
    supertypes, card_types, subtypes = _parse_type_line(card.get("type_line", ""))
    if tuple(card_types) != ("Enchantment",) or tuple(subtypes) != ("Aura",) or supertypes:
        return None
    a = _Aura()
    for raw in card.get("oracle_text", "").split("\n"):
        line = _strip_reminder_text(raw).strip()
        if line and not any(rec(line, a) for rec in _LINES) and not _clause_line(line, a, card["name"]):
            return None
    if a.enchant_type is None:
        return None  # CR 303.4a: an Aura has an enchant ability
    if a.chooses_land_type != any(r == aa.EnchantedLandIsType("") for r in a.rules):
        return None  # "the chosen type" and its choice go together (CR 607.2d)
    printing = make_aura(
        name=card["name"],
        cost=card.get("mana_cost", ""),
        power_bonus=a.power,
        toughness_bonus=a.toughness,
        granted_keywords=frozenset(a.granted),
        keywords=frozenset(a.keywords),
        triggered_abilities=tuple(a.triggers),
        aura_enchant_type=a.enchant_type,
        attached_prevents_untap=a.prevents_untap,
        attached_grants_control=a.grants_control,
    )
    return replace(
        printing,
        activated_abilities=tuple(a.activated),
        board_rules=tuple(a.rules),
        aura_enchant_subtype=a.enchant_subtype,
        enters_choosing_basic_land_type=a.chooses_land_type,
    )


__all__ = ["build_alpha_aura", "enchanted_rule", "parse_aura_effect"]
