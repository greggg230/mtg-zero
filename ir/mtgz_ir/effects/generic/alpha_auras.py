"""The abilities of Limited Edition Alpha's Auras that no earlier class
expressed (mtg-zero, docs/ENGINE.md 290.1). Descriptions only: the rules are
the engine's (``engine/src/alpha_a.rs``); the Python engine of mtg-bot is
retired.

Three families, each class one printed shape (the cards in parentheses):

* **Static abilities about the enchanted permanent**
  (:class:`EnchantedPermanentRule`; ``CardPrinting.board_rules``): "the
  enchanted permanent" is the one the Aura is attached to (CR 303.4, 611.3b).
* **Trigger predicates** about the enchanted permanent.
* **Effects** on the enchanted permanent, on an event's player or object, and
  on the Aura itself."""

from __future__ import annotations

from dataclasses import dataclass

from mtgz_ir.effects.base import Effect
from mtgz_ir.effects.predicates import TriggerPredicate
from mtgz_ir.keyword_vocab import KeywordSpelling


# ---------------------------------------------------------------------------
# Static abilities about the enchanted permanent
# ---------------------------------------------------------------------------


class EnchantedPermanentRule:
    """A static ability of an Aura about the permanent it is attached to."""


@dataclass(frozen=True)
class EnchantedHasProtection(EnchantedPermanentRule):
    """"Enchanted <permanent> has protection from <quality>. [This effect
    doesn't remove this Aura.]" (the five Wards; CR 702.16)
    ``keeps_this_aura``: the second sentence (CR 702.16n)."""

    protection: KeywordSpelling
    keeps_this_aura: bool = False


@dataclass(frozen=True)
class EnchantedAttacksAsThoughHaste(EnchantedPermanentRule):
    """"Enchanted creature can attack as though it had haste." (Instill
    Energy; CR 302.6, 609.4b: it doesn't have haste.)"""


@dataclass(frozen=True)
class EnchantedAttacksAsThoughNoDefender(EnchantedPermanentRule):
    """"Enchanted <creature> can attack as though it didn't have defender."
    (Animate Wall; CR 702.3b, 609.4b.)"""


@dataclass(frozen=True)
class EnchantedCantBeBlockedExceptBy(EnchantedPermanentRule):
    """"Enchanted creature can't be blocked except by <creatures>."
    (Invisibility: Walls; CR 509.1b.)"""

    blocker_filter: object


@dataclass(frozen=True)
class EnchantedMustBeBlockedByAllAble(EnchantedPermanentRule):
    """"All creatures able to block enchanted creature do so." (Lure; a
    blocking requirement on every creature, CR 509.1c.)"""


@dataclass(frozen=True)
class EnchantedCantBeEnchantedByOtherAuras(EnchantedPermanentRule):
    """"Enchanted <permanent> ... can't be enchanted by other Auras."
    (Consecrate Land; CR 303.4, 704.5m.)"""


@dataclass(frozen=True)
class EnchantedLandIsType(EnchantedPermanentRule):
    """"Enchanted land is a <basic land type>." / "... is the chosen type."
    (Evil Presence; Phantasmal Terrain: ``land_type`` empty, the type chosen
    as the Aura entered. CR 305.7, layer 4.)"""

    land_type: str = ""


@dataclass(frozen=True)
class EnchantedIsArtifactCreatureWithManaValuePT(EnchantedPermanentRule):
    """"As long as enchanted artifact isn't a creature, it's an artifact
    creature with power and toughness each equal to its mana value."
    (Animate Artifact; layers 4 and 7b.)"""


@dataclass(frozen=True)
class EnchantedGetsHalfCount(EnchantedPermanentRule):
    """"Enchanted creature gets +X/+Y, where X is half the number of
    <permanents> you control, rounded <down|up>, and Y is half the number of
    <permanents> you control, rounded <down|up>." (Aspect of Wolf; layer 7c,
    "you" the Aura's controller.)"""

    permanent_filter: object
    power_rounds_up: bool = False
    toughness_rounds_up: bool = False


@dataclass(frozen=True)
class EnchantedHasTriggeredAbility(EnchantedPermanentRule):
    """"Enchanted <permanent> has "<triggered ability>"." (Farmstead; CR
    113.7, 604.1: the ability is the enchanted permanent's, "you" its
    controller.)"""

    ability: object


@dataclass(frozen=True)
class EnchantedTappedForManaAdds(EnchantedPermanentRule):
    """"Whenever enchanted <land> is tapped for mana, its controller adds an
    additional <mana>." (Wild Growth; a triggered mana ability, CR 605.1b,
    605.4a.)"""

    mana: str


@dataclass(frozen=True)
class EnchantedLosesKeyword(EnchantedPermanentRule):
    """"Enchanted creature loses <keyword>." (the ability Earthbind gains;
    CR 613.1f, in timestamp order with the effects that give it.)"""

    keyword: KeywordSpelling


# ---------------------------------------------------------------------------
# Trigger predicates
# ---------------------------------------------------------------------------


@dataclass(frozen=True)
class EventPlayerControlsHost(TriggerPredicate):
    """The event's player controls the enchanted permanent: "At the beginning
    of the upkeep of enchanted <permanent>'s controller, ..." """

    def matches(self, state, subjects, source):
        raise NotImplementedError("the Rust engine's (mtg-zero, ENGINE.md 290.1)")


@dataclass(frozen=True)
class HostMatches(TriggerPredicate):
    """An intervening "if enchanted <permanent> <is ...>" (Earthbind: "if
    enchanted creature has flying"; CR 603.4)."""

    inner: object

    def matches(self, state, subjects, source):
        raise NotImplementedError("the Rust engine's (mtg-zero, ENGINE.md 290.1)")


# ---------------------------------------------------------------------------
# Effects
# ---------------------------------------------------------------------------


@dataclass(frozen=True)
class PumpEnchantedCreatureUEOT(Effect):
    """"Enchanted creature gets +P/+T until end of turn." (Blessing,
    Firebreathing, Holy Armor.) The creature the Aura is attached to as the
    ability resolves, or was as the Aura left the battlefield (CR 608.2h)."""

    power_bonus: int = 0
    toughness_bonus: int = 0


@dataclass(frozen=True)
class UntapEnchantedPermanent(Effect):
    """"Untap enchanted <permanent>." (Instill Energy; Paralyze: "untap the
    creature".)"""


@dataclass(frozen=True)
class RegenerateEnchantedCreature(Effect):
    """"Regenerate enchanted creature." (Regeneration; CR 701.19a.)"""


@dataclass(frozen=True)
class SourceDealsDamageToThatPlayer(Effect):
    """"This Aura deals N damage to that player": the player of the event
    that triggered the ability (Cursed Land, Feedback, Wanderlust, Warp
    Artifact: whose upkeep it is)."""

    amount: int


@dataclass(frozen=True)
class SourceDealsDamageToThatPermanentsController(Effect):
    """"This Aura deals N damage to that <permanent>'s controller": the
    permanent of the event that triggered the ability (Psychic Venom)."""

    amount: int


@dataclass(frozen=True)
class SourceDealsToughnessDamageToDeadCreaturesController(Effect):
    """"This Aura deals damage equal to that creature's toughness to the
    creature's controller": the creature that died, as it last existed on the
    battlefield (Creature Bond; CR 603.10a, 608.2h)."""


@dataclass(frozen=True)
class SourceDealsDamageToEnchantedCreature(Effect):
    """"This Aura deals N damage to that creature": the enchanted creature
    (Earthbind)."""

    amount: int


@dataclass(frozen=True)
class SourceGainsStaticAbility(Effect):
    """"This <permanent> gains "<static ability>"." (Earthbind; no duration:
    for as long as it is on the battlefield, CR 611.2a.)"""

    ability: EnchantedPermanentRule


@dataclass(frozen=True)
class DestroyThatPermanentThenItsControllerMayAttachSource(Effect):
    """"Destroy it. That <permanent>'s controller may attach this Aura to a
    <permanent> of their choice." (Kudzu: ``host_filter`` a land; CR 701.3.)"""

    host_filter: object


@dataclass(frozen=True)
class ThatPlayerMayPayThen(Effect):
    """"That player may pay <cost>. If the player does, <effect>."
    (Paralyze: the player whose upkeep it is; CR 118.12.)"""

    cost_str: str
    inner_effect: Effect


@dataclass(frozen=True)
class ThatPlayerMayPayAnyAmountToPreventSourceDamage(Effect):
    """"That player may pay any amount of mana. This Aura deals N damage to
    that player. Prevent X of that damage, where X is the amount of mana that
    player paid this way." (Power Leak; CR 107.1c, 615.)"""

    amount: int


@dataclass(frozen=True)
class PutThatManyCountersOnSource(Effect):
    """"Put that many <kind> counters on this <permanent>" (Living Artifact:
    as many as the damage dealt)."""

    kind: str


@dataclass(frozen=True)
class MayRemoveCounterFromSourceThen(Effect):
    """"You may remove a <kind> counter from this <permanent>. If you do,
    <effect>." (Living Artifact; CR 608.2c-d, 118.12.)"""

    kind: str
    inner_effect: Effect


__all__ = [
    "DestroyThatPermanentThenItsControllerMayAttachSource",
    "EnchantedAttacksAsThoughHaste",
    "EnchantedAttacksAsThoughNoDefender",
    "EnchantedCantBeBlockedExceptBy",
    "EnchantedCantBeEnchantedByOtherAuras",
    "EnchantedGetsHalfCount",
    "EnchantedHasProtection",
    "EnchantedHasTriggeredAbility",
    "EnchantedIsArtifactCreatureWithManaValuePT",
    "EnchantedLandIsType",
    "EnchantedLosesKeyword",
    "EnchantedMustBeBlockedByAllAble",
    "EnchantedPermanentRule",
    "EnchantedTappedForManaAdds",
    "EventPlayerControlsHost",
    "HostMatches",
    "MayRemoveCounterFromSourceThen",
    "PumpEnchantedCreatureUEOT",
    "PutThatManyCountersOnSource",
    "RegenerateEnchantedCreature",
    "SourceDealsDamageToEnchantedCreature",
    "SourceDealsDamageToThatPermanentsController",
    "SourceDealsDamageToThatPlayer",
    "SourceDealsToughnessDamageToDeadCreaturesController",
    "SourceGainsStaticAbility",
    "ThatPlayerMayPayAnyAmountToPreventSourceDamage",
    "ThatPlayerMayPayThen",
    "UntapEnchantedPermanent",
]
