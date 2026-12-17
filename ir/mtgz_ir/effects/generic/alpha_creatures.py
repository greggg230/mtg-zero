"""Rules of Limited Edition Alpha's creatures, lords and type-changing
enchantments (pool ``alpha``, lane b; docs/ENGINE.md 290.2) that no earlier
class expressed. Descriptions only: the rules are the engine's (mtg-zero,
``engine/src/alpha_b.rs``, ``engine/src/layer4.rs``).

Board rules (``CardPrinting.board_rules``, the static abilities of a
permanent): :class:`PermanentsGet`, :class:`PermanentsHaveActivatedAbility`,
:class:`LandsOfTypeAreCreatures`, :class:`LandsOfTypeAreType`,
:class:`LandOfTypeTappedForManaAddsMana`, :class:`CantBlockMatching`,
:class:`CantAttackUnlessDefenderControls`, :class:`CanBlockAdditional`, and
the state trigger's condition :class:`YouControlNone`.

Characteristic-defining power / toughness: :class:`PermanentCountPT`,
:class:`PermanentCountByAttackingPT`.

Predicates and conditions: :class:`HasName`,
:class:`ToughnessLessThanSourcePower`, :class:`DealtDamageBySourceThisTurn`,
:class:`SourceInCombatWith`, :class:`SourceFoughtThisCombat`,
:class:`SourceHasCardsAboveInGraveyard`, :class:`DuringCombat`,
:class:`DuringYourUpkeep`.

Effects: the rest."""

from __future__ import annotations

from dataclasses import dataclass

from mtgz_ir.effects.base import Effect
from mtgz_ir.effects.conditions import Condition
from mtgz_ir.effects.object_predicates import ObjectPredicate
from mtgz_ir.effects.predicates import TriggerPredicate
from mtgz_ir.effects.pt_formulas import PTFormula
from mtgz_ir.keyword_vocab import KeywordSpelling

# ---------------------------------------------------------------------------
# Board rules
# ---------------------------------------------------------------------------


@dataclass(frozen=True)
class PermanentsGet:
    """"[Other] <permanents> get +p/+t [and have <keywords>]." (Bad Moon,
    Castle, Crusade, Orcish Oriflamme, Goblin King, Lord of Atlantis, Zombie
    Master, Gauntlet of Might): whoever controls them, unless the filter says
    so. A subtype alone names every permanent of that subtype (CR 109.2)."""

    permanent_filter: object
    other: bool = False
    power_bonus: int = 0
    toughness_bonus: int = 0
    keywords: frozenset[KeywordSpelling] = frozenset()
    label: str = ""

    def describe(self) -> str:
        parts = []
        if self.power_bonus or self.toughness_bonus:
            parts.append(f"get {self.power_bonus:+d}/{self.toughness_bonus:+d}")
        if self.keywords:
            parts.append(f"have {', '.join(sorted(self.keywords))}")
        return f"{self.label} {' and '.join(parts)}."


@dataclass(frozen=True)
class PermanentsHaveActivatedAbility:
    """"[Other] <permanents> have "<activated ability>"" (Zombie Master): the
    ability is the affected permanent's own (CR 113.2a, 113.7)."""

    permanent_filter: object
    ability: object
    other: bool = False
    label: str = ""

    def describe(self) -> str:
        return f'{self.label} have "{self.ability.effect.describe()}"'


@dataclass(frozen=True)
class LandsOfTypeAreCreatures:
    """"All <basic land type>s are p/t [color] creatures that are still
    lands." (Living Lands, Kormus Bell; CR 613.1d type, 613.1e color,
    613.4b power and toughness.)"""

    land_type: str
    power: int
    toughness: int
    color: str | None = None

    def describe(self) -> str:
        c = f"{self.color} " if self.color else ""
        return f"All {self.land_type}s are {self.power}/{self.toughness} {c}creatures that are still lands."


@dataclass(frozen=True)
class LandsOfTypeAreType:
    """"All <basic land type>s are <basic land type>s." (Conversion; CR
    305.7, 613.1d.)"""

    land_type: str
    becomes: str

    def describe(self) -> str:
        return f"All {self.land_type}s are {self.becomes}."


@dataclass(frozen=True)
class LandOfTypeTappedForManaAddsMana:
    """"Whenever a <basic land type> is tapped for mana, its controller adds
    an additional {M}." (Gauntlet of Might): a triggered mana ability (CR
    605.1b, 605.4a) about any player's land."""

    land_type: str
    mana: str

    def describe(self) -> str:
        return (
            f"Whenever a {self.land_type} is tapped for mana, its controller "
            f"adds an additional {{{self.mana}}}."
        )


@dataclass(frozen=True)
class CantBlockMatching:
    """"This creature can't block <creatures>." (Ironclaw Orcs; CR 509.1b.)"""

    attacker_filter: object
    label: str = ""

    def describe(self) -> str:
        return f"This creature can't block {self.label}."


@dataclass(frozen=True)
class CantAttackUnlessDefenderControls:
    """"This creature can't attack unless defending player controls
    <a permanent>." (Pirate Ship, Sea Serpent; CR 508.1c.)"""

    permanent_filter: object
    label: str = ""

    def describe(self) -> str:
        return f"This creature can't attack unless defending player controls {self.label}."


@dataclass(frozen=True)
class CanBlockAdditional:
    """"This creature can block an additional <n> creature(s) each combat."
    (Two-Headed Giant of Foriys; CR 509.1b.)"""

    count: int = 1

    def describe(self) -> str:
        return f"This creature can block {self.count} additional creature(s) each combat."


@dataclass(frozen=True)
class YouControlNone:
    """"you control no <permanents>": a state trigger's condition (CR 603.8;
    Pirate Ship, Sea Serpent)."""

    permanent_filter: object
    label: str = ""

    def describe(self) -> str:
        return f"you control no {self.label}"


# ---------------------------------------------------------------------------
# Characteristic-defining power / toughness (CR 604.3, 613.4a)
# ---------------------------------------------------------------------------


@dataclass(frozen=True)
class PermanentCountPT(PTFormula):
    """"<This>'s power and toughness are each equal to the number of
    <permanents> you control" / "... on the battlefield" (Keldon Warlord,
    Nightmare, Plague Rats)."""

    permanent_filter: object
    you_control: bool = True


@dataclass(frozen=True)
class PermanentCountByAttackingPT(PTFormula):
    """"As long as <this> isn't attacking, its power and toughness are each
    equal to the number of <permanents> you control. As long as <this> is
    attacking, ... defending player controls." (Gaea's Liege)."""

    permanent_filter: object


# ---------------------------------------------------------------------------
# Predicates and conditions
# ---------------------------------------------------------------------------


@dataclass(frozen=True)
class HasName(ObjectPredicate):
    """"named <name>" (CR 201.2)."""

    name: str

    def test(self, obj, state):
        return obj.printing.name == self.name


@dataclass(frozen=True)
class ToughnessLessThanSourcePower(ObjectPredicate):
    """"with toughness less than this creature's power" (Stone Giant)."""

    def test(self, obj, state):  # pragma: no cover - the engine's rule
        raise NotImplementedError


class _EngineTriggerPredicate(TriggerPredicate):
    def matches(self, state, subjects, source):  # pragma: no cover
        raise NotImplementedError


@dataclass(frozen=True)
class DealtDamageBySourceThisTurn(_EngineTriggerPredicate):
    """"dealt damage by this creature this turn" about the event's subject
    (Sengir Vampire)."""


@dataclass(frozen=True)
class SourceInCombatWith(_EngineTriggerPredicate):
    """"this creature blocks or becomes blocked by <a creature>" (Cockatrice,
    Thicket Basilisk): over ``Event.BLOCKS``, once per such creature (CR
    509.3c, 509.3d)."""

    other_filter: object


@dataclass(frozen=True)
class SourceFoughtThisCombat(_EngineTriggerPredicate):
    """"if this creature attacked or blocked this combat" (Clockwork
    Beast): an intervening "if" (CR 603.4)."""


@dataclass(frozen=True)
class SourceHasCardsAboveInGraveyard(_EngineTriggerPredicate):
    """"if this card is in your graveyard with <n> or more <kind> cards above
    it" (Nether Shadow): an intervening "if" (CR 603.4, 404.2)."""

    count: int
    card_type: str = "Creature"


@dataclass(frozen=True)
class DuringCombat(Condition):
    """The combat phase ("Activate only during combat.", Jade Statue; CR
    506.1)."""

    def matches(self, state, viewer_id, chosen_targets=None):  # pragma: no cover
        raise NotImplementedError


@dataclass(frozen=True)
class DuringYourUpkeep(Condition):
    """Your upkeep step ("Activate only during your upkeep.", Clockwork
    Beast; CR 503)."""

    def matches(self, state, viewer_id, chosen_targets=None):  # pragma: no cover
        raise NotImplementedError


# ---------------------------------------------------------------------------
# Effects
# ---------------------------------------------------------------------------


class _EngineEffect(Effect):
    def resolve(self, state, controller_id, targets=()):  # pragma: no cover
        raise NotImplementedError


@dataclass(frozen=True)
class TargetLandBecomesBasicTypeWhileSourceRemains(_EngineEffect):
    """"Target land becomes a <basic land type> until this creature leaves
    the battlefield." (Gaea's Liege; CR 305.7, 611.2b.)"""

    land_type: str
    targets: tuple = ()

    def requires_target(self) -> bool:
        return True

    def describe(self) -> str:
        return f"target land becomes a {self.land_type} until this creature leaves the battlefield"


@dataclass(frozen=True)
class SacrificeAnotherCreatureOrElse(_EngineEffect):
    """"sacrifice a creature other than this creature. If you can't,
    <effect>" (Lord of the Pit; CR 701.21a)."""

    otherwise: Effect

    def describe(self) -> str:
        return (
            "sacrifice a creature other than this creature. If you can't, "
            f"{self.otherwise.describe()}"
        )


@dataclass(frozen=True)
class TapSelfAndSacrificeLandOfOpponentsChoice(_EngineEffect):
    """"tap this creature and sacrifice a land of an opponent's choice"
    (Demonic Hordes): its controller sacrifices; an opponent chooses which
    of that player's lands."""

    def describe(self) -> str:
        return "tap this creature and sacrifice a land of an opponent's choice"


@dataclass(frozen=True)
class PutNamedCounterPerCreatureDiedThisTurn(_EngineEffect):
    """"put a <kind> counter on this creature for each creature that died
    this turn" (Scavenging Ghoul)."""

    kind: str

    def describe(self) -> str:
        return f"put a {self.kind} counter on this creature for each creature that died this turn"


@dataclass(frozen=True)
class PutUpToXCountersWithCap(_EngineEffect):
    """"Put up to X <kind> counters on this creature. This ability can't
    cause the total number of <kind> counters on this creature to be greater
    than <cap>." (Clockwork Beast)."""

    kind: str
    cap: int

    def describe(self) -> str:
        return (
            f"put up to X {self.kind} counters on this creature. This ability "
            f"can't cause the total number of {self.kind} counters on this "
            f"creature to be greater than {self.cap}"
        )


@dataclass(frozen=True)
class SacrificeSelfAtNextEndStepIfActivatedAtLeast(_EngineEffect):
    """"If this ability has been activated <n> or more times this turn,
    sacrifice this creature at the beginning of the next end step." (Dragon
    Whelp; CR 603.7.)"""

    times: int

    def describe(self) -> str:
        return (
            f"if this ability has been activated {self.times} or more times this "
            "turn, sacrifice this creature at the beginning of the next end step"
        )


@dataclass(frozen=True)
class TargetGainsKeywordThenDestroyAtNextEndStep(_EngineEffect):
    """"Target <creature> gains <keyword> until end of turn. Destroy that
    creature at the beginning of the next end step." (Stone Giant)."""

    keyword: KeywordSpelling
    targets: tuple = ()

    def requires_target(self) -> bool:
        return True

    def describe(self) -> str:
        return (
            f"target creature gains {self.keyword} until end of turn. Destroy "
            "that creature at the beginning of the next end step"
        )


@dataclass(frozen=True)
class DestroyThatCreatureAtEndOfCombat(_EngineEffect):
    """"destroy that creature at end of combat" (Cockatrice, Thicket
    Basilisk): the creature :class:`SourceInCombatWith` named, by a delayed
    triggered ability (CR 603.7, 511.2)."""

    def describe(self) -> str:
        return "destroy that creature at end of combat"


@dataclass(frozen=True)
class SourceBecomesCreatureUntilEndOfCombat(_EngineEffect):
    """"This artifact becomes a p/t <subtype> artifact creature until end of
    combat." (Jade Statue; CR 205.1b, 613.1d, 613.4b, 511.2)."""

    power: int
    toughness: int
    creature_type: str

    def describe(self) -> str:
        return (
            f"this artifact becomes a {self.power}/{self.toughness} "
            f"{self.creature_type} artifact creature until end of combat"
        )


@dataclass(frozen=True)
class DealDamageToAnyTargetAndYou(_EngineEffect):
    """"This creature deals n damage to any target and m damage to you."
    (Orcish Artillery): one deal of simultaneous damage (CR 120.4)."""

    amount: int
    to_you: int
    targets: tuple = ()

    def requires_target(self) -> bool:
        return True

    def describe(self) -> str:
        return f"deal {self.amount} damage to any target and {self.to_you} damage to you"


__all__ = [
    "CanBlockAdditional",
    "CantAttackUnlessDefenderControls",
    "CantBlockMatching",
    "DealDamageToAnyTargetAndYou",
    "DealtDamageBySourceThisTurn",
    "DestroyThatCreatureAtEndOfCombat",
    "DuringCombat",
    "DuringYourUpkeep",
    "HasName",
    "LandOfTypeTappedForManaAddsMana",
    "LandsOfTypeAreCreatures",
    "LandsOfTypeAreType",
    "PermanentCountByAttackingPT",
    "PermanentCountPT",
    "PermanentsGet",
    "PermanentsHaveActivatedAbility",
    "PutNamedCounterPerCreatureDiedThisTurn",
    "PutUpToXCountersWithCap",
    "SacrificeAnotherCreatureOrElse",
    "SacrificeSelfAtNextEndStepIfActivatedAtLeast",
    "SourceBecomesCreatureUntilEndOfCombat",
    "SourceFoughtThisCombat",
    "SourceHasCardsAboveInGraveyard",
    "SourceInCombatWith",
    "TapSelfAndSacrificeLandOfOpponentsChoice",
    "TargetGainsKeywordThenDestroyAtNextEndStep",
    "TargetLandBecomesBasicTypeWhileSourceRemains",
    "ToughnessLessThanSourcePower",
    "YouControlNone",
]
